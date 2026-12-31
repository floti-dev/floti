//! What an agent's terminal input is made of: the keys a parent presses to
//! give a child a turn.
//!
//! Each backend declares them ([`AgentBackend::input`]) and nothing outside
//! its adapter names an agent's keys: the bytes that open and close a
//! bracketed paste, the key that submits it, the key that stops a turn in
//! progress, the pause between the end of a paste and the submit, and how long
//! a turn may take to show. An agent that reads a paste and the key right after
//! it as one input does not submit on that key, so the host waits
//! [`AgentInput::pause`] between them; an agent a loaded machine does not
//! schedule in that pause still reads them together, so the host presses the
//! key once more when no turn shows within [`AgentInput::turn_shows_within`]
//! (for a command of the agent's own, only where it drew nothing between the
//! two: [`AgentInput::names_a_command`]).
//!
//! A backend whose agent takes a message during a turn says with which keys
//! ([`DuringTurn`]). None of them is pressed a second time: the agent is at
//! work already, so no sign tells a key it read from one it did not.
//!
//! A backend also says how its agent is given a picture ([`PictureInput`]), and
//! [`AgentInput::pastes`] is what a message with pictures is typed as.
//!
//! A backend also says which keys answer its permission prompt for a client,
//! and for which tools ([`PromptKeys`]).
//!
//! A plain command line has no turns, so it declares none of this unless its
//! agent names a submit word and a stop word ([`AgentInput::from_words`]). Even
//! then it declares no bound: whatever its program reports, nothing says it
//! reports each turn, so its submit word is never pressed a second time.
//!
//! [`AgentBackend::input`]: super::AgentBackend::input

use std::path::PathBuf;
use std::time::Duration;

use floti_protocol::channels::sessions::PromptAnswer;

use super::rules::PathStyle;

/// What a terminal sends before pasted text.
pub const PASTE_OPEN: &[u8] = b"\x1b[200~";

/// What a terminal sends after pasted text.
pub const PASTE_CLOSE: &[u8] = b"\x1b[201~";

/// How an agent takes a turn typed into its terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInput {
    /// Sent before the text of a paste.
    pub paste_open: Vec<u8>,
    /// Sent after the text of a paste.
    pub paste_close: Vec<u8>,
    /// The key that submits what was pasted.
    pub submit: Vec<u8>,
    /// The key that stops a turn in progress, or none when the agent has no
    /// such key: a send that asks to interrupt is then refused, naming it.
    pub stop: Option<Vec<u8>>,
    /// How long to wait between the end of the paste and the submit key.
    pub pause: Duration,
    /// How long the agent's own signals may take to show the turn a submit
    /// key began, and the end of the turn a stop key stopped. With no turn
    /// shown in this long the host presses the submit key once more, unless the
    /// text is a command and the agent is known to have read the key apart from
    /// it; with the
    /// stopped turn's end not shown, it pastes anyway. `None` for an agent
    /// whose signals are not known to show each turn (a plain command line):
    /// it gets neither the second key nor the wait.
    pub turn_shows_within: Option<Duration>,
    /// The keys that give the agent what was pasted during its turn, or none
    /// for an agent that is not known to take a message then.
    pub during_turn: Option<DuringTurn>,
    /// What a message begins with that names a command of the agent's own,
    /// which it may answer without a turn or with a menu that the submit key
    /// would choose in ([`Self::names_a_command`]). None for an agent with no
    /// such commands.
    pub commands: Option<char>,
    /// How the agent is given a picture, or `None` for an agent that is not
    /// known to take one: it is sent none.
    pub pictures: Option<PictureInput>,
    /// The keys that answer the agent's own permission prompt for a client,
    /// or none for an agent whose prompts are answered in its terminal only.
    pub prompts: Option<&'static PromptKeys>,
    /// Whether Floti's plugin in the agent takes orders ([`super::orders`]).
    /// Its turns are then stopped by one, before its stop key and before it is
    /// ended.
    pub takes_orders: bool,
}

/// The keys that give an agent a pasted message while it is in a turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuringTurn {
    /// The key that enters it.
    pub enter: Vec<u8>,
    /// The keys pressed after it that have the agent read at once what was
    /// entered, for one that keeps it back by itself. The message is the
    /// agent's by then, and is read later where these do nothing.
    pub read_now: Option<Chord>,
}

