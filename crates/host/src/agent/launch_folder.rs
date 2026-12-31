//! A launch's own folder under Floti's data folder: everything one session
//! needs on disk that is not the agent's to keep. Agent tool registration
//! (with the session's token), a settings file, composed instructions and
//! overlays all go here, never into the agent's config or a repository.
//!
//! It is also the one thing the host and `floti hook` share. The host writes
//! the launch's rules into it (`rules.json`, [`LaunchFolder::write_rules`])
//! before the agent starts; the hook, which finds the folder through
//! `FLOTI_LAUNCH_DIR`, writes the session's status and conversation id into
//! it (`status.json`, [`HookStatus`]), and each permission request it leaves
//! to the agent's prompt ([`super::hook::request`]), and what the agent told it
//! of its context (`context.json`, [`ContextTold`]), where the host reads them. The host also keeps what the session's program last reported about
//! itself there (`report.json`, [`write_report`]), for the next host. Every one is written whole or not at all: to a temporary file beside them, then
//! renamed over them ([`write_whole`]), so a reader never sees half of one.
//!
//! The folder is removed when its session ends. One left by a crash is swept
//! at host start, and only when every process that owns it is provably gone:
//! a process the OS will not answer about counts as alive, and an owner that
//! cannot be read means keep. Removal unlinks the overlays' links and never
//! walks into one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use floti_protocol::Knowable;
use floti_protocol::channels::common::PermissionMode;
use serde::{Deserialize, Serialize};

use super::rules::{LaunchRules, RULES_FILE};
use crate::platform::links;
use crate::platform::private_files::{Native as PrivateNative, PrivateFiles as _};
use crate::platform::process_tree::ProcessTree;
use crate::session::{BlockedKind, ReportedStatus};
use crate::{Error, Result};

/// The folder under the data folder that holds every launch's folder.
pub const LAUNCHES_DIR: &str = "launches";

/// The prefix on every launch folder, which is what marks one as Floti's to
/// sweep.
const PREFIX: &str = "launch-";

/// The file in a launch folder naming the processes that own it.
const OWNERS_FILE: &str = "owners.json";

/// The file in a launch folder holding the session's status, as `floti hook`
/// last wrote it.
pub const STATUS_FILE: &str = "status.json";

/// The file in a launch folder holding what the session's program last
/// reported about itself, as the host read it.
pub const REPORT_FILE: &str = "report.json";

/// The file in a launch folder holding what the agent told `floti hook` of its
/// context ([`ContextTold`]).
pub const CONTEXT_FILE: &str = "context.json";

/// The status file's version. A file of another version is not read.
const STATUS_VERSION: u32 = 1;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Owners {
    pids: Vec<u32>,
}

/// What a launch folder keeps, as it is to be under Floti's data folder.
pub const KEPT_DIR: &str = "kept";

/// One launch's folder, made fresh for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchFolder {
    path: PathBuf,
}

