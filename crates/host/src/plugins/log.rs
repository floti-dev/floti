//! Each plugin's log, as Settings shows it (`plugins:log`): what its service
//! printed, what its background script wrote with `console`, and what the
//! host noted about it, oldest first, the last [`LOG_LINES`] kept.
//!
//! Kept in memory for the run, by plugin id. Nothing here is ever written
//! to a file or the host's own log, and a service's token never reaches it:
//! a service's output is cleaned of it before it is pushed
//! ([`services::supervisor`](super::services::supervisor)).

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

use floti_protocol::channels::plugins::{PluginLogLine, PluginLogStream};

use super::secrets::SecretValue;

/// How many log lines are kept for each plugin.
pub const LOG_LINES: usize = 1000;

/// What a stored secret's value is shown as to an agent.
const SECRET_SHOWN_AS: &str = "[secret]";

/// The shortest line of a value of several lines that is looked for by itself.
const PIECE_MIN: usize = 8;

/// Every spelling of `secrets` a line may hold, the longest first, so that one
/// that is part of another leaves none of it: a value as it is and as JSON
/// writes it, and each line of one of several lines, which a log has apart.
fn spellings(secrets: &[SecretValue]) -> Vec<String> {
    let mut spelled: Vec<String> = secrets
        .iter()
        .map(SecretValue::expose)
        .flat_map(|value| {
            let json = serde_json::Value::from(value).to_string();
            let pieces = value
                .lines()
                .map(str::trim)
                .filter(|piece| piece.len() >= PIECE_MIN);
            [value, &json[1..json.len() - 1]]
                .into_iter()
                .chain(pieces)
                .filter(|spelling| !spelling.trim().is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    spelled.sort_unstable_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    spelled.dedup();
    spelled
}

/// `lines` as an agent reads them: each with its time and who wrote it, the
/// host, the plugin on its output or on its error output, and none of the
/// values of `secrets`, wherever they stand.
pub fn for_agents(lines: Vec<PluginLogLine>, secrets: &[SecretValue]) -> Vec<String> {
    let secrets = spellings(secrets);
    lines
        .into_iter()
        .map(|line| {
            let by = match line.stream {
                PluginLogStream::Host => "Floti",
                PluginLogStream::Out => "out",
                PluginLogStream::Err => "err",
            };
            let text = secrets.iter().fold(line.text, |text, secret| {
                text.replace(secret.as_str(), SECRET_SHOWN_AS)
            });
            format!("{} {by}: {text}", line.at)
        })
        .collect()
}

/// Every plugin's log lines.
#[derive(Default)]
pub struct PluginLogs {
    lines: Mutex<HashMap<String, VecDeque<PluginLogLine>>>,
}

impl PluginLogs {
    fn lines(&self) -> MutexGuard<'_, HashMap<String, VecDeque<PluginLogLine>>> {
        self.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds one line to `plugin`'s log, dropping its oldest past
    /// [`LOG_LINES`].
    pub fn push(&self, plugin: &str, stream: PluginLogStream, text: String) {
        let mut lines = self.lines();
        let kept = lines.entry(plugin.to_owned()).or_default();
        if kept.len() == LOG_LINES {
            kept.pop_front();
        }
        kept.push_back(PluginLogLine {
            at: crate::agent_config::time::now_iso(),
            stream,
            text,
        });
    }

    /// `plugin`'s log, oldest first.
    pub fn of(&self, plugin: &str) -> Vec<PluginLogLine> {
        self.lines()
            .get(plugin)
            .map(|kept| kept.iter().cloned().collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_reads_every_line_with_who_wrote_it() {
        let logs = PluginLogs::default();
        for (stream, text) in [
            (PluginLogStream::Host, "started node, listening"),
            (PluginLogStream::Out, "42 rows"),
            (PluginLogStream::Err, "TypeError: x is undefined"),
        ] {
            logs.push("p", stream, text.to_owned());
        }
        let read = for_agents(logs.of("p"), &[]);
        for (line, says) in read.iter().zip([
            " Floti: started node, listening",
            " out: 42 rows",
            " err: TypeError: x is undefined",
        ]) {
            assert!(line.ends_with(says), "{read:?}");
        }
        assert_eq!(read.len(), 3);
    }

    #[test]
    fn an_agent_reads_a_line_whole_but_for_the_values_of_the_plugins_secrets() {
        let secrets = [
            "hunter2",
            "hunter2-long",
            "say \"hi\"",
            "BEGIN-KEY\nmiddle-part\nab",
        ]
        .map(|value| SecretValue::new(value.to_owned()));
        for (printed, read) in [
            (
                "sent xhunter2y, then hunter2",
                "sent x[secret]y, then [secret]",
            ),
            ("with hunter2-long.", "with [secret]."),
            (
                r#"{"pass":"say \"hi\"","n":2}"#,
                r#"{"pass":"[secret]","n":2}"#,
            ),
            ("BEGIN-KEY", "[secret]"),
            ("  middle-part", "  [secret]"),
            ("ab is no secret by itself", "ab is no secret by itself"),
        ] {
            let logs = PluginLogs::default();
            logs.push("p", PluginLogStream::Out, printed.to_owned());
            let told = for_agents(logs.of("p"), &secrets);
            assert!(told[0].ends_with(&format!(" out: {read}")), "{told:?}");
        }
    }

    #[test]
    fn a_plugins_log_keeps_its_last_lines_oldest_first_and_apart_from_the_others() {
        let logs = PluginLogs::default();
        for n in 0..=LOG_LINES {
            logs.push("busy", PluginLogStream::Out, format!("line {n}"));
        }
        logs.push("quiet", PluginLogStream::Host, "started".into());
        let busy = logs.of("busy");
        assert_eq!(busy.len(), LOG_LINES);
        assert_eq!(busy[0].text, "line 1");
        assert_eq!(busy[LOG_LINES - 1].text, format!("line {LOG_LINES}"));
        let quiet = logs.of("quiet");
        assert_eq!(quiet.len(), 1);
        assert_eq!(
            (quiet[0].stream, quiet[0].text.as_str()),
            (PluginLogStream::Host, "started")
        );
        assert!(logs.of("nobody").is_empty());
    }
}
