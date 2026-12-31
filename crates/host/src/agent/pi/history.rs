//! Pi's conversations on disk, read from its session files and never written.
//!
//! A conversation is one file, `<time>_<id>.jsonl` ([`super::entries`]), there
//! from its first message on. Pi keeps it in a folder named for the session's
//! own (`~/.pi/agent/sessions/--<folder>--`), or directly in the folder that
//! `PI_CODING_AGENT_SESSION_DIR` names, or `sessionDir` in the user's settings
//! or the project's. All of these are looked in, and the folders its
//! conversations were last found in: a setting may have changed since one was
//! held. The projects are those Floti knows ([`Whereabouts`]), and their
//! settings are read at each look, so nothing has to be remembered.
//!
//! A read is bounded: lines are streamed, and one past
//! [`lines::MAX_LINE`] is passed over.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead as _, BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::SystemTime;

use floti_protocol::channels::sessions::{ArchiveMessage, ArchiveRole};
use serde::Deserialize;
use serde_json::Value;

use super::entries::{self, Branch, HEADER, Sent, text};
use super::{PI_SESSION_DIR, PiSettings, in_home, models};
use crate::agent::codex::lines::{self, Encoding};
use crate::agent::live::{LineAt, parse_line};
use crate::agent::transcript::session_title_from;
use crate::agent::{Conversation, Transcript, Whereabouts, WhereaboutsRead};
use crate::conversation::without_path;
use crate::{Error, Result};

/// The most of a file read for its header.
const MAX_HEADER: u64 = 64 * 1024;

/// A size and modification time, which say whether a file changed.
type Stamp = (u64, Option<SystemTime>);

/// Each file's conversation as last read: `None` for one that could not be,
/// which is not read again, nor its reason logged again, until it changes.
type Seen = HashMap<PathBuf, (Stamp, Option<Conversation>)>;

/// Where Pi keeps its conversations, and what was read of them.
pub(super) struct Sessions {
    home: PathBuf,
    agent_dir: PathBuf,
    /// What `PI_CODING_AGENT_SESSION_DIR` names.
    given: Option<PathBuf>,
    whereabouts: OnceLock<Arc<WhereaboutsRead>>,
    seen: Mutex<Seen>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawSettings {
    session_dir: Option<String>,
}

/// What a look at every folder found.
struct Listed {
    /// Each session file with its conversation's id.
    files: Vec<(String, PathBuf)>,
    /// Why a folder could not be looked in.
    unread: Option<Error>,
}

impl Sessions {
    pub fn new(settings: &PiSettings) -> Self {
        let given = settings
            .env
            .iter()
            .find(|(name, _)| name == PI_SESSION_DIR)
            .map(|(_, value)| in_home(&settings.home, Path::new(value)));
        Self {
            home: settings.home.clone(),
            agent_dir: settings.agent_dir.clone(),
            given,
            whereabouts: OnceLock::new(),
            seen: Mutex::default(),
        }
    }

    /// The folder the settings file `file` names, as it is written there.
    fn set_in(&self, file: &Path) -> Option<PathBuf> {
        let settings: RawSettings = models::read(file);
        let dir = settings.session_dir.filter(|dir| !dir.is_empty())?;
        Some(in_home(&self.home, Path::new(&dir)))
    }

    /// The folder Pi keeps every conversation under now, but for a project
    /// with one of its own.
    pub fn root(&self) -> PathBuf {
        self.given
            .clone()
            .or_else(|| self.set_in(&self.agent_dir.join("settings.json")))
            .filter(|dir| dir.is_absolute())
            .unwrap_or_else(|| self.agent_dir.join("sessions"))
    }

    pub fn use_whereabouts(&self, read: Arc<WhereaboutsRead>) {
        let _ = self.whereabouts.set(read);
    }