impl LaunchFolder {
    /// A new, empty launch folder under `data`, owned by this process.
    pub fn create(data: &Path) -> Result<Self> {
        let parent = data.join(LAUNCHES_DIR);
        std::fs::create_dir_all(&parent)
            .map_err(|source| Error::path("create the launches folder", &parent, source))?;
        let mut suffix = [0u8; 6];
        super::fill_random(&mut suffix);
        let path = parent.join(format!(
            "{PREFIX}{}-{}",
            std::process::id(),
            super::hex(&suffix)
        ));
        std::fs::create_dir(&path)
            .map_err(|source| Error::path("create a launch folder", &path, source))?;
        let folder = Self { path };
        folder.write_owners(&Owners {
            pids: vec![std::process::id()],
        })?;
        Ok(folder)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A folder in this one for what outlives the launch: when the launch
    /// folder is removed its files go to `place` under Floti's data folder.
    /// Here and there it is this user's alone.
    pub fn keeping(&self, place: &Path) -> Result<PathBuf> {
        let kept = self.path.join(KEPT_DIR);
        PrivateNative.private_folder(&kept)?;
        let path = kept.join(place);
        std::fs::create_dir_all(&path).map_err(|source| Error::path("create", &path, source))?;
        Ok(path)
    }

    /// Writes `contents` to `name` in the folder and answers its path.
    pub fn write(&self, name: &str, contents: impl AsRef<[u8]>) -> Result<PathBuf> {
        let path = self.path.join(name);
        std::fs::write(&path, contents).map_err(|source| Error::path("write", &path, source))?;
        Ok(path)
    }

    /// Writes the launch's rules, mode and folders as `rules.json`, whole or
    /// not at all, and answers its path.
    pub fn write_rules(&self, rules: &LaunchRules) -> Result<PathBuf> {
        let path = self.path.join(RULES_FILE);
        write_whole(&path, rules.to_json().as_bytes())
            .map_err(|source| Error::path("write", &path, source))?;
        Ok(path)
    }

    /// Records `pid`, the session's own process, as an owner too, so a
    /// session that outlives a crashed host keeps its files.
    pub fn add_owner(&self, pid: u32) -> Result<()> {
        let mut owners = read_owners(&self.path).unwrap_or_default();
        if !owners.pids.contains(&pid) {
            owners.pids.push(pid);
        }
        self.write_owners(&owners)
    }

    /// Removes the folder, unlinking its links first.
    pub fn remove(&self) -> Result<()> {
        remove_launch_folder(&self.path)
    }

    fn write_owners(&self, owners: &Owners) -> Result<()> {
        let json = serde_json::to_vec(owners).expect("owners serialise");
        self.write(OWNERS_FILE, json).map(drop)
    }
}

/// Writes `contents` to `path` whole or not at all: into a temporary file in
/// the same folder, named for this process and a random suffix so two
/// writers never share one, then renamed over `path`. A reader sees the old
/// file or the new one, never part of either. The temporary file is removed
/// when the rename fails.
pub fn write_whole(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("the path names no file"))?
        .to_string_lossy();
    let mut suffix = [0u8; 6];
    super::fill_random(&mut suffix);
    let temp = path.with_file_name(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        super::hex(&suffix)
    ));
    std::fs::write(&temp, contents)?;
    std::fs::rename(&temp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// What a session is doing, as `floti hook` last wrote it into the launch
/// folder: the state the agent's latest event put it in, the conversation it
/// is in, the agent's process when the event said, and when it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookStatus {
    pub state: HookState,
    pub conversation_id: Option<String>,
    /// The file the agent keeps that conversation in, when its event named
    /// it.
    pub conversation_file: Option<String>,
    /// The agent's own process, when its event gave it; `None` otherwise,
    /// and the record then belongs to the session's program as long as it
    /// runs.
    pub agent_pid: Option<u32>,
    /// The mode the agent said it runs in, which its user may have changed
    /// since the launch; `None` for an agent whose events do not say.
    pub mode: Option<PermissionMode>,
    /// When it was written, in milliseconds since the epoch.
    pub at_ms: u64,
}

