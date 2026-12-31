//! The permission requests `floti hook` leaves to an agent's own prompt, kept
//! in the launch folder so that a client can be shown what the session asks.
//!
//! Each is a file of its own, `prompt-<time>-<call>-<random>.json`, written
//! whole or not at all. The hook writes one as the agent is about to ask and
//! takes one away when the tool it asked for has finished; the host takes the
//! rest away as they end. The name alone says when it came and for which call
//! (a digest of the tool, its input and the subagent), so a request is
//! counted even where its file cannot be read.
//!
//! What a request says is somebody's conversation: it is never logged.

use std::fmt::Write as _;
use std::io::ErrorKind;
use std::path::Path;

use floti_protocol::channels::sessions::{
    EditChange, FileEdit, PROMPT_EDIT_LINES_BYTES, PROMPT_TEXT_BYTES, PromptAction,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::edits;
use crate::agent::launch_folder::write_whole;
use crate::sha256::hex_digest;

const PREFIX: &str = "prompt-";
const SUFFIX: &str = ".json";

/// The file's version. A file of another version is counted and not read.
const VERSION: u32 = 1;

/// How much of a call's digest its file's name holds, in hex digits.
const CALL_DIGITS: usize = 16;

/// What an event says about the agent's prompts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptPoint {
    /// The agent is about to ask a person for `call`.
    Asked {
        call: String,
        request: PromptRequest,
    },
    /// The tool of `call` finished or failed, so it is asked about no more.
    Finished { call: String },
}

/// What an agent asks a person for, cut to what a client is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptRequest {
    pub action: PromptAction,
    /// The tool, by the agent's name for it.
    pub tool: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edits: Option<Vec<FileEdit>>,
    /// Whether it is answered in the terminal only, whatever its tool: a
    /// subagent asks, or a client is not shown all that a yes would allow.
    pub terminal_only: bool,
    /// Where the answer is given by an order to Floti's plugin
    /// ([`crate::agent::orders`]) and not by a key: the request it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<ReplyTo>,
}

/// A request by the agent's own ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyTo {
    pub session: String,
    pub request: String,
}

impl PromptRequest {
    /// A request of `tool` to do `action` on `text`. One with no text, or
    /// one a client is not shown as it is, is answered in the terminal only.
    pub fn new(action: PromptAction, tool: &str, text: Option<&str>) -> Self {
        let text = text.unwrap_or_default();
        let mut request = Self {
            action,
            tool: String::new(),
            text: String::new(),
            description: None,
            edits: None,
            terminal_only: text.trim().is_empty(),
            reply_to: None,
        };
        request.tool = request.shown(tool);
        request.text = request.shown(text);
        request
    }

    /// With what the agent says the call is for.
    pub fn described(mut self, description: Option<&str>) -> Self {
        self.description = description
            .filter(|text| !text.trim().is_empty())
            .map(|text| self.shown(text));
        self
    }

    /// With the change it would make. One whose change cannot be told, or is
    /// not shown whole and as it is, is answered in the terminal only.
    pub fn editing(mut self, edits: Option<Vec<FileEdit>>) -> Self {
        self.terminal_only |= edits.is_none();
        self.edits = edits.map(|mut edits| {
            for edit in &mut edits {
                // It changes something, and there is no line to show for it:
                // a file emptied, or one whose line ends change.
                self.terminal_only |= edit.change == EditChange::Changed && edit.hunks.is_empty();
                let lines = edit.hunks.iter_mut().flat_map(|hunk| &mut hunk.lines);
                for text in lines.chain([&mut edit.path]).chain(&mut edit.moved_to) {
                    if let Some(revealed) = revealed(text) {
                        *text = revealed;
                        self.terminal_only = true;
                    }
                }
            }
            let edits = edits::cut(edits, PROMPT_EDIT_LINES_BYTES);
            self.terminal_only |= edits.iter().any(|edit| edit.truncated);
            edits
        });
        self
    }

    /// `text` as a client is shown it, in at most [`PROMPT_TEXT_BYTES`]. What
    /// is not shown as it is, is answered in the terminal only.
    fn shown(&mut self, text: &str) -> String {
        let revealed = revealed(text);
        self.terminal_only |= revealed.is_some();
        let (shown, whole) = cut(revealed.as_deref().unwrap_or(text));
        self.terminal_only |= !whole;
        shown
    }

    /// Answered by an order, for the request `to`, where there is one.
    pub fn replied_to(mut self, to: Option<ReplyTo>) -> Self {
        self.reply_to = to;
        self
    }

    /// Answered in the terminal only where `so`.
    pub fn in_terminal_if(mut self, so: bool) -> Self {
        self.terminal_only |= so;
        self
    }
}

/// `text` with each character that is not seen, or that changes how the rest
/// is seen, as its code, such as `<U+202E>`; `None` where it has none. A
/// command that holds one can look like another.
fn revealed(text: &str) -> Option<String> {
    if !text.contains(is_unseen) {
        return None;
    }
    let mut shown = String::with_capacity(text.len());
    for c in text.chars() {
        if is_unseen(c) {
            let _ = write!(shown, "<U+{:04X}>", u32::from(c));
        } else {
            shown.push(c);
        }
    }
    Some(shown)
}