/// Keys that mean something only one after the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    /// Each is written by itself, [`AgentInput::pause`] after what was before
    /// it: read together, they may be taken for one unknown key.
    pub keys: Vec<Vec<u8>>,
    /// How long after one of them the agent may still take what is typed for
    /// the next. Where they are not all pressed, nothing is typed until then.
    pub lapses_after: Duration,
}

/// How an agent is given a picture that is a file on its computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureInput {
    /// It attaches a picture when a paste holds nothing but its path, and is
    /// given `pause` to read it before what is typed next.
    Pasted { pause: Duration },
    /// It attaches none, and opens the file a prompt mentions as `@<path>`:
    /// each picture is a line of its own before the words, in their paste.
    /// The line break after a path also closes the agent's file completion
    /// menu, where the submit key would pick an entry and send nothing.
    Mentioned,
    /// It attaches none, and opens the file whose path a prompt gives as it
    /// is: each is a line of its own before the words, in their paste.
    Named,
}

/// The keys an agent's permission prompt takes, and the tools whose prompt
/// they are known to answer so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptKeys {
    /// Allows the one call asked about, and nothing after it.
    pub allow_once: &'static [u8],
    pub deny: &'static [u8],
    /// The tools by the agent's own names, one ending in `*` standing for
    /// every tool that begins so. A prompt for any other tool is another
    /// dialog, or not known to be the same, and takes no key.
    pub tools: &'static [&'static str],
    /// How long after the agent says that it waits its prompt may not be
    /// drawn yet, and a key would go to what is there before it.
    pub drawn_within: Duration,
    /// How long after the last input it was sent the agent may still hold its
    /// prompt back, so that somebody typing does not answer it unseen. A key
    /// would go into the message box.
    pub held_after_input: Duration,
}

impl PromptKeys {
    /// Whether the keys hold for a prompt about `tool`.
    pub fn hold_for(&self, tool: &str) -> bool {
        self.tools.iter().any(|known| {
            known
                .strip_suffix('*')
                .map_or(*known == tool, |begins| tool.starts_with(begins))
        })
    }

    pub fn key(&self, answer: PromptAnswer) -> &'static [u8] {
        match answer {
            PromptAnswer::AllowOnce => self.allow_once,
            PromptAnswer::Deny => self.deny,
        }
    }
}

impl AgentInput {
    /// An agent that takes the standard bracketed paste, submitted by `submit`
    /// after `pause`, and stopped by `stop`, whose turns show within
    /// `turn_shows_within`.
    pub fn bracketed(
        submit: &[u8],
        stop: Option<&[u8]>,
        pause: Duration,
        turn_shows_within: Duration,
    ) -> Self {
        Self {
            paste_open: PASTE_OPEN.to_vec(),
            paste_close: PASTE_CLOSE.to_vec(),
            submit: submit.to_vec(),
            stop: stop.map(<[u8]>::to_vec),
            pause,
            turn_shows_within: Some(turn_shows_within),
            during_turn: None,
            commands: None,
            pictures: None,
            prompts: None,
            takes_orders: false,
        }
    }

    /// Taking a message during a turn: `enter`, then `read_now` where the
    /// agent needs it.
    pub fn during_a_turn(self, enter: &[u8], read_now: Option<Chord>) -> Self {
        Self {
            during_turn: Some(DuringTurn {
                enter: enter.to_vec(),
                read_now,
            }),
            ..self
        }
    }

    /// With pictures given as `pictures` says.
    pub fn taking_pictures(self, pictures: PictureInput) -> Self {
        Self {
            pictures: Some(pictures),
            ..self
        }
    }

    /// With commands of the agent's own, which begin with `mark`.
    pub fn with_commands(self, mark: char) -> Self {
        Self {
            commands: Some(mark),
            ..self
        }
    }

    /// Whether `text` may give no turn: its first word is the name of a
    /// command, known or not. A path is none. Any other text gives a turn.
    pub fn names_a_command(&self, text: &str) -> bool {
        self.commands
            .and_then(|mark| text.trim_start().strip_prefix(mark))
            .and_then(|rest| {
                rest.split_whitespace()
                    .next()
                    .filter(|_| !rest.starts_with(char::is_whitespace))
            })
            .is_some_and(|name| {
                name.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
            })
    }

    /// With `prompts`, the keys that answer the agent's permission prompt.
    pub fn answering(self, prompts: Option<&'static PromptKeys>) -> Self {
        Self { prompts, ..self }
    }