    /// The folders the projects of `folders` have their conversations in, by
    /// their own settings or a relative path in the user's. Settings that are
    /// there and cannot be read are told in `unread`.
    fn of_projects(&self, folders: &[PathBuf], unread: &mut Option<Error>) -> Vec<PathBuf> {
        let users = self
            .set_in(&self.agent_dir.join("settings.json"))
            .filter(|dir| dir.is_relative());
        let set = folders.iter().filter_map(|folder| {
            let settings = folder.join(".pi").join("settings.json");
            match std::fs::File::open(&settings) {
                Ok(_) => {}
                Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                    unread.get_or_insert(Error::path("read", &settings, err));
                }
                Err(_) => return Some(folder.join(users.as_ref()?)),
            }
            let dir = self.set_in(&settings).or_else(|| users.clone())?;
            Some(folder.join(dir))
        });
        set.collect()
    }

    /// Every session file.
    ///
    /// # Errors
    ///
    /// Which projects there are could not be read.
    fn files(&self) -> Result<Listed> {
        let mut roots = vec![self.root(), self.agent_dir.join("sessions")];
        let mut files = Vec::new();
        let mut unread = None;
        if let Some(read) = self.whereabouts.get() {
            let Whereabouts {
                folders, records, ..
            } = read()?;
            // The variable is over every setting.
            if self.given.is_none() {
                roots.extend(self.of_projects(&folders, &mut unread));
            }
            let kept = records.iter().filter_map(|file| file.parent());
            roots.extend(kept.map(Path::to_path_buf));
        }
        let mut seen = BTreeSet::new();
        for root in roots {
            if !seen.insert(root.clone()) {
                continue;
            }
            for folder in list(&root, &mut files, &mut unread) {
                if seen.insert(folder.clone()) {
                    list(&folder, &mut files, &mut unread);
                }
            }
        }
        Ok(Listed { files, unread })
    }

    /// The files conversation `id` is kept in.
    ///
    /// # Errors
    ///
    /// None was found, and a folder it could be in cannot be read.
    pub fn records(&self, id: &str) -> Result<Vec<PathBuf>> {
        let Listed { files, unread } = self.files()?;
        let found: Vec<PathBuf> = files
            .into_iter()
            .filter(|(of, _)| of.eq_ignore_ascii_case(id))
            .map(|(_, file)| file)
            .collect();
        match unread {
            Some(err) if found.is_empty() => Err(err),
            _ => Ok(found),
        }
    }

    /// The file conversation `id` is reopened from: the one last written.
    pub fn record(&self, id: &str) -> Result<Option<PathBuf>> {
        let written = |file: &PathBuf| std::fs::metadata(file).and_then(|of| of.modified()).ok();
        Ok(self.records(id)?.into_iter().max_by_key(written))
    }

    /// The provider and the id of the model conversation `id` was on last, on
    /// the way it took: the one chosen last or, with none chosen since, the
    /// one that answered. `None` where its file says none or cannot be read.
    pub fn last_model(&self, id: &str) -> Option<(String, String)> {
        let file = self.record(id).ok()??;
        let branch = Branch::read(&file).ok()?;
        let mut last = None;
        lines::for_each_line(&file, Encoding::Plain, |at, line| {
            if branch.leaves_out(at) {
                return;
            }
            let Some(entry) = parse_line(line) else {
                return;
            };
            let named = match text(&entry, "type") {
                Some("model_change") => text(&entry, "provider").zip(text(&entry, "modelId")),
                Some("message") => entry
                    .get("message")
                    .filter(|message| text(message, "role") == Some("assistant"))
                    .and_then(|message| text(message, "provider").zip(text(message, "model"))),
                _ => None,
            };
            if let Some((provider, model)) = named {
                last = Some((provider.to_owned(), model.to_owned()));
            }
        })
        .ok()?;
        last
    }