/// Whether `c` is a control character other than a newline or a tab, or one
/// that is invisible, breaks a line or turns the direction of the text.
fn is_unseen(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\t'))
        || matches!(c,
            '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}')
}

/// `text` in at most [`PROMPT_TEXT_BYTES`], ending in an ellipsis where it
/// was cut, and whether it is whole.
fn cut(text: &str) -> (String, bool) {
    if text.len() <= PROMPT_TEXT_BYTES {
        return (text.to_owned(), true);
    }
    let most = text.floor_char_boundary(PROMPT_TEXT_BYTES - '…'.len_utf8());
    (format!("{}…", &text[..most]), false)
}

/// The digest that tells a call of `tool` with `input`, asked by the subagent
/// `subagent` or by none, from any other.
pub fn call_of(tool: &str, input: &Value, subagent: Option<&str>) -> String {
    let call = serde_json::json!([tool, input, subagent]).to_string();
    let mut digest = hex_digest(call.as_bytes());
    digest.truncate(CALL_DIGITS);
    digest
}

#[derive(Serialize, Deserialize)]
struct Form {
    version: u32,
    request: PromptRequest,
}

/// A request in a launch folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptRequest {
    /// Its file's name, which no other request in the folder has.
    pub name: String,
    /// When the agent asked, in milliseconds since the epoch.
    pub at_ms: u64,
    /// What it asks, or `None` where its file cannot be read.
    pub request: Option<PromptRequest>,
}

/// Keeps `request`, for `call`, asked at `at_ms`, in the launch folder
/// `folder`.
pub fn keep_request(
    folder: &Path,
    call: &str,
    at_ms: u64,
    request: PromptRequest,
) -> std::io::Result<()> {
    let mut random = [0u8; 6];
    crate::agent::fill_random(&mut random);
    let name = format!(
        "{PREFIX}{at_ms}-{call}-{}{SUFFIX}",
        crate::agent::hex(&random)
    );
    let form = Form {
        version: VERSION,
        request,
    };
    write_whole(&folder.join(name), &serde_json::to_vec(&form)?)
}

/// Takes away the oldest request kept for `call` in `folder`, if there is
/// one.
pub fn finish_request(folder: &Path, call: &str) -> std::io::Result<()> {
    let oldest = names(folder)?
        .into_iter()
        .filter_map(|name| {
            let (at_ms, of) = parts(&name)?;
            (of == call).then_some((at_ms, name))
        })
        .min();
    oldest.map_or(Ok(()), |(_, name)| remove_request(folder, &name))
}

