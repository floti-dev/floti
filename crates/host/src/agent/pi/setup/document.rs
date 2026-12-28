//! A JSON file of Pi's changed in place: a change touches only the bytes of
//! what it changes, so comments, unknown keys, their order and the way the
//! file is written all stay.
//!
//! Pi reads `models.json` with `//` comments, trailing commas and a byte order
//! mark ([`Dialect::Comments`]), and `settings.json` without comments and
//! commas ([`Dialect::Strict`]). What it could not read is a [`Fault`] here,
//! with its line.

use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};

/// Deeper than any configuration, and shallow enough for the stack.
const DEEPEST: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Strict,
    Comments,
}

/// Why Pi ignores a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// From 1.
    pub line: u32,
    pub message: String,
}

/// A value and the bytes it is written in.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Node>),
    Object(Vec<Member>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub key: String,
    /// Where its key is written.
    pub start: usize,
    pub value: Node,
}

impl Node {
    /// The member `key`, the last of that name as JSON takes it.
    pub fn get(&self, key: &str) -> Option<&Node> {
        self.members()
            .iter()
            .rfind(|member| member.key == key)
            .map(|member| &member.value)
    }

    pub fn members(&self) -> &[Member] {
        match &self.kind {
            Kind::Object(members) => members,
            _ => &[],
        }
    }

    pub fn items(&self) -> &[Node] {
        match &self.kind {
            Kind::List(items) => items,
            _ => &[],
        }
    }

    pub fn text(&self) -> Option<&str> {
        match &self.kind {
            Kind::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self.kind {
            Kind::Number(number) => Some(number),
            _ => None,
        }
    }

    pub fn bool(&self) -> Option<bool> {
        match self.kind {
            Kind::Bool(on) => Some(on),
            _ => None,
        }
    }

    /// Where each child begins (at its key, in an object) and ends.
    fn children(&self) -> Vec<(usize, usize)> {
        match &self.kind {
            Kind::Object(members) => members
                .iter()
                .map(|member| (member.start, member.value.end))
                .collect(),
            Kind::List(items) => items.iter().map(|item| (item.start, item.end)).collect(),
            _ => Vec::new(),
        }
    }
}

/// One step into a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<'a> {
    Key(&'a str),
    At(usize),
}

/// The line `at` is on, from 1.
fn line_at(text: &str, at: usize) -> u32 {
    let before = text.as_bytes()[..at.min(text.len())].iter();
    u32::try_from(before.filter(|byte| **byte == b'\n').count() + 1).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone)]
pub struct Document {
    text: String,
    dialect: Dialect,
    root: Node,
}

impl Document {
    pub fn parse(text: &str, dialect: Dialect) -> Result<Self, Fault> {
        let mut parser = Parser {
            text,
            at: text.len() - text.trim_start_matches('\u{feff}').len(),
            dialect,
        };
        let root = parser.document()?;
        Ok(Self {
            text: text.to_owned(),
            dialect,
            root,
        })
    }