/// A session's state, as the hook writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookState {
    Working,
    Idle,
    Blocked(BlockedKind),
    /// The turn failed, with what the agent said, when it said anything.
    Error(Option<String>),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusForm {
    version: u32,
    state: StateName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blocked: Option<BlockedName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conversation_file: Option<String>,
    #[serde(default)]
    agent_pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<PermissionMode>,
    at_ms: u64,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum StateName {
    Working,
    Idle,
    Blocked,
    Error,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum BlockedName {
    Permission,
    Question,
    Auth,
}

impl HookStatus {
    /// The `status.json` text.
    pub fn to_json(&self) -> String {
        let (state, blocked, message) = match &self.state {
            HookState::Working => (StateName::Working, None, None),
            HookState::Idle => (StateName::Idle, None, None),
            HookState::Blocked(kind) => (
                StateName::Blocked,
                Some(match kind {
                    BlockedKind::Permission => BlockedName::Permission,
                    BlockedKind::Question => BlockedName::Question,
                    BlockedKind::Auth => BlockedName::Auth,
                }),
                None,
            ),
            HookState::Error(message) => (StateName::Error, None, message.clone()),
        };
        serde_json::to_string(&StatusForm {
            version: STATUS_VERSION,
            state,
            blocked,
            message,
            conversation_id: self.conversation_id.clone(),
            conversation_file: self.conversation_file.clone(),
            agent_pid: self.agent_pid,
            mode: self.mode,
            at_ms: self.at_ms,
        })
        .expect("a status serializes")
    }

    /// A status from `status.json` text, or `None` for text that is not one
    /// this floti reads: another version, a blocked state without its kind,
    /// or anything that does not parse.
    pub fn from_json(text: &str) -> Option<Self> {
        let form: StatusForm = serde_json::from_str(text).ok()?;
        if form.version != STATUS_VERSION {
            return None;
        }
        let state = match (form.state, form.blocked) {
            (StateName::Working, _) => HookState::Working,
            (StateName::Idle, _) => HookState::Idle,
            (StateName::Blocked, Some(kind)) => HookState::Blocked(match kind {
                BlockedName::Permission => BlockedKind::Permission,
                BlockedName::Question => BlockedKind::Question,
                BlockedName::Auth => BlockedKind::Auth,
            }),
            (StateName::Blocked, None) => return None,
            (StateName::Error, _) => HookState::Error(form.message),
        };
        Some(Self {
            state,
            conversation_id: form.conversation_id.filter(|id| !id.is_empty()),
            conversation_file: form.conversation_file,
            agent_pid: form.agent_pid,
            mode: form.mode,
            at_ms: form.at_ms,
        })
    }
}

/// Writes `status` into the launch folder `folder`, whole or not at all.
pub fn write_status(folder: &Path, status: &HookStatus) -> std::io::Result<()> {
    write_whole(&folder.join(STATUS_FILE), status.to_json().as_bytes())
}

/// The status the hook last wrote into the launch folder `folder`, or `None`
/// when it has written none or wrote one this floti cannot read.
pub fn read_status(folder: &Path) -> Option<HookStatus> {
    let text = std::fs::read_to_string(folder.join(STATUS_FILE)).ok()?;
    HookStatus::from_json(&text)
}

/// What an agent told `floti hook` of its context, as far as it said.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextTold {
    /// A model, by its id, and the size of its window in tokens.
    pub window: Option<(String, u64)>,
    /// The variables of the agent's own environment that bear on it, those
    /// that are set.
    pub env: BTreeMap<String, String>,
}

/// Keeps `told` in the launch folder `folder`, whole or not at all, and only
/// where it says something new. A window told before stays until another is.
pub fn write_context(folder: &Path, mut told: ContextTold) -> std::io::Result<()> {
    let kept = read_context(folder);
    if told.window.is_none() {
        told.window = kept.as_ref().and_then(|kept| kept.window.clone());
    }
    if kept.as_ref() == Some(&told) {
        return Ok(());
    }
    write_whole(
        &folder.join(CONTEXT_FILE),
        &serde_json::to_vec(&told).expect("what was told serializes"),
    )
}

/// What the agent last told the hook of its context, or `None` where it has
/// told nothing this floti can read.
pub fn read_context(folder: &Path) -> Option<ContextTold> {
    let text = std::fs::read(folder.join(CONTEXT_FILE)).ok()?;
    serde_json::from_slice(&text).ok()
}

/// Keeps `report`, what the session's program last reported about itself, in
/// the launch folder `folder`, whole or not at all; `None` keeps nothing.
pub fn write_report(folder: &Path, report: Option<&ReportedStatus>) -> std::io::Result<()> {
    let path = folder.join(REPORT_FILE);
    let Some(report) = report else {
        return match std::fs::remove_file(&path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
    };
    write_whole(
        &path,
        &serde_json::to_vec(report).expect("a report serializes"),
    )
}

/// The report last kept in the launch folder `folder`, or `None` when there
/// is none or this floti cannot read it.
pub fn read_report(folder: &Path) -> Option<ReportedStatus> {
    serde_json::from_slice(&std::fs::read(folder.join(REPORT_FILE)).ok()?).ok()
}

/// Removes the launch folder at `path`, unlinking every link in it and never
/// walking into one, once what it keeps ([`LaunchFolder::keeping`]) is in its
/// place.
pub fn remove_launch_folder(path: &Path) -> Result<()> {
    if let Some(data) = path.parent().and_then(Path::parent) {
        for kept in std::fs::read_dir(path.join(KEPT_DIR)).into_iter().flatten() {
            let Ok(kept) = kept else { continue };
            let place = data.join(kept.file_name());
            if PrivateNative.private_folder(&place).is_ok() {
                move_files(&kept.path(), &place);
            }
        }
    }
    links::remove_tree(&links::Native, path)
}

/// Moves the files under `from`, but for empty ones, to the same places under
/// `to`. One that cannot be moved is left.
fn move_files(from: &Path, to: &Path) {
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    for entry in entries.flatten() {
        let (path, place) = (entry.path(), to.join(entry.file_name()));
        if links::is_link(&path) {
            continue;
        }
        if path.is_dir() {
            move_files(&path, &place);
        } else if entry.metadata().is_ok_and(|meta| meta.len() > 0)
            && std::fs::create_dir_all(to).is_ok()
        {
            let _ = std::fs::rename(&path, &place);
        }
    }
}

fn read_owners(folder: &Path) -> Option<Owners> {
    let bytes = std::fs::read(folder.join(OWNERS_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Removes the launch folders under `data` whose every owner is provably
/// gone, and answers what it removed. Run at host start only.
pub fn sweep_launch_folders(data: &Path, tree: &dyn ProcessTree) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(data.join(LAUNCHES_DIR)) else {
        return Vec::new();
    };
    let mut removed = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_launch = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(PREFIX));
        if !is_launch || links::is_link(&path) || !path.is_dir() {
            continue;
        }
        let Some(owners) = read_owners(&path) else {
            continue;
        };
        let all_gone = !owners.pids.is_empty()
            && owners
                .pids
                .iter()
                .all(|&pid| tree.is_alive(pid) == Knowable::Known(false));
        if all_gone && remove_launch_folder(&path).is_ok() {
            removed.push(path);
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::platform::links::{FolderLinks, Native as Links};
    use crate::testkit::TestDirs;

    /// A machine whose processes answer as the test says.
    struct Machine(BTreeMap<u32, Knowable<bool>>);

    impl ProcessTree for Machine {
        fn end_tree(&self, _: u32, _: crate::platform::process_tree::Ending) -> Result<()> {
            Ok(())
        }

        fn is_alive(&self, pid: u32) -> Knowable<bool> {
            self.0.get(&pid).cloned().unwrap_or(Knowable::Known(false))
        }

        fn end_tree_with_this_process(&self) -> Knowable<bool> {
            Knowable::Unknown
        }

        fn tie_tree(&self, _: u32) {}

        fn untie_tree(&self, _: u32) {}
    }

    fn owned_by(data: &Path, pids: &[u32]) -> PathBuf {
        let folder = LaunchFolder::create(data).unwrap();
        folder
            .write_owners(&Owners {
                pids: pids.to_vec(),
            })
            .unwrap();
        folder.path().to_path_buf()
    }

    #[test]
    fn a_kept_report_reads_back_until_it_is_cleared_and_one_not_understood_is_none() {
        let dirs = TestDirs::new();
        let folder = LaunchFolder::create(&dirs.data).unwrap();
        let mut status = crate::session::ProgramStatus::default();
        assert_eq!(read_report(folder.path()), None);
        write_report(folder.path(), None).unwrap();
        status.feed(b"\x1b]7501;state=blocked:kind=question\x07", 7);
        write_report(folder.path(), status.current()).unwrap();
        assert_eq!(read_report(folder.path()).as_ref(), status.current());
        write_report(folder.path(), None).unwrap();
        assert_eq!(read_report(folder.path()), None);
        folder
            .write(REPORT_FILE, r#"{"report":{"state":"asleep"}}"#)
            .unwrap();
        assert_eq!(read_report(folder.path()), None);
    }

    #[test]
    fn a_launch_folder_is_new_under_the_data_folder_and_owned_by_this_process() {
        let dirs = TestDirs::new();
        let one = LaunchFolder::create(&dirs.data).unwrap();
        let two = LaunchFolder::create(&dirs.data).unwrap();
        assert_ne!(one, two);
        assert!(one.path().starts_with(dirs.data.join(LAUNCHES_DIR)));
        assert_eq!(
            read_owners(one.path()).unwrap().pids,
            vec![std::process::id()]
        );
        one.add_owner(42).unwrap();
        assert_eq!(
            read_owners(one.path()).unwrap().pids,
            vec![std::process::id(), 42]
        );
    }

    #[test]
    fn a_whole_write_replaces_the_file_and_leaves_no_temporary_file() {
        let dirs = TestDirs::new();
        let folder = LaunchFolder::create(&dirs.data).unwrap();
        let path = folder.path().join("status.json");
        write_whole(&path, b"first").unwrap();
        write_whole(&path, b"second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        let names: Vec<String> = std::fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().all(|name| !name.ends_with(".tmp")),
            "{names:?}"
        );
        // A rename that cannot happen leaves the old file and no temporary.
        let blocked = folder.path().join("a folder");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("inside"), "kept").unwrap();
        assert!(write_whole(&blocked, b"over a folder").is_err());
        assert!(blocked.is_dir());
        let left = std::fs::read_dir(folder.path())
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".tmp")
            })
            .count();
        assert_eq!(left, 0);
    }

    #[test]
    fn the_rules_are_written_where_the_hook_reads_them() {
        use super::super::rules::{PathStyle, RuleSet, SessionFolders};
        let dirs = TestDirs::new();
        let folder = LaunchFolder::create(&dirs.data).unwrap();
        let rules = LaunchRules {
            mode: PermissionMode::DontAsk,
            folders: SessionFolders::new(PathStyle::Posix, "/work/my app", Vec::new(), "/home/me")
                .unwrap(),
            rules: RuleSet::parse("allow: command(git status *)").unwrap(),
        };
        let path = folder.write_rules(&rules).unwrap();
        assert_eq!(path, folder.path().join(RULES_FILE));
        let read = LaunchRules::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(read, rules);
    }

    #[test]
    fn every_status_round_trips_and_a_status_this_floti_cannot_read_is_none() {
        let dirs = TestDirs::new();
        let folder = LaunchFolder::create(&dirs.data).unwrap();
        assert_eq!(read_status(folder.path()), None, "none written yet");
        for state in [
            HookState::Working,
            HookState::Idle,
            HookState::Blocked(BlockedKind::Permission),
            HookState::Blocked(BlockedKind::Question),
            HookState::Blocked(BlockedKind::Auth),
            HookState::Error(Some("it broke".into())),
            HookState::Error(None),
        ] {
            let status = HookStatus {
                state,
                conversation_id: Some("c-1".into()),
                conversation_file: Some("/c/c-1.jsonl".into()),
                agent_pid: Some(4068),
                mode: Some(PermissionMode::Plan),
                at_ms: 1_800_000_000_000,
            };
            write_status(folder.path(), &status).unwrap();
            assert_eq!(read_status(folder.path()), Some(status));
        }
        let status = |text: &str| HookStatus::from_json(text);
        assert_eq!(
            status(r#"{"version":1,"state":"idle","atMs":5}"#),
            Some(HookStatus {
                state: HookState::Idle,
                conversation_id: None,
                conversation_file: None,
                agent_pid: None,
                mode: None,
                at_ms: 5,
            })
        );
        assert_eq!(status(r#"{"version":2,"state":"idle","atMs":5}"#), None);
        assert_eq!(status(r#"{"version":1,"state":"blocked","atMs":5}"#), None);
        assert_eq!(status(r#"{"version":1,"state":"asleep","atMs":5}"#), None);
        assert_eq!(status(r#"{"version":1,"state":"idle""#), None);
        assert_eq!(status(""), None);
    }

    #[test]
    fn what_was_told_of_a_window_stays_until_another_is() {
        let dirs = TestDirs::new();
        let folder = LaunchFolder::create(&dirs.data).unwrap();
        assert_eq!(read_context(folder.path()), None, "none written yet");
        let told = |window: Option<u64>, size: &str| ContextTold {
            window: window.map(|window| ("a-model".to_owned(), window)),
            env: BTreeMap::from([("SIZE".to_owned(), size.to_owned())]),
        };
        for (say, kept) in [
            (told(None, "1"), told(None, "1")),
            (told(Some(5), "1"), told(Some(5), "1")),
            (told(None, "2"), told(Some(5), "2")),
            (told(Some(6), "2"), told(Some(6), "2")),
        ] {
            write_context(folder.path(), say).unwrap();
            assert_eq!(read_context(folder.path()), Some(kept));
        }
    }

    #[test]
    fn sweeping_removes_only_folders_whose_every_owner_is_provably_gone() {
        let dirs = TestDirs::new();
        let gone = owned_by(&dirs.data, &[10, 11]);
        let one_alive = owned_by(&dirs.data, &[10, 20]);
        let denied = owned_by(&dirs.data, &[30]);
        let unknown = owned_by(&dirs.data, &[40]);
        let unreadable = owned_by(&dirs.data, &[10]);
        std::fs::write(unreadable.join(OWNERS_FILE), "not json").unwrap();
        let not_ours = dirs.data.join(LAUNCHES_DIR).join("something else");
        std::fs::create_dir_all(&not_ours).unwrap();

        // Access denied is alive by the time it reaches here: the process
        // tree's is_alive answers it so.
        let machine = Machine(BTreeMap::from([
            (20, Knowable::Known(true)),
            (30, Knowable::Known(true)),
            (40, Knowable::Unknown),
        ]));
        let removed = sweep_launch_folders(&dirs.data, &machine);

        assert_eq!(removed, vec![gone.clone()]);
        assert!(!gone.exists());
        for kept in [&one_alive, &denied, &unknown, &unreadable, &not_ours] {
            assert!(kept.exists(), "{} was kept", kept.display());
        }
    }

    #[test]
    fn what_a_launch_keeps_is_in_its_place_once_the_folder_is_gone() {
        let dirs = TestDirs::new();
        let folder = LaunchFolder::create(&dirs.data).unwrap();
        let kept = folder.keeping(Path::new("agent/chats")).unwrap();
        let place = dirs.data.join("agent");
        PrivateNative.private_folder(&place).unwrap();
        std::fs::create_dir(place.join("chats")).unwrap();
        std::fs::write(place.join("chats/one"), "before").unwrap();
        std::fs::write(kept.join("one"), "since").unwrap();
        std::fs::write(kept.join("empty"), "").unwrap();
        folder.remove().unwrap();

        assert!(!folder.path().exists());
        let read = |name: &str| std::fs::read_to_string(dirs.data.join("agent/chats").join(name));
        assert_eq!(read("one").unwrap(), "since");
        assert!(read("empty").is_err());
    }

    #[test]
    fn sweeping_unlinks_an_overlay_and_leaves_the_repository_it_points_into() {
        let dirs = TestDirs::new();
        let skills = dirs.folder("workspace/.claude/skills/think");
        std::fs::write(skills.join("SKILL.md"), "think").unwrap();
        let folder = owned_by(&dirs.data, &[10]);
        let overlay = folder.join("overlays").join("workspace");
        std::fs::create_dir_all(&overlay).unwrap();
        Links
            .link_folder(skills.parent().unwrap(), &overlay.join("skills"))
            .unwrap();

        let removed = sweep_launch_folders(&dirs.data, &Machine(BTreeMap::new()));

        assert_eq!(removed, vec![folder.clone()]);
        assert!(!folder.exists());
        assert_eq!(
            std::fs::read_to_string(skills.join("SKILL.md")).unwrap(),
            "think"
        );
    }
}
