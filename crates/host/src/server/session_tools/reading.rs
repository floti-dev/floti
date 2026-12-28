//! `session_read`: the conversation of any session, running, ended or past,
//! as Markdown.
//!
//! **It reads what the chat and History read**: the agent's own record by the
//! backend's reader ([`crate::conversation::whole`]), and where the agent no
//! longer has one, what the archive kept. Nothing is typed into the session
//! or changed in it.
//!
//! **An answer is the newest part**, as many whole blocks as
//! [`ANSWER_CHARS`] holds, and names the place the part before it is read
//! from. A block longer than an answer is given in parts, its end first: its
//! place is its id, `@` and how many of its characters are still to read.
//!
//! **A search** gives the places a text is found the same way, each with the
//! lines round it and the place to read on from.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use floti_protocol::channels::sessions::{
    ArchiveMessage, ArchiveRole, BlockBody, ConversationBlock, LiveSession, ToolState,
};
use serde_json::Value;

use super::past::{handle, past_named};
use super::{HANDLES, STILL_STARTING, SessionsWorld, describe_handle_gone, problem, text};
use crate::agent::live::block;
use crate::agent_config::time::iso;
use crate::agent_tools::{CallToolResult, JsonObject};

/// How many characters of a conversation one answer holds: what a reader has
/// room for.
const ANSWER_CHARS: usize = 20_000;

/// How many lines a place found is shown with, before it and after it.
const LINES_ROUND: usize = 2;

/// How many characters of a line a place found is shown with.
const LINE_CHARS: usize = 400;

/// How many of them come before it.
const LINE_LEAD: usize = 150;

/// Whose conversation is read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ReadOf {
    /// A session this host runs or ran, by its number.
    Session(u64),
    /// A past session, by its conversation.
    Past(String),
    /// A running session Floti did not start, as it was listed.
    Elsewhere(Box<LiveSession>),
}

/// Where a conversation was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kept {
    /// Its agent's record.
    File(PathBuf),
    /// The archive: its agent no longer has it.
    Archive,
    /// Nothing is recorded yet.
    Nowhere,
}

/// A conversation as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recorded {
    /// What its session is called.
    pub name: String,
    pub backend: String,
    pub kept: Kept,
    /// Its blocks in order, each by its id with its Markdown.
    pub parts: Vec<(String, String)>,
}

/// `session_read`.
pub(super) async fn read(world: Arc<dyn SessionsWorld>, arguments: &JsonObject) -> CallToolResult {
    let asked = match Asked::of(arguments) {
        Ok(asked) => asked,
        Err(why) => return problem(&why),
    };
    let done = tokio::task::spawn_blocking(move || {
        let of = asked.which.find(world.as_ref())?;
        // A search looks in what the calls printed too.
        let output = asked.output || asked.search.is_some();
        let recorded = world.conversation(&of, &|block| markdown(block, output))?;
        match &asked.search {
            Some(search) => places(recorded, search, asked.before.as_deref()),
            None => newest(recorded, asked.before.as_deref()),
        }
    });
    match done.await {
        Ok(Ok(said)) => text(said),
        Ok(Err(why)) => problem(&why),
        Err(_) => problem(STILL_STARTING),
    }
}

/// Which session, as it was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Which {
    Number(u64),
    /// As sessions_list prints it after "session".
    Listed(String),
    /// As sessions_history prints it after "past".
    Past(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    which: Which,
    output: bool,
    before: Option<String>,
    search: Option<String>,
}

impl Asked {
    fn of(arguments: &JsonObject) -> Result<Self, String> {
        let given = |name| arguments.get(name).filter(|value| !value.is_null());
        let words = |name| match given(name) {
            None => Ok(None),
            Some(Value::String(words)) => {
                Ok(Some(words.trim().to_owned()).filter(|words| !words.is_empty()))
            }
            Some(_) => Err(format!("{name} is text.")),
        };
        let which = match (given("session"), given("past")) {
            (Some(_), Some(_)) => return Err("Give either session or past, not both.".to_owned()),
            (None, Some(_)) => Which::Past(handle(arguments)?),
            (session, None) => session.and_then(numbered).ok_or(
                "Give session: a number or handle from sessions_list, or past: a handle from sessions_history.",
            )?,
        };
        let output = match given("output") {
            None => false,
            Some(Value::Bool(output)) => *output,
            Some(_) => return Err("output is true or false.".to_owned()),
        };
        Ok(Self {
            which,
            output,
            before: words("before")?,
            search: words("search")?,
        })
    }
}