    pub fn root(&self) -> &Node {
        &self.root
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// `node` as it is written.
    pub fn raw(&self, node: &Node) -> &str {
        &self.text[node.start..node.end]
    }

    pub fn line_of(&self, node: &Node) -> u32 {
        line_at(&self.text, node.start)
    }

    pub fn find(&self, path: &[Step]) -> Option<&Node> {
        path.iter().try_fold(&self.root, |node, step| match step {
            Step::Key(key) => node.get(key),
            Step::At(at) => node.items().get(*at),
        })
    }

    /// Writes `value` at `path`, in place of what is there, or as the last of
    /// the object that holds it, which is made where there is none.
    pub fn set<T: Serialize>(&mut self, path: &[Step], value: &T) -> Result<(), String> {
        if let Some(node) = self.find(path) {
            let (start, end) = (node.start, node.end);
            let written = self.written(value, &self.indent_at(start))?;
            return self.replace(vec![(start, end, written)]);
        }
        let Some((Step::Key(key), holder)) = path.split_last() else {
            return Err("there is nothing there to change".to_owned());
        };
        if self.find(holder).is_none() {
            self.set(holder, &serde_json::Map::new())?;
        }
        let holds = self.find(holder);
        if !holds.is_some_and(|node| matches!(node.kind, Kind::Object(_))) {
            return Err(format!("{key} has no place there"));
        }
        self.insert(holder, |document, indent| {
            let key = serde_json::to_string(key).map_err(|err| err.to_string())?;
            Ok(format!("{key}: {}", document.written(value, indent)?))
        })
    }

    /// Adds `value` to the end of the list at `path`.
    pub fn push<T: Serialize>(&mut self, path: &[Step], value: &T) -> Result<(), String> {
        let holds = self.find(path);
        if !holds.is_some_and(|node| matches!(node.kind, Kind::List(_))) {
            return Err("there is no list there".to_owned());
        }
        self.insert(path, |document, indent| document.written(value, indent))
    }

    /// Puts `raw`, a value as it was written, before item `at` of the list at
    /// `path`, or at its end.
    pub fn put_back(&mut self, path: &[Step], at: usize, raw: &str) -> Result<(), String> {
        let list = self.find(path).ok_or("there is no list there")?;
        let Some(next) = list.items().get(at).map(|item| item.start) else {
            return self.insert(path, |_, _| Ok(raw.to_owned()));
        };
        let own_line = self.text[self.line_start(next)..next].trim().is_empty();
        let joint = if own_line {
            format!("{}{}", self.eol(), self.indent_at(next))
        } else {
            " ".to_owned()
        };
        self.replace(vec![(next, next, format!("{raw},{joint}"))])
    }

    /// Takes out what is at `path`, with the comment on its line. Nothing
    /// there is nothing to do.
    pub fn remove(&mut self, path: &[Step]) -> Result<(), String> {
        while self.find(path).is_some() {
            self.remove_one(path)?;
            // A list's next item has moved up; a key may be there twice.
            if matches!(path.last(), Some(Step::At(_))) {
                break;
            }
        }
        Ok(())
    }

    fn remove_one(&mut self, path: &[Step]) -> Result<(), String> {
        let Some((last, holder)) = path.split_last() else {
            return Err("the whole file cannot be taken out".to_owned());
        };
        let holder = self.find(holder).ok_or("there is nothing there")?;
        let at = match last {
            Step::At(at) => *at,
            Step::Key(key) => holder
                .members()
                .iter()
                .rposition(|member| member.key == *key)
                .ok_or("there is nothing there")?,
        };
        let children = holder.children();
        let (start, end) = children[at];
        let comma = self.comma_after(end);
        let after = comma.map_or(end, |comma| comma + 1);
        let line = self.line_start(start);
        let mut cuts = Vec::new();
        // The comma before the last one goes with it.
        if comma.is_none()
            && let Some(before) = at.checked_sub(1).map(|at| children[at].1)
            && let Some(comma) = self.comma_after(before)
        {
            cuts.push((comma, comma + 1, String::new()));
        }
        let alone = self.text[line..start].trim().is_empty();
        match self.rest_of_line(after) {
            Some(line_end) if alone => {
                let next = self.text[line_end..].find('\n').map(|at| line_end + at + 1);
                cuts.push((line, next.unwrap_or(line_end), String::new()));
            }
            _ if comma.is_some() => {
                let blanks = self.text[after..].len()
                    - self.text[after..].trim_start_matches([' ', '\t']).len();
                cuts.push((start, after + blanks, String::new()));
            }
            _ => {
                let from = self.text[line..start].trim_end().len() + line;
                let from = if alone { start } else { from };
                cuts.push((from, end, String::new()));
            }
        }
        self.replace(cuts)
    }

    /// Adds what `item` writes, for the indent it is given, as the last child
    /// of what is at `path`.
    fn insert(
        &mut self,
        path: &[Step],
        item: impl FnOnce(&Self, &str) -> Result<String, String>,
    ) -> Result<(), String> {
        let node = self.find(path).ok_or("there is nothing there")?;
        let (start, end) = (node.start, node.end);
        let children = node.children();
        let eol = self.eol();
        let Some(&(last, last_end)) = children.last() else {
            let outer = self.indent_at(start);
            let inner = format!("{outer}{}", self.unit());
            let item = item(self, &inner)?;
            let close = end - 1;
            if self.text[start + 1..close].trim().is_empty() {
                let whole = format!("{eol}{inner}{item}{eol}{outer}");
                return self.replace(vec![(start + 1, close, whole)]);
            }
            // Only comments are in it, so its end is on a line of its own.
            let line = self.line_start(close);
            return self.replace(vec![(line, line, format!("{inner}{item}{eol}"))]);
        };
        let comma = self.comma_after(last_end);
        let after = comma.map_or(last_end, |comma| comma + 1);
        let own_line = self.text[self.line_start(last)..last].trim().is_empty();
        if !own_line {
            let item = item(self, &self.indent_at(last))?;
            let joint = if comma.is_some() { " " } else { ", " };
            return self.replace(vec![(after, after, format!("{joint}{item}"))]);
        }
        let indent = self.indent_at(last);
        let item = item(self, &indent)?;
        let place = self.rest_of_line(after).unwrap_or(after);
        let trailing = if comma.is_some() { "," } else { "" };
        let mut changes = Vec::new();
        if comma.is_none() {
            changes.push((last_end, last_end, ",".to_owned()));
        }
        changes.push((place, place, format!("{eol}{indent}{item}{trailing}")));
        self.replace(changes)
    }

    /// Puts each text in place of its bytes, the places being in order, and
    /// reads the whole again.
    fn replace(&mut self, changes: Vec<(usize, usize, String)>) -> Result<(), String> {
        let mut text = self.text.clone();
        for (start, end, with) in changes.into_iter().rev() {
            text.replace_range(start..end, &with);
        }
        *self = Self::parse(&text, self.dialect).map_err(|fault| fault.message)?;
        Ok(())
    }

    /// `value` as it is written on a line indented by `indent`.
    fn written<T: Serialize>(&self, value: &T, indent: &str) -> Result<String, String> {
        let unit = self.unit();
        let mut out = Vec::new();
        let format = PrettyFormatter::with_indent(unit.as_bytes());
        value
            .serialize(&mut Serializer::with_formatter(&mut out, format))
            .map_err(|err| err.to_string())?;
        let text = String::from_utf8(out).map_err(|err| err.to_string())?;
        Ok(text.replace('\n', &format!("{}{indent}", self.eol())))
    }

    fn eol(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// One step of the file's own indent: that of the first thing in it.
    fn unit(&self) -> String {
        let first = self.root.children().first().map(|child| child.0);
        first
            .filter(|at| self.text[self.line_start(*at)..*at].trim().is_empty())
            .map(|at| self.indent_at(at))
            .filter(|indent| !indent.is_empty())
            .unwrap_or_else(|| "  ".to_owned())
    }

    fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |newline| newline + 1)
    }

