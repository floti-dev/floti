//! What a message says of a session that needs a person, in the words Floti's
//! pages have for the same.

use floti_protocol::channels::sessions::{EditChange, FileEdit, PromptAction, SessionPrompt};

/// All that `prompt` asks: the whole command, or every line it changes. A
/// phone may allow it from the message, so nothing it would do is left out;
/// what does not fit is cut as the message is sealed, and is then not to be
/// allowed there.
pub fn asks(prompt: &SessionPrompt) -> String {
    let text = prompt.text.trim();
    match prompt.action {
        PromptAction::Run => format!("Wants to run {text}"),
        PromptAction::Edit => {
            let edits = prompt.edits.as_deref().unwrap_or_default();
            let mut said = match edits {
                [_, _, ..] => format!("Wants to edit {} files", edits.len()),
                _ => format!("Wants to edit {}\n{text}", last_name(text)),
            };
            for edit in edits {
                add_edit(&mut said, edit, edits.len() > 1 || edit.path != text);
            }
            said
        }
        PromptAction::Other => format!("Wants to use {}\n{text}", prompt.tool),
    }
}

/// Adds what `edit` does to its file, under the file's path where `named`.
fn add_edit(said: &mut String, edit: &FileEdit, named: bool) {
    let mut line = |line: &str| {
        said.push('\n');
        said.push_str(line);
    };
    if named {
        line(&edit.path);
    }
    match (edit.change, &edit.moved_to) {
        (EditChange::Deleted, _) => line("Deleted"),
        (_, Some(to)) => line(&format!("Moved to {to}")),
        _ => {}
    }
    for hunk in &edit.hunks {
        hunk.lines.iter().for_each(|changed| line(changed));
    }
}

/// What a session waits on when it is not known to be a prompt, from its
/// agent's words for it.
pub fn waits_on(waiting_for: Option<&str>) -> String {
    match waiting_for.map(str::trim).unwrap_or_default() {
        "" => "Waiting for you".to_owned(),
        "permission prompt" => "Waiting on a permission prompt".to_owned(),
        "question" => "Waiting on a question".to_owned(),
        "sign-in" => "Waiting on a sign-in".to_owned(),
        words => {
            let words = words.strip_suffix('.').unwrap_or(words);
            let mut letters = words.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect()
        }
    }
}

/// What a session says whose turn ended with `text` while something it started
/// runs on.
pub fn behind(text: Option<&str>) -> String {
    let waits = "Waiting on background work";
    text.map_or_else(|| waits.to_owned(), |text| format!("{waits}\n{text}"))
}

/// What a session whose program exited with `code` has done.
pub fn crashed(code: i32) -> String {
    format!("Crashed with exit code {code}")
}

/// `/home/me/storefront` as `storefront`.
pub fn last_name(path: &str) -> &str {
    let mut names = path.split(['/', '\\']).filter(|name| !name.is_empty());
    names.next_back().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::sessions::DiffHunk;

    use super::*;

    fn prompt(action: PromptAction, text: &str, edits: Option<Vec<FileEdit>>) -> SessionPrompt {
        SessionPrompt {
            id: "1".to_owned(),
            action,
            tool: "WebFetch".to_owned(),
            text: text.to_owned(),
            description: None,
            edits,
            answers: Vec::new(),
        }
    }

    fn edit(path: &str, change: EditChange, moved_to: Option<&str>, lines: &[&str]) -> FileEdit {
        FileEdit {
            path: path.to_owned(),
            change,
            moved_to: moved_to.map(str::to_owned),
            added: 0,
            removed: 0,
            hunks: vec![DiffHunk {
                old_start: None,
                new_start: None,
                lines: lines.iter().map(|&line| line.to_owned()).collect(),
            }],
            truncated: false,
        }
    }

    #[test]
    fn a_prompt_is_said_with_everything_it_would_do() {
        let run = prompt(PromptAction::Run, " pnpm test\nrm -r out ", None);
        assert_eq!(asks(&run), "Wants to run pnpm test\nrm -r out");

        let fetch = prompt(PromptAction::Other, "https://example.com", None);
        assert_eq!(asks(&fetch), "Wants to use WebFetch\nhttps://example.com");

        let main = r"C:\work\app\main.ts";
        let one = edit(main, EditChange::Changed, None, &["-old", "+new"]);
        let edits = prompt(PromptAction::Edit, main, Some(vec![one]));
        let says = "Wants to edit main.ts\nC:\\work\\app\\main.ts\n-old\n+new";
        assert_eq!(asks(&edits), says);
        let unsaid = prompt(PromptAction::Edit, "/work/a.ts", None);
        assert_eq!(asks(&unsaid), "Wants to edit a.ts\n/work/a.ts");

        let several = vec![
            edit("/work/a.ts", EditChange::Moved, Some("/work/b.ts"), &["+b"]),
            edit("/work/c.ts", EditChange::Deleted, None, &[]),
        ];
        let several = prompt(PromptAction::Edit, "/work/a.ts", Some(several));
        assert_eq!(
            asks(&several),
            "Wants to edit 2 files\n/work/a.ts\nMoved to /work/b.ts\n+b\n/work/c.ts\nDeleted"
        );
    }

    #[test]
    fn what_is_no_prompt_is_said_in_the_agents_words() {
        for (words, says) in [
            (None, "Waiting for you"),
            (Some(" "), "Waiting for you"),
            (Some("permission prompt"), "Waiting on a permission prompt"),
            (Some("question"), "Waiting on a question"),
            (Some("sign-in"), "Waiting on a sign-in"),
            (Some("pick a branch."), "Pick a branch"),
        ] {
            assert_eq!(waits_on(words), says);
        }
        assert_eq!(last_name("/home/me/shop/"), "shop");
    }
}