/// The session in `session`.
pub(super) fn session_given(arguments: &JsonObject) -> Result<Which, String> {
    arguments
        .get("session")
        .and_then(numbered)
        .ok_or_else(|| "Give session: a number or handle from sessions_list.".to_owned())
}

/// The session `given` names: its number, or ten hex digits for the handle.
fn numbered(given: &Value) -> Option<Which> {
    if let Some(number) = given.as_u64() {
        return Some(Which::Number(number));
    }
    let word = given.as_str()?.split_whitespace().last()?;
    if word.len() == 10 && word.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return Some(Which::Listed(word.to_ascii_lowercase()));
    }
    word.parse().ok().map(Which::Number)
}

impl Which {
    fn find(&self, world: &dyn SessionsWorld) -> Result<ReadOf, String> {
        match self {
            Self::Number(number) => Ok(ReadOf::Session(*number)),
            Self::Past(past) => past_named(world.past_conversations(true)?, past).map(ReadOf::Past),
            Self::Listed(handle) => {
                let overview = world.overview().ok_or(STILL_STARTING)?;
                let listed = overview
                    .sessions
                    .into_iter()
                    .find(|session| HANDLES.of(session) == *handle)
                    .ok_or_else(|| describe_handle_gone(handle))?;
                Ok(match listed.host_session_id {
                    Some(number) => ReadOf::Session(number),
                    None => ReadOf::Elsewhere(Box::new(listed)),
                })
            }
        }
    }
}

/// `message`, as the archive kept it, as a block.
pub(super) fn archived(message: ArchiveMessage) -> ConversationBlock {
    let text = message.text;
    let body = match (message.role, message.thinking) {
        (ArchiveRole::User, _) => BlockBody::User { text },
        (ArchiveRole::Assistant, true) => BlockBody::Thinking { text },
        (ArchiveRole::Assistant, false) => BlockBody::Assistant { text },
    };
    block(message.uuid, message.at, body)
}

/// `block` as Markdown: who said it and when, then all of what they said, or
/// a call on one line, with what it printed where `output` asks for it.
fn markdown(block: &ConversationBlock, output: bool) -> String {
    let said = |who: &str, text: &str| format!("**{who}** {}\n{text}", moment(block.at));
    let mut written = match &block.body {
        BlockBody::User { text } => said("User", text),
        BlockBody::Assistant { text } => said("Agent", text),
        BlockBody::Thinking { text } => said("Agent, thinking", text),
        BlockBody::Tool {
            name,
            summary,
            state,
            output: printed,
            ..
        } => match printed {
            // What another session said, which its record holds as a call.
            Some(printed) if name.starts_with("Message from ") => said(name, &printed.text),
            _ => {
                let state = match state {
                    ToolState::Running => " (running)",
                    ToolState::Done => "",
                    ToolState::Failed => " (failed)",
                };
                let on = if summary.is_empty() { "" } else { ": " };
                let mut line = format!("- {name}{on}{summary}{state}");
                if let Some(printed) = printed.as_ref().filter(|_| output) {
                    let fence = fence_for(&printed.text);
                    let text = printed.text.trim_end();
                    line.push_str(&format!("\n{fence}\n{text}\n{fence}"));
                    if printed.truncated {
                        line.push_str("\n(It printed more.)");
                    }
                }
                line
            }
        },
    };
    for picture in &block.pictures {
        let size = picture
            .width
            .zip(picture.height)
            .map(|(width, height)| format!(", {width}x{height}"))
            .unwrap_or_default();
        written.push_str(&format!("\n[picture: {}{size}]", picture.media_type));
    }
    written
}

/// A fence longer than any run of backticks in `text`.
fn fence_for(text: &str) -> String {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    "`".repeat(longest.max(2) + 1)
}

/// `at` to the second, in UTC.
fn moment(at: u64) -> String {
    let whole = iso(at);
    whole
        .split_once('.')
        .map_or_else(|| whole.clone(), |(second, _)| format!("{second}Z"))
}

