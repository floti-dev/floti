//! Command lines, split into the simple commands they run, and the word
//! patterns of `command` rules.
//!
//! The splitter reads a line the way a POSIX shell would and refuses
//! anything it cannot read with confidence: a refusal means no rule can
//! allow the line. It splits on `;`, newlines, `&&`, `||`, `|`, `|&` and
//! `&`; a `$(...)` or backtick substitution is split as well, its commands
//! becoming parts of the line, and the word holding it is no longer exact.
//! Redirections to and from files become reads and writes of those files.
//!
//! It refuses subshells, groups and brace expansions (`(`, a `{` other than
//! `{}`, and a keyword where a command would start), arithmetic (`$((`), here-documents and here-strings,
//! process substitution, `$'...'` and `$"..."` quoting, unterminated quotes
//! and an operator with no command on one side. PowerShell lines meet the
//! same reading: `;`, `|`, `&&` and `||` split them, and what is PowerShell's
//! own (script blocks, `@(...)`, its backtick escapes) is refused or left
//! inexact, never read as something narrower than it is.

use super::path::glob_match;

/// One word of a command, unquoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Word {
    /// The word with quotes and escapes removed. What an expansion,
    /// substitution or wildcard stands for is not in it.
    pub text: String,
    /// The word as written.
    pub raw: String,
    /// Whether `text` is exactly what the shell passes: no variable,
    /// substitution or unquoted wildcard in it.
    pub exact: bool,
    /// Whether it is an assignment (`NAME=value`) before a command.
    assignment: bool,
}

/// A file a command's redirection reads or writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Redirect {
    Read(Word),
    Write(Word),
}

/// One simple command: its words and the files it redirects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SimpleCommand {
    pub words: Vec<Word>,
    pub redirects: Vec<Redirect>,
}

impl SimpleCommand {
    /// The words after any leading assignments: the command and its
    /// arguments.
    pub(super) fn command_words(&self) -> &[Word] {
        let skip = self.words.iter().take_while(|w| w.assignment).count();
        &self.words[skip..]
    }
}

/// Why a line could not be split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Unsplittable(pub &'static str);

/// How deep substitutions may nest before a line is refused.
const MAX_DEPTH: usize = 16;

/// Words that start a compound command in a POSIX shell or PowerShell,
/// which the splitter does not read.
const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "foreach", "while", "until", "do", "done", "case",
    "esac", "function", "filter", "select", "time", "coproc", "switch", "try", "catch", "finally",
    "trap", "param", "[[", "]]", "{", "}", "!",
];

/// The simple commands `line` runs, substitutions' commands included.
pub(super) fn split(line: &str) -> Result<Vec<SimpleCommand>, Unsplittable> {
    split_at_depth(line, 0)
}

fn split_at_depth(line: &str, depth: usize) -> Result<Vec<SimpleCommand>, Unsplittable> {
    if depth > MAX_DEPTH {
        return Err(Unsplittable("substitutions nest too deep"));
    }
    let mut parser = Parser {
        chars: line.chars().collect(),
        pos: 0,
        depth,
    };
    let commands = parser.list(None)?;
    if commands.is_empty() {
        return Err(Unsplittable("there is no command"));
    }
    Ok(commands)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    depth: usize,
}