    /// With Floti's plugin in the agent, which takes orders.
    pub fn taking_orders(self) -> Self {
        Self {
            takes_orders: true,
            ..self
        }
    }

    /// A plain command line's input from the words its agent gives for submit
    /// and stop, or `None` when the agent gives no submit word: a command line
    /// without one takes no turns. An agent with a submit word and no stop word
    /// has no stop key.
    ///
    /// # Errors
    ///
    /// The sentence naming a word that is not a key.
    pub fn from_words(submit: Option<&str>, stop: Option<&str>) -> Result<Option<Self>, String> {
        let Some(submit) = submit.map(str::trim).filter(|word| !word.is_empty()) else {
            return Ok(None);
        };
        let submit = key_bytes(submit).map_err(|problem| format!("submit: {problem}"))?;
        let stop = match stop.map(str::trim).filter(|word| !word.is_empty()) {
            Some(word) => Some(key_bytes(word).map_err(|problem| format!("stop: {problem}"))?),
            None => None,
        };
        Ok(Some(Self {
            paste_open: PASTE_OPEN.to_vec(),
            paste_close: PASTE_CLOSE.to_vec(),
            submit,
            stop,
            pause: PLAIN_PAUSE,
            turn_shows_within: None,
            during_turn: None,
            commands: None,
            pictures: None,
            prompts: None,
            takes_orders: false,
        }))
    }

    /// The texts a message of the files `pictures` and then `text` is pasted
    /// as, in order, each with the pause after it, or `None` for an agent that
    /// takes no pictures. A `text` of blanks alone is left out.
    pub fn pastes(
        &self,
        pictures: &[PathBuf],
        text: &str,
        style: PathStyle,
    ) -> Option<Vec<(String, Duration)>> {
        let paths = pictures.iter().map(|path| path.to_string_lossy());
        let text = if text.trim().is_empty() { "" } else { text };
        Some(match self.pictures? {
            PictureInput::Pasted { pause } => paths
                .map(|path| (dropped_path(&path, style), pause))
                .chain((!text.is_empty()).then(|| (text.to_owned(), self.pause)))
                .collect(),
            given @ (PictureInput::Mentioned | PictureInput::Named) => {
                let mark = if given == PictureInput::Mentioned {
                    "@"
                } else {
                    ""
                };
                let mut whole: String = paths.map(|path| format!("{mark}{path}\n")).collect();
                whole.push_str(text);
                vec![(whole, self.pause)]
            }
        })
    }

    /// `text` as one bracketed paste: the open marker, the text and the close
    /// marker. Newlines and tabs stay; a line ending is one `\n`; every other
    /// control character is dropped, because an escape in the text could end
    /// the paste early and make the rest of it keys.
    pub fn paste(&self, text: &str) -> Vec<u8> {
        let mut bytes =
            Vec::with_capacity(self.paste_open.len() + text.len() + self.paste_close.len());
        bytes.extend_from_slice(&self.paste_open);
        let mut chars = text.chars().peekable();
        let mut buffer = [0_u8; 4];
        while let Some(c) = chars.next() {
            let c = match c {
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        continue;
                    }
                    '\n'
                }
                '\n' | '\t' => c,
                other if other.is_control() => continue,
                other => other,
            };
            bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
        }
        bytes.extend_from_slice(&self.paste_close);
        bytes
    }
}

/// The file at `path` as this OS's terminals write one dropped on them, which
/// is how an agent knows a pasted path: in double quotes on Windows where it
/// has a space, and with a backslash before each character a shell would not
/// take as it is elsewhere.
fn dropped_path(path: &str, style: PathStyle) -> String {
    match style {
        PathStyle::Windows if path.contains(' ') => format!("\"{path}\""),
        PathStyle::Windows => path.to_owned(),
        PathStyle::Posix => path
            .chars()
            .flat_map(|c| {
                let plain = c.is_alphanumeric() || "/._-+,:@%".contains(c);
                (!plain).then_some('\\').into_iter().chain([c])
            })
            .collect(),
    }
}

/// The pause a plain command line waits between a paste and its submit key:
/// a chosen default, as an agent has no word for it.
pub const PLAIN_PAUSE: Duration = Duration::from_millis(100);