/// The newest part of a conversation, or the part before the place `before`.
fn newest(recorded: Recorded, before: Option<&str>) -> Result<String, String> {
    let head = head_of(&recorded);
    let mut parts = recorded.parts;
    let all = parts.len();
    if all == 0 {
        return Ok(head);
    }
    let until = Place::of(&parts, before)?;
    parts.truncate(until.parts);
    until.cut(parts.last_mut().map(|(_, text)| text));
    let page = Page::ending(parts);
    let shown = page.first + 1..=page.first + page.texts.len();
    let mut lines = vec![
        head,
        match (shown.start(), shown.end()) {
            (first, last) if first == last => format!("Part {last} of {all}."),
            (first, last) => format!("Parts {first} to {last} of {all}, the newest last."),
        },
    ];
    lines.push(match &page.before {
        Some(place) if page.first == 0 => {
            format!("The beginning of this part is still to read: pass before \"{place}\".")
        }
        Some(place) => format!(
            "{} before these: pass before \"{place}\" to read on towards the beginning.",
            counted(page.first, "part")
        ),
        None => "This is its beginning.".to_owned(),
    });
    Ok(format!(
        "{}\n\n{}",
        lines.join("\n"),
        page.texts.join("\n\n")
    ))
}

/// The places `search` is found in a conversation, the newest that fit an
/// answer, or those before the place `before`.
fn places(recorded: Recorded, search: &str, before: Option<&str>) -> Result<String, String> {
    let head = head_of(&recorded);
    let parts = recorded.parts;
    let until = Place::of(&parts, before)?;
    let sought = Sought::new(&parts, search);
    let found: Vec<Option<String>> = parts.iter().map(|(_, text)| sought.round(text)).collect();
    let all = found.iter().flatten().count();
    if all == 0 {
        return Ok(format!("{head}\n\"{search}\" is not in it."));
    }
    let mut hits: Vec<(String, String)> = found
        .into_iter()
        .take(until.parts)
        .enumerate()
        .filter_map(|(at, lines)| {
            let lines = lines?;
            let there = match parts.get(at + 1) {
                Some((next, _)) => format!("(read it with before \"{next}\")"),
                None => "(in the newest part)".to_owned(),
            };
            Some((parts[at].0.clone(), format!("{lines}\n{there}")))
        })
        .collect();
    // A place within a part that was cut is one within what was found in it.
    if hits.last().map(|(id, _)| id) == until.parts.checked_sub(1).map(|at| &parts[at].0) {
        until.cut(hits.last_mut().map(|(_, text)| text));
    }
    if hits.is_empty() {
        return Ok(format!("{head}\n\"{search}\" is nowhere before that."));
    }
    let page = Page::ending(hits);
    let earlier = match &page.before {
        Some(place) => {
            format!("\nFor those before these, pass before \"{place}\" with the search.")
        }
        None => String::new(),
    };
    Ok(format!(
        "{head}\n\"{search}\" is in {} of its {}; {} here, the newest last.{earlier}\n\n{}",
        all,
        counted(parts.len(), "part"),
        page.texts.len(),
        page.texts.join("\n\n")
    ))
}

/// What is read, and where it is kept.
fn head_of(recorded: &Recorded) -> String {
    let which = format!("\"{}\" on {}.", recorded.name, recorded.backend);
    match &recorded.kept {
        Kept::File(file) => format!("{which}\nFile: {}", file.display()),
        Kept::Archive => format!(
            "{which}\nIts agent no longer has it. This is the text Floti's archive kept, with no more of a tool call than its name."
        ),
        Kept::Nowhere => format!("{which}\nNothing has been said in it yet."),
    }
}

fn counted(many: usize, what: &str) -> String {
    match many {
        1 => format!("1 {what}"),
        many => format!("{many} {what}s"),
    }
}

/// Where a read ends: so many parts, and of the last so many characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    parts: usize,
    chars: Option<usize>,
}

impl Place {
    fn of(parts: &[(String, String)], before: Option<&str>) -> Result<Self, String> {
        let Some(before) = before else {
            return Ok(Self {
                parts: parts.len(),
                chars: None,
            });
        };
        let at = |sought: &str| parts.iter().rposition(|(id, _)| id == sought);
        if let Some(at) = at(before) {
            return Ok(Self {
                parts: at,
                chars: None,
            });
        }
        before
            .rsplit_once('@')
            .and_then(|(id, chars)| Some((at(id)?, chars.parse().ok()?)))
            .map(|(at, chars)| Self {
                parts: at + 1,
                chars: Some(chars),
            })
            .ok_or_else(|| {
                format!("The conversation has no place \"{before}\". Leave before out to read it from its end.")
            })
    }

