//! `session:commands`: what a session takes behind a `/`, best first.
//!
//! The commands are its agent's ([`crate::agent::commands`]): those built in,
//! and those of the files a launch in the session's profile, or its folder,
//! would be given, or those an agent lists itself
//! ([`AgentCommands::given`]). A list from files is read once and kept until one of those
//! files changes, which only a look at their folders' entries tells. The
//! order is worked out for each answer from the uses counted so far and those
//! since ([`crate::history::command_use`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use floti_protocol::channel::Router;
use floti_protocol::channels::common::SessionRecord;
use floti_protocol::channels::sessions::{SessionCommand, SessionCommands};
use floti_protocol::channels::workspace::{EffectiveView, EffectiveViewRequest};

use super::blocking::BlockingRoutes;
use super::{Caller, Feature, FeatureContext};
use crate::agent::commands::{AgentCommands, Listed, best_first, listed, listed_with, names};
use crate::agent_config::{ConfigReader, EffectiveInput, NO_AGENT_CONFIG};
use crate::history::command_use::CommandUses;
use crate::server::hosted::Hosted;
use crate::session::epoch_ms;

pub(crate) struct Commands {
    hosted: Arc<Hosted>,
    reader: Option<Arc<ConfigReader>>,
    kept: Arc<Kept>,
}

/// What is kept from one request to the next.
struct Kept {
    lists: Lists,
    uses: CommandUses,
}

impl Commands {
    pub fn new(context: &FeatureContext) -> Self {
        let hosted = Arc::clone(&context.hosted);
        let reader =
            ConfigReader::of(hosted.backends(), hosted.ledger().shared_store()).map(Arc::new);
        let kept = Kept {
            lists: Lists::default(),
            uses: CommandUses::of(&hosted.ledger().store()),
        };
        Self {
            hosted,
            reader,
            kept: Arc::new(kept),
        }
    }
}

impl Feature for Commands {
    fn requests<'a>(&'a self, _: Caller, router: &mut Router<'a>) {
        router.handle_blocking::<SessionCommands, _>(move |session| {
            let hosted = Arc::clone(&self.hosted);
            let reader = self.reader.clone();
            let kept = Arc::clone(&self.kept);
            move || commands_of(&hosted, reader.as_deref(), &kept, session.host_session_id)
        });
    }
}

fn commands_of(
    hosted: &Hosted,
    reader: Option<&ConfigReader>,
    kept: &Kept,
    session: u64,
) -> Result<Vec<SessionCommand>, String> {
    let (record, agent) = hosted.known(session)?;
    let commands = hosted
        .backends()
        .iter()
        .find(|backend| *backend.id() == record.backend)
        .and_then(|backend| backend.commands())
        .ok_or_else(|| format!("{agent} has no commands Floti knows."))?;
    let all = match commands.given(&hosted.conversation_of(session)?.launched) {
        Some(given) => Arc::new(listed_with(commands, given)),
        None => {
            let reader = reader.ok_or_else(|| NO_AGENT_CONFIG.to_owned())?;
            from_files(reader, kept, session, &record, commands)?
        }
    };
    let remembered = commands.remembered();
    let used = kept
        .uses
        .used(
            &record.backend,
            &names(&all),
            remembered.as_ref(),
            epoch_ms(),
        )
        .map_err(|err| err.to_string())?;
    Ok(best_first(&all, &used))
}

/// `commands`' list with the files a launch in session `session`'s profile, or
/// its folder, would be given.
fn from_files(
    reader: &ConfigReader,
    kept: &Kept,
    session: u64,
    record: &SessionRecord,
    commands: &dyn AgentCommands,
) -> Result<Arc<Vec<Listed>>, String> {
    let request = |profile_id: Option<u64>| EffectiveViewRequest {
        cwd: profile_id.is_none().then(|| record.cwd.clone()),
        profile_id,
        overlays: Vec::new(),
        backend: Some(record.backend.clone()),
    };
    // The profile may have been deleted since the session began.
    let input = match record.profile_id {
        Some(profile) => reader
            .composition(&request(Some(profile)))
            .or_else(|_| reader.composition(&request(None))),
        None => reader.composition(&request(None)),
    }?;
    kept.lists.of(session, commands, &input, || {
        reader.view(Some(&record.backend), &input)
    })
}

/// The most sessions a list is kept for.
const MOST_KEPT: usize = 64;

/// How deep a folder of commands or skills is looked into.
const DEEPEST: usize = 8;

/// Folders with no command or skill in them, and often a great deal else.
const SKIPPED: [&str; 2] = ["node_modules", ".git"];