    /// Every conversation, most recent first.
    ///
    /// # Errors
    ///
    /// There is none, and a folder they could be in cannot be read.
    pub fn conversations(&self) -> Result<Vec<Conversation>> {
        let Listed { files, unread } = self.files()?;
        if let Some(err) = unread.filter(|_| files.is_empty()) {
            return Err(err);
        }
        let mut before = std::mem::take(&mut *self.seen());
        let mut now = Seen::with_capacity(files.len());
        for (id, file) in files {
            let Ok(meta) = std::fs::metadata(&file) else {
                continue;
            };
            let stamp = (meta.len(), meta.modified().ok());
            let conversation = match before.remove(&file) {
                Some((at, conversation)) if at == stamp => conversation,
                _ => read(&id, &file).map(|read| read.conversation),
            };
            now.insert(file, (stamp, conversation));
        }
        // Of a conversation kept twice, the one last written.
        let mut latest: HashMap<String, (Stamp, &Conversation)> = HashMap::new();
        for (stamp, conversation) in now.values() {
            let Some(conversation) = conversation else {
                continue;
            };
            let held = latest
                .entry(conversation.id.to_lowercase())
                .or_insert((*stamp, conversation));
            if (stamp.1, stamp.0) > (held.0.1, held.0.0) {
                *held = (*stamp, conversation);
            }
        }
        let mut found: Vec<Conversation> =
            latest.into_values().map(|(_, one)| one.clone()).collect();
        *self.seen() = now;
        found.sort_by(|a, b| b.last_at_ms.cmp(&a.last_at_ms).then(a.id.cmp(&b.id)));
        Ok(found)
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Conversation `id`'s messages, or `None` where it has no file that can
    /// be read.
    pub fn transcript(&self, id: &str) -> Result<Option<Transcript>> {
        // A pass lists every folder first, and then asks for each one.
        let listed = self
            .seen()
            .iter()
            .filter(|(file, (_, one))| {
                one.as_ref()
                    .is_some_and(|one| one.id.eq_ignore_ascii_case(id))
                    && file.is_file()
            })
            .max_by_key(|(_, ((len, modified), _))| (*modified, *len))
            .map(|(file, _)| file.clone());
        let file = match listed {
            Some(file) => Some(file),
            None => self.record(id)?,
        };
        Ok(file.and_then(|file| read(id, &file)))
    }
}

/// Adds the session files directly in `folder` to `files`, and answers the
/// folders in it that Pi names for a session's own. A link is not followed.
fn list(
    folder: &Path,
    files: &mut Vec<(String, PathBuf)>,
    unread: &mut Option<Error>,
) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return folders,
        Err(source) => {
            unread.get_or_insert(Error::path("list", folder, source));
            return folders;
        }
    };
    for entry in entries.flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let (Ok(kind), Some(name)) = (entry.file_type(), name.to_str()) else {
            continue;
        };
        if kind.is_dir() && name.starts_with("--") && name.ends_with("--") {
            folders.push(path);
        } else if kind.is_file()
            && let Some(stem) = name.strip_suffix(".jsonl")
            && let Some(id) = id_in(stem).or_else(|| header_id(&path))
        {
            files.push((id, path));
        }
    }
    folders
}

/// The id in a file name as Pi gives one: `2026-01-02T03-04-05-678Z_<id>`.
fn id_in(stem: &str) -> Option<String> {
    let (time, id) = stem.split_once('_')?;
    let shape = |c: char| if c.is_ascii_digit() { '0' } else { c };
    let shaped = time
        .chars()
        .map(shape)
        .eq("0000-00-00T00-00-00-000Z".chars());
    (shaped && !id.is_empty()).then(|| id.to_owned())
}

/// The id the header of `file` gives, for a file a person named.
fn header_id(file: &Path) -> Option<String> {
    let mut line = Vec::new();
    BufReader::new(std::fs::File::open(file).ok()?.take(MAX_HEADER))
        .read_until(b'\n', &mut line)
        .ok()?;
    let header = parse_line(&line)?;
    (text(&header, "type") == Some(HEADER)).then(|| text(&header, "id").map(str::to_owned))?
}

/// Conversation `id` in `file`, or `None` where it cannot be read, with the
/// reason in the host's log.
fn read(id: &str, file: &Path) -> Option<Transcript> {
    read_telling(id, file, &mut |line| crate::log_line!("{line}"))
}