    /// Cuts `last`, the text of the last part, where the read ends in it.
    fn cut(self, last: Option<&mut String>) {
        if let Some((chars, last)) = self.chars.zip(last)
            && let Some((end, _)) = last.char_indices().nth(chars)
        {
            last.truncate(end);
        }
    }
}

/// The last of some parts: what one answer holds.
#[derive(Debug, PartialEq, Eq)]
struct Page {
    texts: Vec<String>,
    /// How many parts come before the first of them.
    first: usize,
    /// The place to read on from towards the beginning.
    before: Option<String>,
}

impl Page {
    fn ending(mut parts: Vec<(String, String)>) -> Self {
        let mut texts = Vec::new();
        // The first part shown, and the place in it where the rest of it is.
        let (mut shown, mut cut) = (None, None);
        let mut left = ANSWER_CHARS;
        while let Some((id, text)) = parts.pop() {
            let chars = text.chars().count();
            if chars > left {
                if texts.is_empty() {
                    let skipped = chars - left;
                    texts.push(text.chars().skip(skipped).collect());
                    cut = Some(format!("{id}@{skipped}"));
                } else {
                    parts.push((id, text));
                }
                break;
            }
            left -= chars;
            texts.push(text);
            shown = Some(id);
        }
        texts.reverse();
        Self {
            first: parts.len(),
            before: cut.or(shown.filter(|_| !parts.is_empty())),
            texts,
        }
    }
}

/// A text looked for: as it is written, or where no part has that, by its
/// words, all of them in one part, as a search of History finds it.
struct Sought(Vec<String>);

impl Sought {
    fn new(parts: &[(String, String)], search: &str) -> Self {
        let whole = Self(vec![search.to_lowercase()]);
        if parts.iter().any(|(_, text)| whole.is_in(text)) {
            return whole;
        }
        let lowered = search.to_lowercase();
        let words: Vec<String> = lowered
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        if words.is_empty() { whole } else { Self(words) }
    }

    fn is_in(&self, text: &str) -> bool {
        let lowered = text.to_lowercase();
        self.0.iter().all(|word| lowered.contains(word.as_str()))
    }

    /// The lines of `text` round each place it is found, under its first;
    /// `None` where it is not.
    fn round(&self, text: &str) -> Option<String> {
        if !self.is_in(text) {
            return None;
        }
        let lowered = text.to_lowercase();
        let lines: Vec<&str> = text.split('\n').collect();
        // The first line says who spoke. By line, the column found first.
        let mut shown: Vec<Range<usize>> = Vec::from([Range { start: 0, end: 1 }]);
        let mut columns: Vec<Option<usize>> = vec![None; lines.len()];
        for word in &self.0 {
            let (mut line, mut start, mut read) = (0, 0, 0);
            for (at, _) in lowered.match_indices(word.as_str()) {
                for (newline, _) in lowered[read..at].match_indices('\n') {
                    line += 1;
                    start = read + newline + 1;
                }
                read = at;
                let column = lowered[start..at].chars().count();
                let known = &mut columns[line];
                *known = Some(known.map_or(column, |known| known.min(column)));
                let last = line + word.matches('\n').count();
                shown.push(
                    line.saturating_sub(LINES_ROUND)..(last + LINES_ROUND + 1).min(lines.len()),
                );
            }
        }
        shown.sort_unstable_by_key(|range| range.start);
        let mut written = Vec::new();
        let mut next = 0;
        for range in shown {
            if range.start > next {
                written.push("…".to_owned());
            }
            for line in range.start.max(next)..range.end {
                written.push(clipped(lines[line], columns[line].unwrap_or(0)));
            }
            next = next.max(range.end);
        }
        Some(written.join("\n"))
    }
}