/// The bytes a key word names, in the one place words become bytes.
///
/// The words are `enter` (or `return`), `escape` (or `esc`), `tab`, `space`,
/// `backspace` and `ctrl-<letter>`, in any case.
///
/// # Errors
///
/// The sentence naming a word that is none of them.
pub fn key_bytes(word: &str) -> Result<Vec<u8>, String> {
    let lower = word.trim().to_ascii_lowercase();
    match lower.as_str() {
        "enter" | "return" => return Ok(b"\r".to_vec()),
        "escape" | "esc" => return Ok(b"\x1b".to_vec()),
        "tab" => return Ok(b"\t".to_vec()),
        "space" => return Ok(b" ".to_vec()),
        "backspace" => return Ok(b"\x7f".to_vec()),
        _ => {}
    }
    if let Some(letter) = lower.strip_prefix("ctrl-")
        && let [letter @ b'a'..=b'z'] = letter.as_bytes()
    {
        return Ok(vec![letter - b'a' + 1]);
    }
    Err(format!(
        "{word} is not a key (the keys are enter, escape, tab, space, backspace and ctrl-<letter>)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bracketed() -> AgentInput {
        AgentInput::bracketed(
            b"\r",
            Some(b"\x1b"),
            Duration::from_millis(250),
            Duration::from_secs(2),
        )
    }

    #[test]
    fn prompt_keys_hold_for_the_tools_named_and_a_star_for_what_begins_so() {
        const KEYS: &PromptKeys = &PromptKeys {
            allow_once: b"y",
            deny: b"\x1b",
            tools: &["Bash", "mcp__*"],
            drawn_within: Duration::ZERO,
            held_after_input: Duration::ZERO,
        };
        for (tool, held) in [
            ("Bash", true),
            ("mcp__files__read", true),
            ("BashOutput", false),
            ("bash", false),
            ("mcp", false),
            ("", false),
        ] {
            assert_eq!(KEYS.hold_for(tool), held, "{tool}");
        }
        assert_eq!(KEYS.key(PromptAnswer::AllowOnce), b"y");
        assert_eq!(KEYS.key(PromptAnswer::Deny), b"\x1b");
        let input = bracketed();
        assert_eq!(input.prompts, None);
        assert_eq!(input.answering(Some(KEYS)).prompts, Some(KEYS));
    }

    #[test]
    fn a_paste_is_the_open_marker_the_text_untouched_and_the_close_marker() {
        let input = bracketed();
        assert_eq!(
            input.paste("one\ntwo\n"),
            b"\x1b[200~one\ntwo\n\x1b[201~".to_vec()
        );
        assert_eq!(input.paste(""), b"\x1b[200~\x1b[201~".to_vec());
        assert_eq!(
            input.paste("tab\there é"),
            "\x1b[200~tab\there é\x1b[201~".as_bytes().to_vec()
        );
    }

    #[test]
    fn a_paste_cannot_end_itself_early_or_carry_a_key() {
        let input = bracketed();
        // Line endings become one newline each; an escape, a bell and a
        // delete are dropped, so the close marker in the text is not one.
        assert_eq!(
            input.paste("a\r\nb\rc\x1b[201~d\x07\x7fe"),
            b"\x1b[200~a\nb\nc[201~de\x1b[201~".to_vec()
        );
    }

    #[test]
    fn pictures_are_pastes_of_their_own_or_lines_before_the_words() {
        let pause = Duration::from_secs(1);
        let pictures = [PathBuf::from("/some one/a.png"), PathBuf::from("/b.png")];
        let pastes = |how, text| {
            let input = bracketed().taking_pictures(how);
            input.pastes(&pictures, text, PathStyle::Posix).unwrap()
        };
        let after = bracketed().pause;
        let pasted = [
            (r"/some\ one/a.png".to_owned(), pause),
            ("/b.png".to_owned(), pause),
            ("look\nhere".to_owned(), after),
        ];
        let how = PictureInput::Pasted { pause };
        assert_eq!(pastes(how, "look\nhere"), pasted);
        assert_eq!(pastes(how, " "), pasted[..2]);

        // Each path as it is, and a line break after the last one too.
        let how = PictureInput::Mentioned;
        let mentioned = "@/some one/a.png\n@/b.png\n";
        assert_eq!(
            pastes(how, "look\nhere"),
            [(format!("{mentioned}look\nhere"), after)]
        );
        assert_eq!(pastes(how, " "), [(mentioned.to_owned(), after)]);
        assert_eq!(
            pastes(PictureInput::Named, "look"),
            [("/some one/a.png\n/b.png\nlook".to_owned(), after)]
        );
    }

    #[test]
    fn a_path_is_written_as_a_terminal_writes_a_dropped_file() {
        for (style, path, written) in [
            (PathStyle::Windows, r"C:\one\a.png", r"C:\one\a.png"),
            (
                PathStyle::Windows,
                r"C:\some one\a.png",
                r#""C:\some one\a.png""#,
            ),
            (PathStyle::Posix, "/one/a-1.png", "/one/a-1.png"),
            (
                PathStyle::Posix,
                "/some one/é(1)'s.png",
                r"/some\ one/é\(1\)\'s.png",
            ),
        ] {
            assert_eq!(dropped_path(path, style), written);
        }
    }

    #[test]
    fn the_words_are_turned_into_bytes_in_any_case() {
        for (word, bytes) in [
            ("enter", &b"\r"[..]),
            ("Return", b"\r"),
            ("ESC", b"\x1b"),
            ("escape", b"\x1b"),
            ("tab", b"\t"),
            ("space", b" "),
            ("backspace", b"\x7f"),
            ("ctrl-c", b"\x03"),
            ("Ctrl-D", b"\x04"),
            ("ctrl-x", b"\x18"),
            ("ctrl-z", b"\x1a"),
            (" ctrl-a ", b"\x01"),
        ] {
            assert_eq!(key_bytes(word).unwrap(), bytes, "{word}");
        }
    }

    #[test]
    fn a_word_that_is_not_a_key_is_refused_naming_it() {
        for word in [
            "",
            "f5",
            "ctrl-",
            "ctrl-1",
            "ctrl-cc",
            "alt-x",
            "shift-enter",
        ] {
            let refused = key_bytes(word).expect_err(word);
            assert!(refused.contains("is not a key"), "{word}: {refused}");
            assert!(refused.contains(word.trim()), "{word}: {refused}");
        }
    }

    #[test]
    fn only_a_text_that_begins_with_a_commands_name_names_one() {
        let input = bracketed().with_commands('/');
        for command in ["/model", " /flood 400", "/plugin:do-it now", "/a\nmore"] {
            assert!(input.names_a_command(command), "{command:?}");
            assert!(!bracketed().names_a_command(command), "{command:?}");
        }
        for text in [
            "look at /model",
            "/home/me/a.txt is wrong",
            "/ alone",
            "/",
            "",
            "// a comment",
        ] {
            assert!(!input.names_a_command(text), "{text:?}");
        }
    }

    #[test]
    fn an_agent_with_a_submit_word_and_a_stop_word_declares_input() {
        let input = AgentInput::from_words(Some("enter"), Some("ctrl-c"))
            .unwrap()
            .expect("it takes turns");
        assert_eq!(input.submit, b"\r");
        assert_eq!(input.stop.as_deref(), Some(&b"\x03"[..]));
        assert_eq!(input.paste_open, PASTE_OPEN);
        assert_eq!(input.paste_close, PASTE_CLOSE);
        assert_eq!(input.pause, PLAIN_PAUSE);
        // No bound: its submit word is never pressed a second time, and an
        // interrupt does not wait for its signals.
        assert_eq!(input.turn_shows_within, None);
        // Nothing says that it takes a picture.
        assert_eq!(input.pictures, None);
        assert_eq!(input.pastes(&[], "look", PathStyle::Posix), None);
    }

    #[test]
    fn an_agent_without_a_submit_word_declares_no_input_and_one_without_a_stop_word_no_stop_key() {
        for (submit, stop) in [(None, None), (None, Some("ctrl-c")), (Some("  "), None)] {
            assert_eq!(AgentInput::from_words(submit, stop), Ok(None), "{submit:?}");
        }
        let input = AgentInput::from_words(Some("enter"), None)
            .unwrap()
            .expect("it takes turns");
        assert_eq!(input.stop, None);
    }

    #[test]
    fn an_agent_word_that_is_not_a_key_is_refused_naming_its_field() {
        assert!(
            AgentInput::from_words(Some("hit it"), None)
                .unwrap_err()
                .starts_with("submit: hit it is not a key")
        );
        assert!(
            AgentInput::from_words(Some("enter"), Some("kill"))
                .unwrap_err()
                .starts_with("stop: kill is not a key")
        );
    }
}