/// What separates one command from the next.
#[derive(PartialEq, Eq)]
enum Separator {
    /// A newline: an empty command before it is fine.
    Newline,
    /// `;` or `&`: needs a command before it.
    End,
    /// `&&`, `||`, `|`, `|&`: needs a command on both sides.
    Join,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    /// The commands up to the end, or up to `close` (`)` of a `$(`).
    fn list(&mut self, close: Option<char>) -> Result<Vec<SimpleCommand>, Unsplittable> {
        let mut out = Vec::new();
        let mut current = SimpleCommand::default();
        let mut joined = false;
        loop {
            self.skip_blanks();
            let Some(c) = self.peek() else {
                if close.is_some() {
                    return Err(Unsplittable("a substitution is not closed"));
                }
                break;
            };
            if Some(c) == close {
                self.pos += 1;
                break;
            }
            let separator = match c {
                '\n' => {
                    self.pos += 1;
                    Some(Separator::Newline)
                }
                ';' => {
                    self.pos += 1;
                    if self.peek() == Some(';') {
                        return Err(Unsplittable("`;;` belongs to a case statement"));
                    }
                    Some(Separator::End)
                }
                '&' if self.peek_at(1) == Some('&') => {
                    self.pos += 2;
                    Some(Separator::Join)
                }
                '&' if self.peek_at(1) == Some('>') => None,
                '&' => {
                    self.pos += 1;
                    Some(Separator::End)
                }
                '|' => {
                    self.pos += 1;
                    if matches!(self.peek(), Some('|' | '&')) {
                        self.pos += 1;
                    }
                    Some(Separator::Join)
                }
                _ => None,
            };
            if let Some(separator) = separator {
                if current.words.is_empty() && current.redirects.is_empty() {
                    // Blank lines, and a line break after `&&` or `|`.
                    if separator == Separator::Newline {
                        continue;
                    }
                    return Err(Unsplittable("an operator has no command before it"));
                }
                out.push(std::mem::take(&mut current));
                joined = separator == Separator::Join;
                continue;
            }
            if c == '#' {
                self.skip_comment();
                continue;
            }
            if c == '<' || c == '>' || c == '&' {
                if let Some(redirect) = self.redirect(close, &mut out)? {
                    current.redirects.push(redirect);
                }
                continue;
            }
            let word = self.word(close, &mut out)?;
            // A number written right against `<` or `>` names a stream.
            if word.raw.chars().all(|c| c.is_ascii_digit())
                && matches!(self.peek(), Some('<' | '>'))
            {
                if let Some(redirect) = self.redirect(close, &mut out)? {
                    current.redirects.push(redirect);
                }
                continue;
            }
            let starts_command = current.command_words().is_empty() && !word.assignment;
            if starts_command && KEYWORDS.contains(&word.raw.to_lowercase().as_str()) {
                return Err(Unsplittable("a compound command"));
            }
            current.words.push(word);
            joined = false;
        }
        if joined {
            return Err(Unsplittable("an operator has no command after it"));
        }
        if !current.words.is_empty() || !current.redirects.is_empty() {
            out.push(current);
        }
        Ok(out)
    }