/// The part of `line` round `column`, at most [`LINE_CHARS`] of it.
fn clipped(line: &str, column: usize) -> String {
    let total = line.chars().count();
    if total <= LINE_CHARS {
        return line.to_owned();
    }
    let start = column
        .saturating_sub(LINE_LEAD)
        .min(total.saturating_sub(LINE_CHARS));
    let part: String = line.chars().skip(start).take(LINE_CHARS).collect();
    format!(
        "{}{part}{}",
        if start > 0 { "…" } else { "" },
        if start + LINE_CHARS < total {
            "…"
        } else {
            ""
        }
    )
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::sessions::BlockPicture;
    use serde_json::json;

    use super::*;
    use crate::agent::live::{message_from, tool_call, tool_result};

    fn recorded(parts: &[(&str, &str)]) -> Recorded {
        Recorded {
            name: "alpha".to_owned(),
            backend: "claude-code".to_owned(),
            kept: Kept::File(PathBuf::from("a.jsonl")),
            parts: parts
                .iter()
                .map(|(id, text)| ((*id).to_owned(), (*text).to_owned()))
                .collect(),
        }
    }

    /// What follows `before "` in `said`, up to the next quote.
    fn place(said: &str) -> Option<String> {
        let (_, after) = said.split_once("pass before \"")?;
        Some(after.split('"').next()?.to_owned())
    }

    /// The text under an answer's head.
    fn body(said: &str) -> &str {
        said.split_once("\n\n").expect("a head and a text").1
    }

    #[test]
    fn a_block_says_who_spoke_and_when_and_a_call_is_one_line_until_its_output_is_asked_for() {
        let at = 1_760_000_000_000;
        let user = block(
            "u".into(),
            at,
            BlockBody::User {
                text: "one\ntwo".into(),
            },
        );
        assert_eq!(
            markdown(&user, false),
            "**User** 2025-10-09T08:53:20Z\none\ntwo"
        );
        let mut call = tool_result(tool_call("t".into(), at, "Bash", "ls"), true, "a\n```\nb");
        assert_eq!(markdown(&call, false), "- Bash: ls (failed)");
        assert_eq!(
            markdown(&call, true),
            "- Bash: ls (failed)\n````\na\n```\nb\n````"
        );
        call.pictures = vec![BlockPicture {
            media_type: "image/png".into(),
            bytes: None,
            width: Some(8),
            height: Some(6),
        }];
        assert_eq!(
            markdown(&call, false),
            "- Bash: ls (failed)\n[picture: image/png, 8x6]"
        );
        // What another session wrote is said in full, though it is recorded
        // as a call.
        let long = format!("{} end", "word ".repeat(100));
        let sent = message_from("m".into(), at, "beta (session 4)", &long);
        let read = markdown(&sent, false);
        assert!(
            read.starts_with("**Message from beta (session 4)** 2025-"),
            "{read}"
        );
        assert!(read.ends_with(&long), "{read}");
    }

    #[test]
    fn a_conversation_is_read_from_its_end_to_its_beginning_in_whole_blocks() {
        let texts: Vec<(String, String)> = (0..7)
            .map(|n| (format!("b{n}"), format!("{n}{}", "x".repeat(6_000))))
            .collect();
        let parts: Vec<(&str, &str)> = texts
            .iter()
            .map(|(id, text)| (id.as_str(), text.as_str()))
            .collect();
        let mut before: Option<String> = None;
        let mut pages = Vec::new();
        loop {
            let said = newest(recorded(&parts), before.as_deref()).expect("read");
            assert!(
                said.starts_with("\"alpha\" on claude-code.\nFile: a.jsonl\n"),
                "{said}"
            );
            pages.push(body(&said).to_owned());
            before = place(&said);
            if before.is_none() {
                assert!(
                    said.contains("Part 1 of 7.\nThis is its beginning."),
                    "{said}"
                );
                break;
            }
        }
        assert_eq!(pages.len(), 3);
        pages.reverse();
        let whole: Vec<&str> = parts.iter().map(|(_, text)| *text).collect();
        assert_eq!(pages.join("\n\n"), whole.join("\n\n"));
    }

    #[test]
    fn a_block_longer_than_an_answer_is_given_in_parts_and_nothing_of_it_is_lost() {
        let long: String = (0..9_000).map(|n| format!("é{n} ")).collect();
        let parts = [
            ("first@2", "start"),
            ("long", long.as_str()),
            ("last", "end"),
        ];
        let mut before: Option<String> = None;
        let mut read = Vec::new();
        loop {
            let said = newest(recorded(&parts), before.as_deref()).expect("read");
            assert!(body(&said).chars().count() <= ANSWER_CHARS + 2);
            read.push(body(&said).to_owned());
            before = place(&said);
            if before.is_none() {
                break;
            }
        }
        read.reverse();
        assert_eq!(read.last().map(String::as_str), Some("end"));
        let joined = read[..read.len() - 1].concat().replace("\n\n", "");
        assert_eq!(joined, format!("start{long}"));

        // Alone, its beginning is still told of.
        let said = newest(recorded(&[("long", long.as_str())]), None).expect("read");
        assert!(said.contains("beginning of this part"), "{said}");
        // An id may look like a place within a block.
        assert_eq!(
            Place::of(&recorded(&parts).parts, Some("first@2")),
            Ok(Place {
                parts: 0,
                chars: None
            })
        );
        let gone = newest(recorded(&parts), Some("other@5")).expect_err("no such place");
        assert!(gone.contains("Leave before out"), "{gone}");
    }

    #[test]
    fn a_search_gives_each_place_with_the_lines_round_it_and_where_to_read_it() {
        let parts = [
            (
                "a",
                "**User** t\n1\n2\n3\nthe Billing export\n5\n6\n7\n8\n9\nbilling EXPORT again",
            ),
            ("b", "**Agent** t\nnothing"),
            ("c", "**Agent** t\nbilling export"),
        ];
        let said = places(recorded(&parts), "billing export", None).expect("found");
        assert!(said.contains("is in 2 of its 3 parts; 2 here"), "{said}");
        assert_eq!(
            body(&said),
            "**User** t\n…\n2\n3\nthe Billing export\n5\n6\n…\n8\n9\nbilling EXPORT again\n(read it with before \"b\")\n\n**Agent** t\nbilling export\n(in the newest part)"
        );
        let earlier = places(recorded(&parts), "billing export", Some("c")).expect("found");
        assert!(earlier.contains("2 of its 3 parts; 1 here"), "{earlier}");
        let none = places(recorded(&parts), "refund", None).expect("an answer");
        assert!(none.ends_with("\"refund\" is not in it."), "{none}");
        let none = places(recorded(&parts), "billing", Some("a")).expect("an answer");
        assert!(none.ends_with("is nowhere before that."), "{none}");
        // As History finds it: every word, in any order.
        let words = places(recorded(&parts), "again, billing", None).expect("found");
        assert!(words.contains("is in 1 of its 3 parts"), "{words}");
        // Two lines, and a line too long to show whole.
        let long = format!("{}needle{}", "é".repeat(5_000), "x".repeat(5_000));
        let two = [("a", "h\none\ntwo\nthree"), ("b", long.as_str())];
        let said = places(recorded(&two), "one\nTWO", None).expect("found");
        assert!(body(&said).starts_with("h\none\ntwo\nthree\n"), "{said}");
        let said = places(recorded(&two), "NEEDLE", None).expect("found");
        assert!(
            said.contains("éneedlex") && body(&said).chars().count() < 500,
            "{said}"
        );
    }

    #[test]
    fn more_places_than_an_answer_holds_are_read_on_from() {
        let texts: Vec<(String, String)> = (0..120)
            .map(|n| (format!("b{n}"), format!("{n} needle {}", "x".repeat(300))))
            .collect();
        let parts: Vec<(&str, &str)> = texts
            .iter()
            .map(|(id, text)| (id.as_str(), text.as_str()))
            .collect();
        let mut before: Option<String> = None;
        let mut found = 0;
        loop {
            let said = places(recorded(&parts), "needle", before.as_deref()).expect("found");
            found += body(&said).matches(" needle ").count();
            before = place(&said);
            if before.is_none() {
                break;
            }
        }
        assert_eq!(found, 120);
    }

    #[test]
    fn a_session_is_named_by_its_number_its_handle_or_a_past_ones() {
        let asked = |arguments: Value| {
            Asked::of(arguments.as_object().expect("an object")).map(|asked| asked.which)
        };
        for (given, which) in [
            (json!({ "session": 12 }), Which::Number(12)),
            (json!({ "session": "session number 12" }), Which::Number(12)),
            (
                json!({ "session": "session 01A2b3c4d5" }),
                Which::Listed("01a2b3c4d5".to_owned()),
            ),
            (
                json!({ "past": "past 01a2b3c4d5" }),
                Which::Past("01a2b3c4d5".to_owned()),
            ),
        ] {
            assert_eq!(asked(given), Ok(which));
        }
        for (given, says) in [
            (json!({}), "Give session"),
            (json!({ "session": "alpha" }), "Give session"),
            (json!({ "session": 1, "past": "x" }), "not both"),
            (json!({ "session": 1, "output": "yes" }), "true or false"),
            (json!({ "session": 1, "before": 5 }), "before is text"),
        ] {
            let why = asked(given).expect_err("refused");
            assert!(why.contains(says), "{why}");
        }
    }
}
