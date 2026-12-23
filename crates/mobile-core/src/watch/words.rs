//! What a notification says, in the words the app's home has for the same
//! (`wantsLine` in the app's `session/prompt.ts`, `waitsOnLine` in the
//! desktop's `attention/waits.ts`).

use super::sessions::Prompt;

/// The most characters of a body. A command can be of many pages.
const LONGEST: usize = 200;

/// What a session waits on: what its prompt asks for, else its agent's words.
pub(super) fn waits_on(prompt: Option<&Prompt>, waiting_for: Option<&str>) -> String {
    let said = waiting_for.map(str::trim).filter(|said| !said.is_empty());
    let line = prompt.and_then(wants).or_else(|| said.map(waiting_on));
    clipped(line.unwrap_or_else(|| "Waiting for you".to_owned()))
}

fn wants(prompt: &Prompt) -> Option<String> {
    match prompt.action.as_str() {
        "run" => {
            let command: Vec<&str> = prompt.text.split_whitespace().collect();
            Some(format!("Wants to run {}", command.join(" ")))
        }
        "edit" => Some(match prompt.edits.as_ref().map_or(0, Vec::len) {
            0 | 1 => format!("Wants to edit {}", last_name(&prompt.text)),
            files => format!("Wants to edit {files} files"),
        }),
        _ => None,
    }
}

fn waiting_on(said: &str) -> String {
    match said {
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

/// `/home/me/storefront` as `storefront`.
pub(super) fn last_name(path: &str) -> &str {
    let mut names = path.split(['/', '\\']).filter(|name| !name.is_empty());
    names.next_back().unwrap_or(path)
}

fn clipped(line: String) -> String {
    match line.char_indices().nth(LONGEST) {
        None => line,
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(action: &str, text: &str, files: usize) -> Prompt {
        serde_json::from_value(serde_json::json!({
            "id": "1", "action": action, "text": text, "edits": vec![0; files],
        }))
        .unwrap()
    }

    #[test]
    fn a_body_says_what_the_prompt_asks_for_else_the_agents_words() {
        for (action, text, files, says) in [
            (
                "run",
                " pnpm  test\n --run ",
                0,
                "Wants to run pnpm test --run",
            ),
            ("edit", r"C:\work\app\main.ts", 1, "Wants to edit main.ts"),
            ("edit", "/work/a.ts", 3, "Wants to edit 3 files"),
            ("other", "anything", 0, "Waiting on a permission prompt"),
        ] {
            let prompt = prompt(action, text, files);
            assert_eq!(waits_on(Some(&prompt), Some("permission prompt")), says);
        }
        assert_eq!(waits_on(None, Some("pick a branch.")), "Pick a branch");
        assert_eq!(waits_on(None, Some(" ")), "Waiting for you");
        assert_eq!(waits_on(None, None), "Waiting for you");
    }

    #[test]
    fn a_long_command_is_cut_between_characters() {
        let says = waits_on(Some(&prompt("run", &"é".repeat(5_000), 0)), None);
        assert_eq!(says.chars().count(), LONGEST + 1);
        assert!(says.ends_with("é…"));
    }
}