    fn skip_blanks(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\r' {
                self.pos += 1;
            } else if c == '\\' && self.peek_at(1) == Some('\n') {
                self.pos += 2;
            } else {
                break;
            }
        }
    }

    fn skip_comment(&mut self) {
        while let Some(c) = self.peek() {
            if c == '\n' {
                break;
            }
            self.pos += 1;
        }
    }

    /// A redirection at `<`, `>` or `&>`. Duplicating or closing a stream
    /// (`2>&1`, `>&-`) touches no file and gives nothing.
    fn redirect(
        &mut self,
        close: Option<char>,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<Option<Redirect>, Unsplittable> {
        let c = self.peek().expect("at a redirection");
        self.pos += 1;
        let write = match c {
            '&' => {
                // `&>` and `&>>`.
                self.pos += 1;
                if self.peek() == Some('>') {
                    self.pos += 1;
                }
                true
            }
            '>' => {
                match self.peek() {
                    Some('>' | '|') => self.pos += 1,
                    Some('(') => return Err(Unsplittable("process substitution")),
                    Some('&') => {
                        self.pos += 1;
                        if self.duplicate() {
                            return Ok(None);
                        }
                    }
                    _ => {}
                }
                true
            }
            _ => {
                match self.peek() {
                    Some('<') => return Err(Unsplittable("a here-document or here-string")),
                    Some('>') => return Err(Unsplittable("`<>` opens a file both ways")),
                    Some('(') => return Err(Unsplittable("process substitution")),
                    Some('&') => {
                        self.pos += 1;
                        if self.duplicate() {
                            return Ok(None);
                        }
                        return Err(Unsplittable("`<&` names no stream"));
                    }
                    _ => {}
                }
                false
            }
        };
        self.skip_blanks();
        match self.peek() {
            None | Some('\n' | ';' | '|' | '&' | '<' | '>' | '#') => {
                return Err(Unsplittable("a redirection names no file"));
            }
            Some(c) if Some(c) == close => {
                return Err(Unsplittable("a redirection names no file"));
            }
            _ => {}
        }
        let target = self.word(close, subs)?;
        Ok(Some(if write {
            Redirect::Write(target)
        } else {
            Redirect::Read(target)
        }))
    }

    /// After `>&` or `<&`: a stream number or `-`, consumed.
    fn duplicate(&mut self) -> bool {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == start && self.peek() == Some('-') {
            self.pos += 1;
        }
        if self.pos > start && !self.peek().is_some_and(is_word_char_start) {
            return true;
        }
        self.pos = start;
        false
    }

    /// One word, with any substitution's commands added to `subs`.
    fn word(
        &mut self,
        close: Option<char>,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<Word, Unsplittable> {
        let start = self.pos;
        let mut text = String::new();
        let mut exact = true;
        // While the word is still `NAME` unquoted, an `=` makes it an
        // assignment.
        let mut name_so_far = true;
        let mut assignment = false;
        while let Some(c) = self.peek() {
            if Some(c) == close
                || matches!(c, ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '<' | '>')
            {
                break;
            }
            if name_so_far && !assignment {
                let continues_name =
                    c == '_' || c.is_ascii_alphabetic() || (!text.is_empty() && c.is_ascii_digit());
                if c == '=' && !text.is_empty() {
                    assignment = true;
                } else if !continues_name {
                    name_so_far = false;
                }
            }
            match c {
                '\'' => {
                    self.pos += 1;
                    loop {
                        match self.peek() {
                            None => return Err(Unsplittable("a quote is not closed")),
                            Some('\'') => break,
                            Some(c) => text.push(c),
                        }
                        self.pos += 1;
                    }
                    self.pos += 1;
                }
                '"' => {
                    self.pos += 1;
                    self.double_quoted(&mut text, &mut exact, subs)?;
                }
                '\\' => {
                    self.pos += 1;
                    match self.peek() {
                        None => return Err(Unsplittable("a line ends in an escape")),
                        Some('\n') => {}
                        Some(c) => text.push(c),
                    }
                    self.pos += 1;
                }
                '$' => self.dollar(&mut text, &mut exact, subs)?,
                '`' => self.backticks(&mut exact, subs)?,
                '(' | ')' => return Err(Unsplittable("a subshell, group or array")),
                // `{}` is literal; any other brace may be a brace expansion
                // or a PowerShell script block, which run as more than
                // they show.
                '{' if self.peek_at(1) == Some('}') => {
                    text.push_str("{}");
                    self.pos += 2;
                }
                '{' | '}' => return Err(Unsplittable("a brace expansion or script block")),
                '*' | '?' | '[' | ']' => {
                    exact = false;
                    text.push(c);
                    self.pos += 1;
                }
                c => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
        let raw: String = self.chars[start..self.pos].iter().collect();
        Ok(Word {
            text,
            raw,
            exact,
            assignment,
        })
    }

    fn double_quoted(
        &mut self,
        text: &mut String,
        exact: &mut bool,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<(), Unsplittable> {
        loop {
            match self.peek() {
                None => return Err(Unsplittable("a quote is not closed")),
                Some('"') => {
                    self.pos += 1;
                    return Ok(());
                }
                Some('\\') => {
                    self.pos += 1;
                    match self.peek() {
                        None => return Err(Unsplittable("a quote is not closed")),
                        Some('\n') => {}
                        Some(c @ ('$' | '`' | '"' | '\\')) => text.push(c),
                        Some(c) => {
                            text.push('\\');
                            text.push(c);
                        }
                    }
                    self.pos += 1;
                }
                Some('$') => self.dollar(text, exact, subs)?,
                Some('`') => self.backticks(exact, subs)?,
                Some(c) => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    /// At `$`: a substitution, a variable, or a plain `$`.
    fn dollar(
        &mut self,
        text: &mut String,
        exact: &mut bool,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<(), Unsplittable> {
        self.pos += 1;
        match self.peek() {
            Some('(') => {
                if self.peek_at(1) == Some('(') {
                    return Err(Unsplittable("arithmetic"));
                }
                self.pos += 1;
                if self.depth >= MAX_DEPTH {
                    return Err(Unsplittable("substitutions nest too deep"));
                }
                self.depth += 1;
                let inner = self.list(Some(')'))?;
                self.depth -= 1;
                subs.extend(inner);
                *exact = false;
            }
            Some('{') => {
                self.pos += 1;
                loop {
                    match self.peek() {
                        None => return Err(Unsplittable("a `${` is not closed")),
                        Some('}') => break,
                        Some('$' | '`' | '(' | '\'' | '"' | '\\') => {
                            return Err(Unsplittable("an expansion inside `${...}`"));
                        }
                        Some(_) => self.pos += 1,
                    }
                }
                self.pos += 1;
                *exact = false;
            }
            Some(c) if c == '_' || c.is_ascii_alphabetic() => {
                while self
                    .peek()
                    .is_some_and(|c| c == '_' || c.is_ascii_alphanumeric())
                {
                    self.pos += 1;
                }
                *exact = false;
            }
            Some(c) if c.is_ascii_digit() || "?@*#$!-".contains(c) => {
                self.pos += 1;
                *exact = false;
            }
            Some('\'' | '"') => return Err(Unsplittable("`$'...'` or `$\"...\"` quoting")),
            _ => text.push('$'),
        }
        Ok(())
    }

    /// At a backtick: the commands up to the next one.
    fn backticks(
        &mut self,
        exact: &mut bool,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<(), Unsplittable> {
        self.pos += 1;
        let start = self.pos;
        loop {
            match self.peek() {
                None => return Err(Unsplittable("a backtick is not closed")),
                Some('`') => break,
                // Escapes inside backticks follow rules of their own.
                Some('\\') => return Err(Unsplittable("an escape inside backticks")),
                Some(_) => self.pos += 1,
            }
        }
        let inner: String = self.chars[start..self.pos].iter().collect();
        self.pos += 1;
        subs.extend(split_at_depth(&inner, self.depth + 1)?);
        *exact = false;
        Ok(())
    }
}

fn is_word_char_start(c: char) -> bool {
    !matches!(
        c,
        ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '<' | '>' | ')'
    )
}

/// The words of a `command` rule: `git status` is exactly that command,
/// `git status *` that command with any arguments or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CommandPattern(Vec<PatternWord>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum PatternWord {
    /// `*` alone: any number of words, none included.
    Any,
    Literal(String),
    /// A word with `*` in it: any run of characters there.
    Glob(String),
}

impl CommandPattern {
    /// The rule's words, read with the splitter. A rule names one simple
    /// command, with no redirection and nothing the shell would expand.
    pub(super) fn parse(subject: &str) -> Result<Self, String> {
        let commands =
            split(subject).map_err(|Unsplittable(why)| format!("it cannot be read: {why}"))?;
        let [command] = commands.as_slice() else {
            return Err("a command rule names one simple command".into());
        };
        if !command.redirects.is_empty() {
            return Err("a command rule cannot redirect".into());
        }
        let words = command
            .words
            .iter()
            .map(|word| {
                if word.raw == "*" {
                    Ok(PatternWord::Any)
                } else if word.exact {
                    Ok(PatternWord::Literal(word.text.clone()))
                } else if word.text.contains('*')
                    && !word.raw.contains(['$', '`', '?', '[', ']', '{', '}'])
                {
                    Ok(PatternWord::Glob(word.text.clone()))
                } else {
                    Err(format!("`{}` is not a word a rule can name", word.raw))
                }
            })
            .collect::<Result<_, _>>()?;
        Ok(Self(words))
    }

    /// Whether this is `*`: every command.
    pub(super) fn names_every_command(&self) -> bool {
        self.0.iter().all(|word| *word == PatternWord::Any)
    }

    /// Whether `words` match. An inexact word matches only `*`.
    ///
    /// `lenient` is for deny and ask rules, which must not miss a command
    /// written another way: an inexact word matches any rule word, and the
    /// command is compared by its program name, so `rm` names `/bin/rm`,
    /// `RM` and `rm.exe` too.
    pub(super) fn matches(&self, words: &[Word], lenient: bool) -> bool {
        let pattern = &self.0;
        let mut reachable = vec![false; words.len() + 1];
        reachable[0] = true;
        for part in pattern {
            let mut next = vec![false; words.len() + 1];
            for j in 0..=words.len() {
                if !reachable[j] {
                    continue;
                }
                match part {
                    PatternWord::Any => next[j..].iter_mut().for_each(|r| *r = true),
                    PatternWord::Literal(literal) => {
                        let same = |text: &str| {
                            text == literal
                                || (lenient
                                    && j == 0
                                    && program_name(text) == program_name(literal))
                        };
                        if words.get(j).is_some_and(|w| word_is(w, lenient, same)) {
                            next[j + 1] = true;
                        }
                    }
                    PatternWord::Glob(glob) => {
                        if words
                            .get(j)
                            .is_some_and(|w| word_is(w, lenient, |t| glob_match(glob, t, false)))
                        {
                            next[j + 1] = true;
                        }
                    }
                }
            }
            reachable = next;
        }
        reachable[words.len()]
    }
}

fn word_is(word: &Word, lenient: bool, test: impl Fn(&str) -> bool) -> bool {
    if word.exact {
        test(&word.text)
    } else {
        lenient
    }
}

/// A program as named on any OS: no folder, no Windows program extension,
/// no case.
fn program_name(text: &str) -> String {
    let name = text
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(text)
        .to_lowercase();
    [".exe", ".cmd", ".bat", ".com"]
        .iter()
        .find_map(|ext| name.strip_suffix(ext).filter(|stem| !stem.is_empty()))
        .map_or_else(|| name.clone(), str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each command as its words' text, ` `-joined, with redirects after.
    fn parts(line: &str) -> Vec<String> {
        split(line)
            .unwrap_or_else(|e| panic!("{line:?} did not split: {}", e.0))
            .iter()
            .map(|command| {
                let mut out: Vec<String> = command
                    .words
                    .iter()
                    .map(|w| {
                        if w.exact {
                            w.text.clone()
                        } else {
                            format!("~{}", w.text)
                        }
                    })
                    .collect();
                for redirect in &command.redirects {
                    out.push(match redirect {
                        Redirect::Read(w) => format!("<{}", w.text),
                        Redirect::Write(w) => format!(">{}", w.text),
                    });
                }
                out.join(" ")
            })
            .collect()
    }

    fn refused(line: &str) {
        assert!(
            split(line).is_err(),
            "{line:?} should not split: {:?}",
            split(line)
        );
    }

    #[test]
    fn splits_on_every_operator() {
        assert_eq!(parts("git status"), ["git status"]);
        assert_eq!(parts("a; b"), ["a", "b"]);
        assert_eq!(parts("a && b || c"), ["a", "b", "c"]);
        assert_eq!(parts("a | b |& c"), ["a", "b", "c"]);
        assert_eq!(parts("a & b &"), ["a", "b"]);
        assert_eq!(parts("a\nb\r\n\nc"), ["a", "b", "c"]);
        assert_eq!(parts("a;b&&c||d|e"), ["a", "b", "c", "d", "e"]);
        assert_eq!(parts("a ;"), ["a"]);
        assert_eq!(parts("a &&\n  b |\n c"), ["a", "b", "c"]);
    }

    #[test]
    fn quotes_keep_operators_inside_one_word() {
        assert_eq!(parts("echo 'a; rm -rf /'"), ["echo a; rm -rf /"]);
        assert_eq!(parts(r#"echo "a && b" c"#), ["echo a && b c"]);
        assert_eq!(
            parts(r#"git commit -m "it's \"done\"""#),
            [r#"git commit -m it's "done""#]
        );
        assert_eq!(parts(r"echo a\;b"), ["echo a;b"]);
        assert_eq!(parts("git log \\\n  --oneline"), ["git log --oneline"]);
        assert_eq!(
            parts(r#"cd "C:\Program Files\x""#),
            [r"cd C:\Program Files\x"]
        );
        assert_eq!(parts("echo hi # rm -rf /"), ["echo hi"]);
        assert_eq!(parts("echo a#b"), ["echo a#b"]);
    }

    #[test]
    fn substitutions_are_parts_of_the_line() {
        assert_eq!(parts("echo $(rm -rf /)"), ["rm -rf /", "echo ~"]);
        assert_eq!(parts("echo `rm -rf /`"), ["rm -rf /", "echo ~"]);
        assert_eq!(
            parts(r#"git commit -m "$(cat msg)""#),
            ["cat msg", "git commit -m ~"]
        );
        assert_eq!(parts("a $(b $(c))"), ["c", "b ~", "a ~"]);
        assert_eq!(parts("x=$(id) git status"), ["id", "~x= git status"]);
        assert_eq!(parts("echo $HOME ${USER} $1"), ["echo ~ ~ ~"]);
        assert_eq!(parts("echo 'it costs $5'"), ["echo it costs $5"]);
        assert_eq!(parts("echo $"), ["echo $"]);
    }

    #[test]
    fn redirections_become_files() {
        assert_eq!(parts("echo hi > out.txt"), ["echo hi >out.txt"]);
        assert_eq!(parts("echo hi>>log"), ["echo hi >log"]);
        assert_eq!(parts("sort < in > out"), ["sort <in >out"]);
        assert_eq!(parts("cmd 2>&1 | tail"), ["cmd", "tail"]);
        assert_eq!(parts("cmd 2>err.txt"), ["cmd >err.txt"]);
        assert_eq!(parts("cmd &> all.txt"), ["cmd >all.txt"]);
        assert_eq!(parts("cmd >&2"), ["cmd"]);
        assert_eq!(parts("cmd >&out.txt"), ["cmd >out.txt"]);
        assert_eq!(parts("cmd >&2x"), ["cmd >2x"]);
        assert_eq!(parts("cmd > \"my file.txt\""), ["cmd >my file.txt"]);
        assert_eq!(parts("> f"), [">f"]);
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        refused("");
        refused("   ");
        refused("echo 'open");
        refused("echo \"open");
        refused("echo $(open");
        refused("echo `open");
        refused("echo \\");
        refused("(cd x; rm y)");
        refused("{ rm x; }");
        refused("echo $((1 + 2))");
        refused("cat <<EOF\nrm -rf /\nEOF");
        refused("cat <<< text");
        refused("diff <(ls a) <(ls b)");
        refused("tee >(rm x)");
        refused("echo $'a\\nb'");
        refused("if true; then rm x; fi");
        refused("for f in *; do rm $f; done");
        refused("case x in a) ;; esac");
        refused("; ls");
        refused("ls && ");
        refused("ls | | wc");
        refused("&& ls");
        refused("ls >");
        refused("ls > | x");
        refused("echo ${a:-$(rm x)}");
        refused("echo `a \\` b`");
        refused("f() { rm x; }");
        refused(&format!("{}x{}", "$(".repeat(20), ")".repeat(20)));
    }

    #[test]
    fn powershell_lines() {
        assert_eq!(
            parts("Get-ChildItem; Remove-Item x"),
            ["Get-ChildItem", "Remove-Item x"]
        );
        assert_eq!(
            parts("git status | Select-String main"),
            ["git status", "Select-String main"]
        );
        assert_eq!(
            parts("npm test && npm run lint"),
            ["npm test", "npm run lint"]
        );
        assert_eq!(parts("echo $env:PATH"), ["echo ~:PATH"]);
        assert_eq!(
            parts("Write-Output $(Remove-Item x)"),
            ["Remove-Item x", "Write-Output ~"]
        );
        refused("Get-ChildItem | ForEach-Object { Remove-Item $_ }");
        refused("@(1, 2) | % { $_ }");
        refused("& 'C:\\tool.exe' arg");
        refused("foreach ($f in $files) { rm $f }");
        refused("Write-Host \"a`nb\"");
        refused("<# comment #> rm x");
    }

    #[test]
    fn wildcards_and_braces_are_not_exact() {
        assert_eq!(parts("rm *.rs"), ["rm ~*.rs"]);
        assert_eq!(parts("/bin/r? -rf x"), ["~/bin/r? -rf x"]);
        assert_eq!(parts("find . -exec rm {} ;"), ["find . -exec rm {}"]);
        refused("{rm,-rf,x}");
        refused("echo a{b,c}");
        assert_eq!(parts("rm '*.rs'"), ["rm *.rs"]);
    }

    #[test]
    fn assignments_come_before_the_command() {
        let commands = split("A=1 B=\"x y\" git status").unwrap();
        let words: Vec<_> = commands[0]
            .command_words()
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        assert_eq!(words, ["git", "status"]);
        let commands = split("git A=1").unwrap();
        assert_eq!(commands[0].command_words().len(), 2);
        let commands = split("'A'=1 x").unwrap();
        assert_eq!(
            commands[0].command_words().len(),
            2,
            "a quoted name is no assignment"
        );
    }

    fn rule_matches(rule: &str, line: &str) -> bool {
        let pattern = CommandPattern::parse(rule).unwrap();
        let commands = split(line).unwrap();
        pattern.matches(&commands.last().unwrap().words, false)
    }

    #[test]
    fn rules_match_leading_words() {
        assert!(rule_matches("git status", "git status"));
        assert!(!rule_matches("git status", "git status --short"));
        assert!(rule_matches("git status *", "git status"));
        assert!(rule_matches("git status *", "git status --short -b"));
        assert!(!rule_matches("git status *", "git statusx"));
        assert!(!rule_matches("git status *", "git push"));
        assert!(rule_matches("*", "anything at all"));
        assert!(rule_matches("git * --dry-run", "git push origin --dry-run"));
        assert!(rule_matches("npm run test:*", "npm run test:unit"));
        assert!(rule_matches(
            "git log --format=a,b *",
            "git log --format=a,b -3"
        ));
        assert!(rule_matches("cat 'my file.txt'", "cat \"my file.txt\""));
        assert!(
            !rule_matches("git status *", "git $(x)"),
            "an inexact word is no literal"
        );
        assert!(rule_matches("git *", "git $(x)"));
    }

    #[test]
    fn deny_rules_match_leniently() {
        let pattern = CommandPattern::parse("rm *").unwrap();
        let lenient = |line: &str| pattern.matches(&split(line).unwrap()[0].words, true);
        let strict = |line: &str| pattern.matches(&split(line).unwrap()[0].words, false);
        assert!(!strict("$RM -rf /"));
        assert!(lenient("$RM -rf /"));
        for line in [
            "/bin/rm -rf x",
            "RM x",
            r#""C:\tools\rm.exe" x"#,
            "rm.EXE x",
        ] {
            assert!(!strict(line), "{line}");
            assert!(lenient(line), "{line}");
        }
        assert!(!lenient("rmdir x"));
        assert!(!lenient("echo rm"));
    }

    #[test]
    fn rule_words_are_one_plain_command() {
        let refused = |rule: &str| CommandPattern::parse(rule).unwrap_err();
        assert_eq!(refused("a; b"), "a command rule names one simple command");
        assert_eq!(refused("a > f"), "a command rule cannot redirect");
        assert_eq!(
            refused("echo $HOME"),
            "`$HOME` is not a word a rule can name"
        );
        assert_eq!(refused("ls ?"), "`?` is not a word a rule can name");
        assert_eq!(refused(""), "it cannot be read: there is no command");
        assert!(refused("echo 'x").starts_with("it cannot be read"));
    }
}