/// Takes away the request in the file `name`, if it is still there.
pub fn remove_request(folder: &Path, name: &str) -> std::io::Result<()> {
    match std::fs::remove_file(folder.join(name)) {
        Err(err) if err.kind() != ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// Every request kept in `folder`.
///
/// # Errors
///
/// When the folder cannot be listed: how many there are is then not known.
pub fn kept_requests(folder: &Path) -> std::io::Result<Vec<KeptRequest>> {
    let mut kept = Vec::new();
    for name in names(folder)? {
        let request = match std::fs::read(folder.join(&name)) {
            Ok(bytes) => serde_json::from_slice::<Form>(&bytes)
                .ok()
                .filter(|form| form.version == VERSION)
                .map(|form| form.request),
            // Finished since the folder was listed.
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(_) => None,
        };
        let at_ms = parts(&name).map_or(0, |(at_ms, _)| at_ms);
        kept.push(KeptRequest {
            name,
            at_ms,
            request,
        });
    }
    Ok(kept)
}

/// The names of the requests in `folder`.
fn names(folder: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.starts_with(PREFIX) && name.ends_with(SUFFIX) {
            names.push(name);
        }
    }
    Ok(names)
}

/// When the request named `name` came and for which call.
fn parts(name: &str) -> Option<(u64, &str)> {
    let mut parts = name
        .strip_prefix(PREFIX)?
        .strip_suffix(SUFFIX)?
        .splitn(3, '-');
    let at_ms = parts.next()?.parse().ok()?;
    let call = parts.next()?;
    parts.next()?;
    Some((at_ms, call))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testkit::TestDirs;

    fn run(line: &str) -> PromptRequest {
        PromptRequest::new(PromptAction::Run, "Bash", Some(line))
    }

    #[test]
    fn a_request_is_kept_whole_and_goes_when_its_own_call_finishes() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a launch");
        let call = |line: &str, agent| call_of("Bash", &json!({ "command": line }), agent);
        let one = call("make", None);
        assert_ne!(one, call("make", Some("a1")), "a subagent's is another");
        keep_request(&folder, &one, 20, run("make")).unwrap();
        keep_request(&folder, &one, 10, run("make")).unwrap();
        keep_request(&folder, &call("ls", None), 30, run("ls")).unwrap();
        std::fs::write(folder.join("status.json"), "{}").unwrap();

        finish_request(&folder, &call("other", None)).unwrap();
        assert_eq!(kept_requests(&folder).unwrap().len(), 3);
        finish_request(&folder, &one).unwrap();
        let mut left = kept_requests(&folder).unwrap();
        left.sort_by_key(|kept| kept.at_ms);
        let asked: Vec<_> = left
            .iter()
            .map(|kept| (kept.at_ms, kept.request.clone()))
            .collect();
        assert_eq!(asked, [(20, Some(run("make"))), (30, Some(run("ls")))]);
        remove_request(&folder, &left[0].name).unwrap();
        remove_request(&folder, &left[0].name).expect("gone already");
        assert_eq!(kept_requests(&folder).unwrap().len(), 1);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_counted_and_a_folder_that_cannot_is_an_error() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("a launch");
        std::fs::write(folder.join("prompt-7-abc-def.json"), "{").unwrap();
        let other = json!({ "version": 2, "request": run("ls") });
        std::fs::write(folder.join("prompt-odd.json"), other.to_string()).unwrap();
        let mut kept = kept_requests(&folder).unwrap();
        kept.sort_by_key(|kept| kept.at_ms);
        let read: Vec<_> = kept
            .iter()
            .map(|kept| (kept.at_ms, kept.request.is_some()))
            .collect();
        assert_eq!(read, [(0, false), (7, false)]);
        assert!(kept_requests(&folder.join("missing")).is_err());
    }

    #[test]
    fn a_diff_is_answered_by_a_client_only_where_it_is_shown_whole() {
        let writes = |content: &str| {
            let edit = edits::of_content("a", EditChange::Changed, content);
            PromptRequest::new(PromptAction::Edit, "Write", Some("a")).editing(Some(vec![edit]))
        };
        // Each line with its sign and its end.
        let line = "seven b\n";
        let fits = PROMPT_EDIT_LINES_BYTES / (line.len() + 1);
        assert!(!writes(&line.repeat(fits)).terminal_only);
        let cut = writes(&line.repeat(fits + 1));
        assert!(cut.terminal_only);
        let shown = &cut.edits.expect("its edits")[0];
        assert!(shown.truncated);
        assert_eq!(shown.added as usize, fits + 1, "its true count");
        assert!(writes("").terminal_only, "it empties the file");
    }

    #[test]
    fn a_character_that_is_not_seen_is_shown_as_its_code_and_leaves_no_answers() {
        assert!(!run("a\n\tb é 日本 🙂").terminal_only);
        for hidden in [
            '\u{202A}', '\u{202E}', '\u{2066}', '\u{2069}', '\u{200B}', '\u{200F}', '\u{FEFF}',
            '\u{2028}', '\u{2029}', '\u{061C}', '\r', '\0', '\x1b', '\x7f', '\u{85}',
        ] {
            let code = format!("<U+{:04X}>", u32::from(hidden));
            let with = format!("rm {hidden}x");
            let shown = format!("rm {code}x");
            let asks = run(&with);
            assert_eq!((asks.text.as_str(), asks.terminal_only), (&*shown, true));
            let described = run("make").described(Some(&with));
            assert_eq!(described.description.as_deref(), Some(&*shown));
            assert!(described.terminal_only, "{code}");
        }

        let mut edit = edits::of_texts("a", &[("x", "y\u{202E}z")]);
        let edits_of = |edit: &FileEdit| run("make").editing(Some(vec![edit.clone()]));
        let asks = edits_of(&edit);
        assert!(asks.terminal_only);
        assert_eq!(asks.edits.unwrap()[0].hunks[0].lines, ["-x", "+y<U+202E>z"]);
        edit = edits::of_texts("a", &[("x", "y")]);
        assert!(!edits_of(&edit).terminal_only);
        edit.path = "a\u{200B}".to_owned();
        assert!(edits_of(&edit).terminal_only);
        edit.path = "a".to_owned();
        edit.moved_to = Some("b\u{2069}".to_owned());
        let asks = edits_of(&edit);
        assert!(asks.terminal_only);
        assert_eq!(
            asks.edits.unwrap()[0].moved_to.as_deref(),
            Some("b<U+2069>")
        );
    }

    #[test]
    fn what_a_client_is_not_shown_whole_is_answered_in_the_terminal_only() {
        assert!(!run("make").terminal_only);
        assert!(run(" ").terminal_only);
        assert!(PromptRequest::new(PromptAction::Run, "Bash", None).terminal_only);
        assert!(run("make").editing(None).terminal_only);
        assert!(run("make").in_terminal_if(true).terminal_only);
        assert!(!run(&"x".repeat(PROMPT_TEXT_BYTES)).terminal_only);
        let long = run(&"é".repeat(PROMPT_TEXT_BYTES));
        assert!(long.terminal_only);
        assert!(long.text.len() <= PROMPT_TEXT_BYTES);
        assert!(long.text.ends_with('…'));
    }
}