/// A file as its folder's entry has it: a change to it changes one of these.
type Entry = (PathBuf, u64, Option<SystemTime>);

struct List {
    entries: Vec<Entry>,
    listed: Arc<Vec<Listed>>,
}

/// Each session's list, with the files it was read from.
#[derive(Default)]
struct Lists(Mutex<HashMap<u64, List>>);

impl Lists {
    /// `session`'s list, given by `read` when it has none yet or its files
    /// are not as they were.
    fn of(
        &self,
        session: u64,
        commands: &dyn AgentCommands,
        input: &EffectiveInput,
        read: impl FnOnce() -> Result<EffectiveView, String>,
    ) -> Result<Arc<Vec<Listed>>, String> {
        let lock = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Before the files are read, so one that changes meanwhile is read again.
        let entries = entries_in(&commands.folders(input));
        if let Some(kept) = lock().get(&session).filter(|kept| kept.entries == entries) {
            return Ok(Arc::clone(&kept.listed));
        }
        let listed = Arc::new(listed(commands, &read()?));
        let mut lists = lock();
        if lists.len() >= MOST_KEPT {
            lists.clear();
        }
        lists.insert(
            session,
            List {
                entries,
                listed: Arc::clone(&listed),
            },
        );
        Ok(listed)
    }
}

/// The Markdown files under `folders`, none of them opened.
fn entries_in(folders: &[PathBuf]) -> Vec<Entry> {
    let mut entries = Vec::new();
    for folder in folders {
        look_in(folder, 0, &mut entries);
    }
    entries.sort_unstable();
    entries
}

fn look_in(folder: &Path, depth: usize, entries: &mut Vec<Entry>) {
    let Ok(items) = std::fs::read_dir(folder) else {
        return;
    };
    for item in items.flatten() {
        let path = item.path();
        let Ok(kind) = item.file_type() else {
            continue;
        };
        if kind.is_dir() {
            let skipped = SKIPPED.iter().any(|name| item.file_name() == *name);
            if depth < DEEPEST && !skipped {
                look_in(&path, depth + 1, entries);
            }
        } else if kind.is_file() {
            entries.extend(item.metadata().ok().and_then(|meta| entry(path, &meta)));
        } else {
            // A link to a skill's folder is not walked into, only its own file seen.
            for path in [path.join("SKILL.md"), path] {
                entries.extend(
                    std::fs::metadata(&path)
                        .ok()
                        .and_then(|meta| entry(path, &meta)),
                );
            }
        }
    }
}

fn entry(path: PathBuf, meta: &std::fs::Metadata) -> Option<Entry> {
    let markdown = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"));
    (meta.is_file() && markdown).then(|| (path, meta.len(), meta.modified().ok()))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::agent::AgentBackend as _;
    use crate::agent::claude_code::ClaudeCodeBackend;
    use crate::testkit::TestDirs;

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn a_sessions_files_are_read_once_and_again_only_when_one_changes() {
        let dirs = TestDirs::new();
        let backend: ClaudeCodeBackend = crate::agent_config::test_backend(&dirs);
        let input = EffectiveInput {
            cwd: dirs.folder("my project"),
            ..EffectiveInput::default()
        };
        let skill = input.cwd.join(".claude/skills/ship-it/SKILL.md");
        put(&skill, "---\ndescription: Ships.\n---\n");

        let lists = Lists::default();
        let reads = Cell::new(0);
        let names = |session| -> Vec<String> {
            let commands = backend.commands().unwrap();
            lists
                .of(session, commands, &input, || {
                    reads.set(reads.get() + 1);
                    Ok(backend.config().unwrap().effective_view(&input).unwrap())
                })
                .unwrap()
                .iter()
                .filter(|one| !one.built_in)
                .map(|one| one.command.name.clone())
                .collect()
        };
        assert_eq!(names(1), ["ship-it"]);
        put(&input.cwd.join("notes.md"), "not a command");
        put(
            &skill.with_file_name("node_modules/some-package/README.md"),
            "not a command",
        );
        assert_eq!(names(1), ["ship-it"]);
        assert_eq!(reads.get(), 1);

        put(&input.cwd.join(".claude/commands/draft.md"), "Write it.");
        assert_eq!(names(1), ["draft", "ship-it"]);
        put(&skill, "---\nuser-invocable: false\n---\n");
        assert_eq!(names(1), ["draft"]);
        assert_eq!(reads.get(), 3);
        assert_eq!(names(2), ["draft"], "each session has its own");
        assert_eq!(reads.get(), 4);
    }
}