/// [`read`], giving `tell` each line for the host's log. Agents can read the
/// log, so a line names neither the conversation nor its file.
fn read_telling(id: &str, file: &Path, tell: &mut dyn FnMut(String)) -> Option<Transcript> {
    let mut messages = Vec::new();
    let mut folder = None;
    let mut name = None;
    let mut skipped = 0usize;
    let streamed = Branch::read(file).and_then(|branch| {
        lines::for_each_line(file, Encoding::Plain, |at, line| {
            // What was written since is read on the next pass, by its size.
            if !branch.reached(at) || line.trim_ascii().is_empty() {
                return;
            }
            let Some(entry) = parse_line(line).filter(Value::is_object) else {
                skipped += 1;
                return;
            };
            match text(&entry, "type") {
                Some(HEADER) => folder = text(&entry, "cwd").map(str::to_owned),
                // The name is the file's own, whichever way it was given on.
                Some("session_info") => name = text(&entry, "name").map(str::to_owned),
                Some("message") if !branch.leaves_out(at) => {
                    messages.extend(messages_of(id, at, &entry));
                }
                _ => {}
            }
        })
    });
    if let Err(source) = streamed {
        let why = without_path(&Error::path("read", file, source));
        tell(format!("floti host: a Pi conversation was skipped: {why}"));
        return None;
    }
    if skipped > 0 {
        tell(format!(
            "floti host: {skipped} line(s) of a Pi conversation were skipped: not an entry Pi writes"
        ));
    }
    let prompts: Vec<String> = messages
        .iter()
        .filter(|message| message.role == ArchiveRole::User)
        .map(|message| message.text.clone())
        .collect();
    let derived = session_title_from(&prompts);
    let (title, title_fallback) = match name.filter(|name| !name.trim().is_empty()) {
        Some(name) => (name.trim().to_owned(), false),
        None => (derived.text, derived.fallback),
    };
    Some(Transcript {
        conversation: Conversation {
            id: id.to_owned(),
            folder: folder.filter(|folder| !folder.is_empty()),
            title,
            title_fallback,
            first_at_ms: messages.iter().map(|message| message.at).min(),
            last_at_ms: messages.iter().map(|message| message.at).max(),
            file: file.to_path_buf(),
        },
        messages,
    })
}

/// What a message said, if it is a turn somebody took: a prompt, or an answer
/// and a marker for each tool it called. `at` is its line in the file.
fn messages_of(id: &str, at: usize, entry: &Value) -> Vec<ArchiveMessage> {
    let (Some(when), Some(message)) = (entries::recorded_at(entry), entry.get("message")) else {
        return Vec::new();
    };
    let named = entries::name_of(id, at, entry);
    let content = message.get("content").unwrap_or(&Value::Null);
    let said = |uuid: String, role: ArchiveRole, text: String| ArchiveMessage {
        uuid,
        role,
        at: when,
        text,
        thinking: false,
    };
    match text(message, "role") {
        Some("user") => {
            let Sent { words, pictures } = entries::sent(content, LineAt::default());
            // A message here is text, where other agents tag a picture so.
            let tags = (1..=pictures.len()).map(|n| format!("[Image #{n}]"));
            let parts: Vec<String> = tags.chain(Some(words).filter(|w| !w.is_empty())).collect();
            if parts.is_empty() {
                return Vec::new();
            }
            vec![said(named, ArchiveRole::User, parts.join(" "))]
        }
        Some("assistant") => {
            let answer = entries::content_text(content).trim().to_owned();
            let calls = content.as_array().into_iter().flatten().filter_map(|part| {
                (text(part, "type") == Some("toolCall")).then(|| text(part, "name"))?
            });
            let marks = calls.enumerate().map(|(n, tool)| {
                let mark = format!("[tool: {tool}]");
                said(format!("{named}.{n}"), ArchiveRole::Assistant, mark)
            });
            let answer =
                (!answer.is_empty()).then(|| said(named.clone(), ArchiveRole::Assistant, answer));
            answer.into_iter().chain(marks).collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests;