    /// The blanks the line `at` is on begins with.
    fn indent_at(&self, at: usize) -> String {
        self.text[self.line_start(at)..at]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect()
    }

    /// The end of the line `at` is on, where only blanks and a comment follow
    /// it there.
    fn rest_of_line(&self, at: usize) -> Option<usize> {
        let rest = self.text[at..].split('\n').next().unwrap_or_default();
        let rest = rest.strip_suffix('\r').unwrap_or(rest);
        let blank = rest.trim_start();
        (blank.is_empty() || blank.starts_with("//")).then_some(at + rest.len())
    }

    /// Where the comma after `at` is, past blanks and comments.
    fn comma_after(&self, at: usize) -> Option<usize> {
        let mut parser = Parser {
            text: &self.text,
            at,
            dialect: self.dialect,
        };
        parser.skip();
        (parser.peek() == Some(b',')).then_some(parser.at)
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    dialect: Dialect,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// Past blanks and, where they are allowed, comments.
    fn skip(&mut self) {
        while let Some(byte) = self.peek() {
            match byte {
                b' ' | b'\t' | b'\r' | b'\n' => self.at += 1,
                b'/' if self.dialect == Dialect::Comments
                    && self.text[self.at..].starts_with("//") =>
                {
                    let rest = &self.text[self.at..];
                    self.at += rest.find('\n').unwrap_or(rest.len());
                }
                _ => break,
            }
        }
    }

    fn fault<T>(&self, message: &str) -> Result<T, Fault> {
        Err(Fault {
            line: line_at(self.text, self.at),
            message: message.to_owned(),
        })
    }

    fn document(&mut self) -> Result<Node, Fault> {
        self.skip();
        let root = self.value(0)?;
        self.skip();
        if self.peek().is_some() {
            return self.fault("There is something after its end.");
        }
        Ok(root)
    }

    fn value(&mut self, depth: usize) -> Result<Node, Fault> {
        if depth > DEEPEST {
            return self.fault("It is nested too deep.");
        }
        let start = self.at;
        let kind = match self.peek() {
            None => return self.fault("It ends before it is complete."),
            Some(b'"') => Kind::Text(self.string()?),
            Some(b'{') => Kind::Object(self.object(depth)?),
            Some(b'[') => Kind::List(self.list(depth)?),
            Some(_) => self.word()?,
        };
        Ok(Node {
            start,
            end: self.at,
            kind,
        })
    }

    fn word(&mut self) -> Result<Kind, Fault> {
        let rest = &self.text[self.at..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.')))
            .unwrap_or(rest.len());
        let kind = match &rest[..end] {
            "null" => Kind::Null,
            "true" => Kind::Bool(true),
            "false" => Kind::Bool(false),
            number => match serde_json::from_str::<f64>(number) {
                Ok(number) => Kind::Number(number),
                Err(_) => return self.fault("A value was expected here."),
            },
        };
        self.at += end;
        Ok(kind)
    }

    fn string(&mut self) -> Result<String, Fault> {
        let rest = &self.text.as_bytes()[self.at + 1..];
        let mut end = 0;
        loop {
            match rest.get(end) {
                Some(b'"') => break,
                Some(b'\\') => end += 2,
                Some(b'\n') | None => return self.fault("A text has no closing quote."),
                Some(_) => end += 1,
            }
        }
        let whole = &self.text[self.at..self.at + end + 2];
        match serde_json::from_str(whole) {
            Ok(text) => {
                self.at += whole.len();
                Ok(text)
            }
            Err(_) => self.fault("A text has a character JSON does not allow."),
        }
    }

    /// Past the comma after a child, or its holder's end; whether the holder
    /// has ended.
    fn next(&mut self, close: u8, missing: &str) -> Result<bool, Fault> {
        self.skip();
        match self.peek() {
            Some(byte) if byte == close => {
                self.at += 1;
                Ok(true)
            }
            Some(b',') => {
                let comma = self.at;
                self.at += 1;
                self.skip();
                if self.peek() != Some(close) {
                    return Ok(false);
                }
                if self.dialect == Dialect::Strict {
                    self.at = comma;
                    return self.fault("There is a comma after the last item.");
                }
                self.at += 1;
                Ok(true)
            }
            None => self.fault("It ends before it is complete."),
            Some(_) => self.fault(missing),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Vec<Member>, Fault> {
        let mut members = Vec::new();
        self.at += 1;
        self.skip();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(members);
        }
        loop {
            let start = self.at;
            if self.peek() != Some(b'"') {
                return self.fault("A name in quotes was expected here.");
            }
            let key = self.string()?;
            self.skip();
            if self.peek() != Some(b':') {
                return self.fault("A colon was expected after the name.");
            }
            self.at += 1;
            self.skip();
            let value = self.value(depth + 1)?;
            members.push(Member { key, start, value });
            if self.next(b'}', "A comma or } was expected here.")? {
                return Ok(members);
            }
        }
    }

    fn list(&mut self, depth: usize) -> Result<Vec<Node>, Fault> {
        let mut items = Vec::new();
        self.at += 1;
        self.skip();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(items);
        }
        loop {
            items.push(self.value(depth + 1)?);
            if self.next(b']', "A comma or ] was expected here.")? {
                return Ok(items);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Step::{At, Key};
    use super::*;

    const MODELS: &str = r#"{
    // My own servers.
    "providers": {
        "ollama": {
            "baseUrl": "http://localhost:11434/v1", // the laptop
            "models": [
                { "id": "small" }, // quick
                { "id": "large", "contextWindow": 32768 }
            ],
        },
        /* not a comment to Pi */
    },
}
"#;

    fn models() -> Document {
        Document::parse(
            &MODELS.replace("        /* not a comment to Pi */\n", ""),
            Dialect::Comments,
        )
        .unwrap()
    }

    #[test]
    fn a_change_touches_only_its_own_bytes() {
        let mut file = models();
        let before = file.text().to_owned();
        let model = |at| [Key("providers"), Key("ollama"), Key("models"), At(at)];
        file.set(&[&model(1)[..], &[Key("contextWindow")]].concat(), &8192)
            .unwrap();
        assert_eq!(file.text(), before.replace("32768", "8192"));

        let mut file = models();
        file.set(&[&model(0)[..], &[Key("reasoning")]].concat(), &true)
            .unwrap();
        assert_eq!(
            file.text(),
            before.replace(
                r#"{ "id": "small" }"#,
                r#"{ "id": "small", "reasoning": true }"#
            )
        );

        let mut file = models();
        file.push(&model(0)[..3], &json!({ "id": "new" })).unwrap();
        assert_eq!(
            file.text(),
            before.replace(
                "\"contextWindow\": 32768 }\n",
                "\"contextWindow\": 32768 },\n                {\n                    \"id\": \"new\"\n                }\n"
            )
        );

        let mut file = models();
        file.set(&[Key("providers"), Key("lab")], &json!({ "baseUrl": "x" }))
            .unwrap();
        assert_eq!(
            file.text(),
            before.replace(
                "            ],\n        },\n",
                "            ],\n        },\n        \"lab\": {\n            \"baseUrl\": \"x\"\n        },\n"
            )
        );
    }

    #[test]
    fn what_is_taken_out_takes_its_line_its_comment_and_the_comma_it_needs() {
        let path = [Key("providers"), Key("ollama")];
        let mut file = models();
        let before = file.text().to_owned();
        file.remove(&[&path[..], &[Key("models"), At(0)]].concat())
            .unwrap();
        assert_eq!(
            file.text(),
            before.replace("                { \"id\": \"small\" }, // quick\n", "")
        );

        // The last one takes the comma before it.
        let mut file = models();
        file.remove(&[&path[..], &[Key("models"), At(1)]].concat())
            .unwrap();
        assert_eq!(
            file.text(),
            before
                .replace(
                    "                { \"id\": \"large\", \"contextWindow\": 32768 }\n",
                    ""
                )
                .replace("\"small\" },", "\"small\" }")
        );

        let mut file = models();
        file.remove(&path).unwrap();
        assert!(
            file.text()
                .contains("// My own servers.\n    \"providers\": {\n    },")
        );

        for (given, left) in [
            (r#"{"a": 1, "b": 2, "c": 3}"#, r#"{"a": 1, "c": 3}"#),
            (r#"{"a": 1, "b": 2}"#, r#"{"a": 1}"#),
            (r#"{"b": 2}"#, r#"{}"#),
            (r#"{"b": 1, "a": 1, "b": 2}"#, r#"{"a": 1}"#),
        ] {
            let mut file = Document::parse(given, Dialect::Strict).unwrap();
            file.remove(&[Key("b")]).unwrap();
            assert_eq!(file.text(), left);
        }
    }

    #[test]
    fn a_new_part_is_written_as_the_rest_of_the_file_is() {
        let mut file = Document::parse("{}", Dialect::Strict).unwrap();
        file.set(&[Key("a"), Key("b")], &["x"]).unwrap();
        assert_eq!(
            file.text(),
            "{\n  \"a\": {\n    \"b\": [\n      \"x\"\n    ]\n  }\n}"
        );
        let mut file =
            Document::parse("\u{feff}{\r\n\t\"a\": 1\r\n}\r\n", Dialect::Strict).unwrap();
        file.set(&[Key("b")], &["x"]).unwrap();
        assert_eq!(
            file.text(),
            "\u{feff}{\r\n\t\"a\": 1,\r\n\t\"b\": [\r\n\t\t\"x\"\r\n\t]\r\n}\r\n"
        );
        let mut file = Document::parse("{\n  // nothing yet\n}\n", Dialect::Comments).unwrap();
        file.set(&[Key("a")], &1).unwrap();
        assert_eq!(file.text(), "{\n  // nothing yet\n  \"a\": 1\n}\n");
        let mut file = Document::parse("{\n  \"a\": 1 // one\n}", Dialect::Comments).unwrap();
        file.set(&[Key("b")], &2).unwrap();
        assert_eq!(file.text(), "{\n  \"a\": 1, // one\n  \"b\": 2\n}");
    }

    #[test]
    fn what_pi_cannot_read_is_told_by_its_line_and_quotes_nothing() {
        for (text, dialect, line) in [
            ("{\n  \"a\": sk-secret\n}", Dialect::Comments, 2),
            ("{\n  \"a\": \"sk-secret\n}", Dialect::Comments, 2),
            ("{\n  \"a\": 1\n  \"b\": 2\n}", Dialect::Comments, 3),
            ("{\n  /* no */ \"a\": 1\n}", Dialect::Comments, 2),
            ("{\n  \"a\": 1,\n}", Dialect::Strict, 2),
            ("{\n  \"a\": 1 // one\n}", Dialect::Strict, 2),
            ("{\n  \"a\": 1", Dialect::Comments, 2),
            ("{} {}", Dialect::Comments, 1),
            ("", Dialect::Comments, 1),
        ] {
            let fault = Document::parse(text, dialect).unwrap_err();
            assert_eq!(fault.line, line, "{text}: {}", fault.message);
            assert!(!fault.message.contains("secret"));
        }
        let deep = "[".repeat(5000);
        assert!(Document::parse(&deep, Dialect::Strict).is_err());
    }
}
