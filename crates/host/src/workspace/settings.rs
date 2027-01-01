//! The host's settings: the keys of `app_settings` that belong to the host
//! rather than to one client's window, typed, as
//! `packages/core/src/store/settings.ts` keeps them.
//!
//! Reads are tolerant and writes are strict. A row this host cannot read is
//! a fact about the past (another build wrote it), so one unreadable key
//! falls back to its default and the rest still load. A write whose value
//! does not fit is a mistake happening now, so a patch is validated whole
//! before anything is written, and one bad value writes nothing at all. A
//! refusal names each key and what was wrong with it, in the validator's
//! sentence.
//!
//! Every accepted write goes to each listener with the whole settings after
//! it, in the order the writes were made: that is what `settings:changed`
//! carries.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use floti_protocol::BackendId;
use floti_protocol::channels::common::NotifyLevel;
use floti_protocol::channels::workspace::{
    DEFAULT_AGENT_CHILDREN_PER_PARENT, DEFAULT_AGENT_COMMANDS_PER_PARENT, DEFAULT_AGENT_DEPTH,
    DEFAULT_AGENT_SESSIONS_PER_HOST, DEFAULT_AGENT_STARTS_PER_PARENT, DEFAULT_ARTIFACTS,
    DEFAULT_DESKTOP_MCP, DEFAULT_PUSH_RELAY, DEFAULT_REACH_SSH_PORT, DEFAULT_SESSION_AGENTS,
    DEFAULT_UPDATE_CHECK, HostSettings, HostSettingsPatch, LOCAL_MODEL_CARD_AUTOMATIC, SpeechWord,
};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::history::archive::{CEILING_RANGE, CEILING_SETTING, DEFAULT_CEILING};
use crate::store::Store;
use crate::{Error, Result};

/// How many projects may be pinned, as today.
pub const PINNED_PROJECTS_MAX: usize = 200;

/// The keys, as today's settings name them.
const SCAN_ROOTS: &str = "scanRoots";
const PINNED_PROJECTS: &str = "pinnedProjects";
const FIRST_RUN_COMPLETED_AT: &str = "firstRunCompletedAt";
const BACKEND_PATHS: &str = "backendPaths";
/// Today's one backend path, read when no `backendPaths` row has been
/// written, as Claude Code's.
const CLAUDE_PATH: &str = "claudePath";
const TERMINAL_SHELL: &str = "terminalShell";
const BROWSER_MCP: &str = "browserMcp";
const BROWSER_MCP_LOCAL_ONLY: &str = "browserMcpLocalOnly";
const SESSION_MCP: &str = "sessionMcp";
const DESKTOP_MCP: &str = "desktopMcp";
const ARTIFACTS: &str = "artifacts";
const RESTORE_WITHOUT_ASKING: &str = "restoreWithoutAsking";
const SESSION_AGENTS: &str = "sessionAgents";
const AGENT_CHILDREN_PER_PARENT: &str = "agentChildrenPerParent";
const AGENT_SESSIONS_PER_HOST: &str = "agentSessionsPerHost";
const AGENT_DEPTH: &str = "agentDepth";
const AGENT_STARTS_PER_PARENT: &str = "agentStartsPerParent";
const AGENT_COMMANDS_PER_PARENT: &str = "agentCommandsPerParent";
const UPDATE_CHECK: &str = "updateCheck";
const DEFAULT_BACKEND: &str = "defaultBackend";
const REACH_ANYWHERE: &str = "reachAnywhere";
const REACH_SSH_PORT: &str = "reachSshPort";
const REACH_RELAY: &str = "reachRelay";
const PUSH_RELAY: &str = "pushRelay";
const NOTIFY_DEFAULT: &str = "notifyDefault";
const NOTIFY_FROM_COMPUTER: &str = "notifyFromComputer";
const SHARE_PAGES: &str = "sharePages";
const SPEECH: &str = "speech";
const SPEECH_CLEANUP: &str = "speechCleanup";
const SPEECH_WORDS: &str = "speechWords";
const LOCAL_MODEL_FOLDERS: &str = "localModelFolders";
const LOCAL_MODEL_CARD: &str = "localModelCard";
const LOCAL_MODEL_MEMORY_LIMIT: &str = "localModelMemoryLimit";
const LOCAL_MODEL_PROGRAM_FOLDER: &str = "localModelProgramFolder";
const LOCAL_MODEL_PROGRAM: &str = "localModelProgram";
const LOCAL_MODEL_SERVERS: &str = "localModelServers";
const LOCAL_MODEL_PRESET: &str = "localModelPreset";

/// What each limit may be set to. A limit of none is the setting "Sessions
/// can start agents" turned off, so the lowest is one; the highest keeps a
/// typed number from being a runaway tree of processes.
pub const AGENT_CHILDREN_PER_PARENT_RANGE: RangeInclusive<u32> = 1..=32;
pub const AGENT_SESSIONS_PER_HOST_RANGE: RangeInclusive<u32> = 1..=128;
pub const AGENT_DEPTH_RANGE: RangeInclusive<u32> = 1..=8;
pub const AGENT_STARTS_PER_PARENT_RANGE: RangeInclusive<u32> = 1..=1000;
pub const AGENT_COMMANDS_PER_PARENT_RANGE: RangeInclusive<u32> = 1..=32;

/// The most words of the user's own, what the model may hear for each, and the
/// letters in any of them.
pub const SPEECH_WORDS_MAX: usize = 500;
pub const SPEECH_WORD_HEARD_MAX: usize = 20;
pub const SPEECH_WORD_LETTERS_MAX: usize = 100;

/// The most folders of the user's own that models are looked for in.
pub const LOCAL_MODEL_FOLDERS_MAX: usize = 50;
/// The most model servers.
pub const LOCAL_MODEL_SERVERS_MAX: usize = 20;
/// The most letters in a card's id.
pub const LOCAL_MODEL_CARD_LETTERS_MAX: usize = 100;
/// The least memory models can be held to, and more than any computer has.
pub const LOCAL_MODEL_MEMORY_RANGE: RangeInclusive<u64> = (1 << 30)..=(1 << 50);

/// The settings of a host nobody has changed anything on.
pub fn defaults() -> HostSettings {
    HostSettings {
        scan_roots: Vec::new(),
        pinned_projects: Vec::new(),
        first_run_completed_at: None,
        backend_paths: BTreeMap::new(),
        terminal_shell: None,
        transcript_archive_max_bytes: DEFAULT_CEILING,
        browser_mcp: true,
        // Off, because the browser pane defaults to the web: tools confined
        // to loopback beside a pane that is not would be a surprise.
        browser_mcp_local_only: false,
        session_mcp: true,
        desktop_mcp: DEFAULT_DESKTOP_MCP,
        artifacts: DEFAULT_ARTIFACTS,
        restore_without_asking: false,
        session_agents: DEFAULT_SESSION_AGENTS,
        agent_children_per_parent: DEFAULT_AGENT_CHILDREN_PER_PARENT,
        agent_sessions_per_host: DEFAULT_AGENT_SESSIONS_PER_HOST,
        agent_depth: DEFAULT_AGENT_DEPTH,
        agent_starts_per_parent: DEFAULT_AGENT_STARTS_PER_PARENT,
        agent_commands_per_parent: DEFAULT_AGENT_COMMANDS_PER_PARENT,
        update_check: DEFAULT_UPDATE_CHECK,
        default_backend: BackendId::claude_code(),
        reach_anywhere: false,
        reach_ssh_port: DEFAULT_REACH_SSH_PORT,
        reach_relay: String::new(),
        push_relay: DEFAULT_PUSH_RELAY.to_owned(),
        notify_default: NotifyLevel::default(),
        notify_from_computer: false,
        share_pages: false,
        speech: false,
        speech_cleanup: false,
        speech_words: Vec::new(),
        local_model_folders: Vec::new(),
        local_model_card: LOCAL_MODEL_CARD_AUTOMATIC.to_owned(),
        local_model_memory_limit: None,
        local_model_program_folder: None,
        local_model_program: None,
        local_model_servers: Vec::new(),
        local_model_preset: None,
    }
}

/// The settings `conn` holds, each key it does not hold or cannot read at
/// its default.
pub fn read(conn: &Connection) -> Result<HostSettings> {
    let rows = rows(conn)?;
    let mut settings = defaults();
    let take = |key: &str, apply: &mut dyn FnMut(&str) -> bool| {
        if let Some(value) = rows.get(key) {
            // A value that does not parse keeps the default.
            let _ = apply(value);
        }
    };
    take(SCAN_ROOTS, &mut |text| set(text, &mut settings.scan_roots));
    take(PINNED_PROJECTS, &mut |text| {
        set(text, &mut settings.pinned_projects)
    });
    take(FIRST_RUN_COMPLETED_AT, &mut |text| {
        set(text, &mut settings.first_run_completed_at)
    });
    take(TERMINAL_SHELL, &mut |text| {
        set(text, &mut settings.terminal_shell)
    });
    take(CEILING_SETTING, &mut |text| {
        set(text, &mut settings.transcript_archive_max_bytes)
    });
    take(BROWSER_MCP, &mut |text| {
        set(text, &mut settings.browser_mcp)
    });
    take(BROWSER_MCP_LOCAL_ONLY, &mut |text| {
        set(text, &mut settings.browser_mcp_local_only)
    });
    take(SESSION_MCP, &mut |text| {
        set(text, &mut settings.session_mcp)
    });
    take(DESKTOP_MCP, &mut |text| {
        set(text, &mut settings.desktop_mcp)
    });
    take(ARTIFACTS, &mut |text| set(text, &mut settings.artifacts));
    take(RESTORE_WITHOUT_ASKING, &mut |text| {
        set(text, &mut settings.restore_without_asking)
    });
    take(SESSION_AGENTS, &mut |text| {
        set(text, &mut settings.session_agents)
    });
    take(UPDATE_CHECK, &mut |text| {
        set(text, &mut settings.update_check)
    });
    take(REACH_ANYWHERE, &mut |text| {
        set(text, &mut settings.reach_anywhere)
    });
    take(REACH_SSH_PORT, &mut |text| {
        let mut port = settings.reach_ssh_port;
        let fits = set(text, &mut port) && port != 0;
        if fits {
            settings.reach_ssh_port = port;
        }
        fits
    });
    // One that is no relay's address keeps the default, the public ones.
    take(REACH_RELAY, &mut |text| {
        let mut relay = String::new();
        let fits = set(text, &mut relay) && relay_problem(&relay).is_none();
        if fits {
            settings.reach_relay = relay;
        }
        fits
    });
    // One that is no relay's address keeps the default, Floti's own.
    take(PUSH_RELAY, &mut |text| {
        let mut relay = String::new();
        let fits = set(text, &mut relay) && push_relay_problem(&relay).is_none();
        if fits {
            settings.push_relay = relay;
        }
        fits
    });
    take(NOTIFY_DEFAULT, &mut |text| {
        set(text, &mut settings.notify_default)
    });
    take(NOTIFY_FROM_COMPUTER, &mut |text| {
        set(text, &mut settings.notify_from_computer)
    });
    take(SHARE_PAGES, &mut |text| {
        set(text, &mut settings.share_pages)
    });
    take(SPEECH, &mut |text| set(text, &mut settings.speech));
    take(SPEECH_CLEANUP, &mut |text| {
        set(text, &mut settings.speech_cleanup)
    });
    take(SPEECH_WORDS, &mut |text| {
        let mut words = Vec::new();
        let fits = set(text, &mut words) && speech_words_problem(&words).is_none();
        if fits {
            settings.speech_words = words;
        }
        fits
    });
    take(LOCAL_MODEL_FOLDERS, &mut |text| {
        let mut folders = Vec::new();
        let fits = set(text, &mut folders) && model_folders_problem(&folders).is_none();
        if fits {
            settings.local_model_folders = folders;
        }
        fits
    });
    take(LOCAL_MODEL_CARD, &mut |text| {
        let mut card = String::new();
        let fits = set(text, &mut card) && card_problem(&card).is_none();
        if fits {
            settings.local_model_card = card;
        }
        fits
    });
    take(LOCAL_MODEL_MEMORY_LIMIT, &mut |text| {
        let mut limit = None;
        let fits =
            set(text, &mut limit) && limit.is_none_or(|limit| memory_problem(limit).is_none());
        if fits {
            settings.local_model_memory_limit = limit;
        }
        fits
    });
    take(LOCAL_MODEL_PROGRAM_FOLDER, &mut |text| {
        let mut folder: Option<String> = None;
        let fits = set(text, &mut folder)
            && folder
                .as_deref()
                .is_none_or(|folder| executable_path_problem(folder).is_none());
        if fits {
            settings.local_model_program_folder = folder;
        }
        fits
    });
    take(LOCAL_MODEL_PROGRAM, &mut |text| {
        let mut program: Option<String> = None;
        let fits = set(text, &mut program)
            && program
                .as_deref()
                .is_none_or(|program| executable_path_problem(program).is_none());
        if fits {
            settings.local_model_program = program;
        }
        fits
    });
    take(LOCAL_MODEL_SERVERS, &mut |text| {
        let mut servers = Vec::new();
        let fits = set(text, &mut servers) && model_servers_problem(&servers).is_none();
        if fits {
            settings.local_model_servers = servers;
        }
        fits
    });
    take(LOCAL_MODEL_PRESET, &mut |text| {
        let mut file: Option<String> = None;
        let fits = set(text, &mut file)
            && file
                .as_deref()
                .is_none_or(|file| executable_path_problem(file).is_none());
        if fits {
            settings.local_model_preset = file;
        }
        fits
    });
    // An id no backend could have keeps the default, as a value that does
    // not parse does.
    take(
        DEFAULT_BACKEND,
        &mut |text| match serde_json::from_str::<BackendId>(text) {
            Ok(id) if backend_id_problem(&id).is_none() => {
                settings.default_backend = id;
                true
            }
            _ => false,
        },
    );
    // A limit outside its range keeps its default, as a value that does not
    // parse does: a row another build wrote must not widen a limit.
    take(AGENT_CHILDREN_PER_PARENT, &mut |text| {
        set_within(
            text,
            &AGENT_CHILDREN_PER_PARENT_RANGE,
            &mut settings.agent_children_per_parent,
        )
    });
    take(AGENT_SESSIONS_PER_HOST, &mut |text| {
        set_within(
            text,
            &AGENT_SESSIONS_PER_HOST_RANGE,
            &mut settings.agent_sessions_per_host,
        )
    });
    take(AGENT_DEPTH, &mut |text| {
        set_within(text, &AGENT_DEPTH_RANGE, &mut settings.agent_depth)
    });
    take(AGENT_STARTS_PER_PARENT, &mut |text| {
        set_within(
            text,
            &AGENT_STARTS_PER_PARENT_RANGE,
            &mut settings.agent_starts_per_parent,
        )
    });
    take(AGENT_COMMANDS_PER_PARENT, &mut |text| {
        set_within(
            text,
            &AGENT_COMMANDS_PER_PARENT_RANGE,
            &mut settings.agent_commands_per_parent,
        )
    });
    match rows.get(BACKEND_PATHS) {
        Some(text) => {
            set(text, &mut settings.backend_paths);
        }
        None => {
            if let Some(Some(path)) = rows
                .get(CLAUDE_PATH)
                .and_then(|text| serde_json::from_str::<Option<String>>(text).ok())
                && !path.trim().is_empty()
            {
                settings
                    .backend_paths
                    .insert(BackendId::claude_code(), path);
            }
        }
    }
    Ok(settings)
}

/// Parses `text` into `field`, leaving it as it was when it does not parse.
fn set<T: DeserializeOwned>(text: &str, field: &mut T) -> bool {
    match serde_json::from_str(text) {
        Ok(value) => {
            *field = value;
            true
        }
        Err(_) => false,
    }
}

/// [`set`], for a count that must lie in `range`.
fn set_within(text: &str, range: &RangeInclusive<u32>, field: &mut u32) -> bool {
    match serde_json::from_str::<u32>(text) {
        Ok(value) if range.contains(&value) => {
            *field = value;
            true
        }
        _ => false,
    }
}

fn rows(conn: &Connection) -> Result<BTreeMap<String, String>> {
    let mut select = conn
        .prepare("SELECT key, value FROM app_settings")
        .map_err(sql("read the settings"))?;
    let rows = select
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(sql("read the settings"))?;
    rows.collect::<rusqlite::Result<BTreeMap<String, String>>>()
        .map_err(sql("read the settings"))
}

/// What is wrong with each value `patch` carries, as `key: sentence`, in the
/// order of the settings. Empty when every value fits.
pub fn problems(patch: &HostSettingsPatch) -> Vec<String> {
    let mut out = Vec::new();
    let mut check = |key: &str, problem: Option<String>| {
        if let Some(problem) = problem {
            out.push(format!("{key}: {problem}"));
        }
    };
    if let Some(roots) = &patch.scan_roots {
        check(SCAN_ROOTS, scan_roots_problem(roots));
    }
    if let Some(pins) = &patch.pinned_projects {
        check(PINNED_PROJECTS, pinned_projects_problem(pins));
    }
    if let Some(Some(at)) = &patch.first_run_completed_at {
        check(FIRST_RUN_COMPLETED_AT, timestamp_problem(at));
    }
    if let Some(paths) = &patch.backend_paths {
        check(BACKEND_PATHS, backend_paths_problem(paths));
    }
    if let Some(Some(shell)) = &patch.terminal_shell {
        check(TERMINAL_SHELL, executable_path_problem(shell));
    }
    if let Some(backend) = &patch.default_backend {
        check(DEFAULT_BACKEND, backend_id_problem(backend));
    }
    if patch.reach_ssh_port == Some(0) {
        check(
            REACH_SSH_PORT,
            Some("expected 1 to 65535, got 0".to_owned()),
        );
    }
    if let Some(relay) = &patch.reach_relay {
        check(REACH_RELAY, relay_problem(relay));
    }
    if let Some(relay) = &patch.push_relay {
        check(PUSH_RELAY, push_relay_problem(relay));
    }
    if let Some(words) = &patch.speech_words {
        check(SPEECH_WORDS, speech_words_problem(words));
    }
    if let Some(folders) = &patch.local_model_folders {
        check(LOCAL_MODEL_FOLDERS, model_folders_problem(folders));
    }
    if let Some(card) = &patch.local_model_card {
        check(LOCAL_MODEL_CARD, card_problem(card));
    }
    if let Some(Some(limit)) = patch.local_model_memory_limit {
        check(LOCAL_MODEL_MEMORY_LIMIT, memory_problem(limit));
    }
    if let Some(Some(folder)) = &patch.local_model_program_folder {
        check(LOCAL_MODEL_PROGRAM_FOLDER, executable_path_problem(folder));
    }
    if let Some(Some(program)) = &patch.local_model_program {
        check(LOCAL_MODEL_PROGRAM, executable_path_problem(program));
    }
    if let Some(servers) = &patch.local_model_servers {
        check(LOCAL_MODEL_SERVERS, model_servers_problem(servers));
    }
    if let Some(Some(file)) = &patch.local_model_preset {
        check(LOCAL_MODEL_PRESET, executable_path_problem(file));
    }
    if let Some(bytes) = patch.transcript_archive_max_bytes
        && !CEILING_RANGE.contains(&bytes)
    {
        check(
            CEILING_SETTING,
            Some(format!(
                "expected {} to {}, got {bytes}",
                CEILING_RANGE.start(),
                CEILING_RANGE.end()
            )),
        );
    }
    for (key, value, range) in [
        (
            AGENT_CHILDREN_PER_PARENT,
            patch.agent_children_per_parent,
            AGENT_CHILDREN_PER_PARENT_RANGE,
        ),
        (
            AGENT_SESSIONS_PER_HOST,
            patch.agent_sessions_per_host,
            AGENT_SESSIONS_PER_HOST_RANGE,
        ),
        (AGENT_DEPTH, patch.agent_depth, AGENT_DEPTH_RANGE),
        (
            AGENT_STARTS_PER_PARENT,
            patch.agent_starts_per_parent,
            AGENT_STARTS_PER_PARENT_RANGE,
        ),
        (
            AGENT_COMMANDS_PER_PARENT,
            patch.agent_commands_per_parent,
            AGENT_COMMANDS_PER_PARENT_RANGE,
        ),
    ] {
        if let Some(value) = value
            && !range.contains(&value)
        {
            check(
                key,
                Some(format!(
                    "expected {} to {}, got {value}",
                    range.start(),
                    range.end()
                )),
            );
        }
    }
    out
}

/// A string as the sentences quote it.
fn quoted(text: &str) -> String {
    serde_json::to_string(text).expect("a string is JSON")
}

/// Absolute only: a relative root would be read against whatever folder the
/// host happened to start in, so one setting would scan two folders.
fn scan_roots_problem(roots: &[String]) -> Option<String> {
    roots.iter().find_map(|root| {
        if root.trim().is_empty() {
            Some(format!(
                "expected every root to be a path, got {}",
                quoted(root)
            ))
        } else if !Path::new(root).is_absolute() {
            Some(format!("expected an absolute path, got {}", quoted(root)))
        } else {
            None
        }
    })
}

/// A set of absolute paths, each once ignoring case: two spellings of one
/// folder would be two pins only one of which could be taken out.
fn pinned_projects_problem(pins: &[String]) -> Option<String> {
    if pins.len() > PINNED_PROJECTS_MAX {
        return Some(format!(
            "expected at most {PINNED_PROJECTS_MAX} projects, got {}",
            pins.len()
        ));
    }
    let mut seen = std::collections::HashSet::new();
    pins.iter().find_map(|pin| {
        if pin.trim().is_empty() {
            Some(format!(
                "expected every pin to be a path, got {}",
                quoted(pin)
            ))
        } else if !Path::new(pin).is_absolute() {
            Some(format!("expected an absolute path, got {}", quoted(pin)))
        } else if !seen.insert(pin.to_lowercase()) {
            Some(format!(
                "expected each project once, got {} twice",
                quoted(pin)
            ))
        } else {
            None
        }
    })
}

/// Parsed, not pattern-matched.
fn timestamp_problem(at: &str) -> Option<String> {
    at.parse::<jiff::Timestamp>()
        .is_err()
        .then(|| format!("expected an ISO timestamp or null, got {}", quoted(at)))
}

/// Absolute, for the reason a scan root is: a bare name would be found on
/// the `PATH` of whatever started the host, so the setting would name
/// different programs on different starts.
fn executable_path_problem(path: &str) -> Option<String> {
    if path.trim().is_empty() {
        Some(format!(
            "expected an absolute path or null, got {}",
            quoted(path)
        ))
    } else if !Path::new(path).is_absolute() {
        Some(format!("expected an absolute path, got {}", quoted(path)))
    } else {
        None
    }
}

/// The plain shell's backend id, which no agent CLI has.
pub(crate) const PLAIN_BACKEND: &str = "shell";

/// An agent backend's id: letters, digits, `.`, `_` and `-`, starting with a
/// letter or digit, at most 64 long, as `BACKEND_ID_PATTERN` in
/// `packages/core` has it. The user's shell is no agent CLI, so it is never
/// the default. One this host does not run is kept: the same settings travel
/// to hosts with other agents installed, and a launch falls back from it.
fn backend_id_problem(backend: &BackendId) -> Option<String> {
    let id = backend.as_str();
    let well_formed = (1..=64).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !well_formed {
        Some(format!("expected a program's id, got {}", quoted(id)))
    } else if id == PLAIN_BACKEND {
        Some(format!(
            "expected a program, got {}, the plain shell",
            quoted(id)
        ))
    } else {
        None
    }
}

/// Empty is the public relays. What was typed is not repeated: an address may
/// hold a password.
fn relay_problem(relay: &str) -> Option<String> {
    if relay.is_empty() {
        return None;
    }
    floti_route::relay_problem(relay).map(str::to_owned)
}

/// What was typed is not repeated, for the reason [`relay_problem`] gives.
fn push_relay_problem(relay: &str) -> Option<String> {
    crate::push::relay_url(relay)
        .is_none()
        .then(|| "expected a relay's https:// address".to_owned())
}

fn speech_words_problem(words: &[SpeechWord]) -> Option<String> {
    if words.len() > SPEECH_WORDS_MAX {
        return Some(format!(
            "expected at most {SPEECH_WORDS_MAX} words, got {}",
            words.len()
        ));
    }
    let fits =
        |text: &String| !text.trim().is_empty() && text.chars().count() <= SPEECH_WORD_LETTERS_MAX;
    words.iter().find_map(|word| {
        if !fits(&word.word) || !word.heard.iter().chain(&word.what).all(fits) {
            Some(format!(
                "expected 1 to {SPEECH_WORD_LETTERS_MAX} letters in each word"
            ))
        } else if word.heard.len() > SPEECH_WORD_HEARD_MAX {
            Some(format!(
                "expected at most {SPEECH_WORD_HEARD_MAX} ways a word is heard"
            ))
        } else {
            None
        }
    })
}

/// Absolute folders, each once ignoring case.
fn model_folders_problem(folders: &[String]) -> Option<String> {
    if folders.len() > LOCAL_MODEL_FOLDERS_MAX {
        return Some(format!(
            "expected at most {LOCAL_MODEL_FOLDERS_MAX} folders, got {}",
            folders.len()
        ));
    }
    let mut seen = std::collections::HashSet::new();
    scan_roots_problem(folders).or_else(|| {
        folders.iter().find_map(|folder| {
            (!seen.insert(folder.to_lowercase()))
                .then(|| format!("expected each folder once, got {} twice", quoted(folder)))
        })
    })
}

/// Bare `http(s)` addresses, each once. What was typed is not repeated: an
/// address may hold a password.
fn model_servers_problem(servers: &[String]) -> Option<String> {
    if servers.len() > LOCAL_MODEL_SERVERS_MAX {
        return Some(format!(
            "expected at most {LOCAL_MODEL_SERVERS_MAX} servers, got {}",
            servers.len()
        ));
    }
    let mut seen = std::collections::HashSet::new();
    servers.iter().find_map(|server| {
        if !is_bare_url(server) {
            Some("expected a server's http:// or https:// address, without a name or a password in it".to_owned())
        } else if !seen.insert(plain_address(server)) {
            Some("expected each server once".to_owned())
        } else {
            None
        }
    })
}

/// Whether `address` says where a server is and nothing more.
fn is_bare_url(address: &str) -> bool {
    url::Url::parse(address).is_ok_and(|url| {
        address.trim() == address
            && matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    })
}

/// A server's address as two that name one server are the same: without the
/// port its scheme has anyway, and without the `/v1` or `/` at its end.
pub fn plain_address(address: &str) -> String {
    let Ok(url) = url::Url::parse(address) else {
        return address.to_owned();
    };
    let path = url.path().trim_end_matches('/');
    let path = path.strip_suffix("/v1").unwrap_or(path);
    let path = path.trim_end_matches('/');
    format!("{}{path}", &url[..url::Position::BeforePath])
}

/// A word: `automatic`, `none` or a card's id. One that is not in the computer
/// is kept, as a card can be taken out and put back.
fn card_problem(card: &str) -> Option<String> {
    let fits = !card.is_empty()
        && card.len() <= LOCAL_MODEL_CARD_LETTERS_MAX
        && card
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    (!fits).then(|| "expected automatic, none or a card's id".to_owned())
}

fn memory_problem(limit: u64) -> Option<String> {
    let range = LOCAL_MODEL_MEMORY_RANGE;
    (!range.contains(&limit)).then(|| {
        format!(
            "expected {} to {} or null, got {limit}",
            range.start(),
            range.end()
        )
    })
}

fn backend_paths_problem(paths: &BTreeMap<BackendId, String>) -> Option<String> {
    paths.iter().find_map(|(backend, path)| {
        executable_path_problem(path).map(|problem| format!("{problem} for {backend}"))
    })
}

/// A write refused or failed.
#[derive(Debug)]
pub enum SettingsWriteError {
    /// A value did not fit; nothing was written.
    Rejected(Vec<String>),
    /// The store could not be written.
    Store(Error),
}

impl fmt::Display for SettingsWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(problems) => write!(f, "settings rejected: {}", problems.join("; ")),
            Self::Store(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for SettingsWriteError {}

impl From<Error> for SettingsWriteError {
    fn from(err: Error) -> Self {
        Self::Store(err)
    }
}

/// Applies `patch` as one edit, validated first, and answers the settings
/// after it.
pub fn write(
    conn: &mut Connection,
    patch: &HostSettingsPatch,
) -> std::result::Result<HostSettings, SettingsWriteError> {
    let refused = problems(patch);
    if !refused.is_empty() {
        return Err(SettingsWriteError::Rejected(refused));
    }
    let mut values: Vec<(&str, String)> = Vec::new();
    let mut put = |key: &'static str, value: &dyn ErasedJson| values.push((key, value.json()));
    if let Some(value) = &patch.scan_roots {
        put(SCAN_ROOTS, value);
    }
    if let Some(value) = &patch.pinned_projects {
        put(PINNED_PROJECTS, value);
    }
    if let Some(value) = &patch.first_run_completed_at {
        put(FIRST_RUN_COMPLETED_AT, value);
    }
    if let Some(value) = &patch.backend_paths {
        put(BACKEND_PATHS, value);
    }
    if let Some(value) = &patch.terminal_shell {
        put(TERMINAL_SHELL, value);
    }
    if let Some(value) = &patch.transcript_archive_max_bytes {
        put(CEILING_SETTING, value);
    }
    if let Some(value) = &patch.browser_mcp {
        put(BROWSER_MCP, value);
    }
    if let Some(value) = &patch.browser_mcp_local_only {
        put(BROWSER_MCP_LOCAL_ONLY, value);
    }
    if let Some(value) = &patch.session_mcp {
        put(SESSION_MCP, value);
    }
    if let Some(value) = &patch.desktop_mcp {
        put(DESKTOP_MCP, value);
    }
    if let Some(value) = &patch.artifacts {
        put(ARTIFACTS, value);
    }
    if let Some(value) = &patch.restore_without_asking {
        put(RESTORE_WITHOUT_ASKING, value);
    }
    if let Some(value) = &patch.session_agents {
        put(SESSION_AGENTS, value);
    }
    if let Some(value) = &patch.agent_children_per_parent {
        put(AGENT_CHILDREN_PER_PARENT, value);
    }
    if let Some(value) = &patch.agent_sessions_per_host {
        put(AGENT_SESSIONS_PER_HOST, value);
    }
    if let Some(value) = &patch.agent_depth {
        put(AGENT_DEPTH, value);
    }
    if let Some(value) = &patch.agent_starts_per_parent {
        put(AGENT_STARTS_PER_PARENT, value);
    }
    if let Some(value) = &patch.agent_commands_per_parent {
        put(AGENT_COMMANDS_PER_PARENT, value);
    }
    if let Some(value) = &patch.update_check {
        put(UPDATE_CHECK, value);
    }
    if let Some(value) = &patch.default_backend {
        put(DEFAULT_BACKEND, value);
    }
    if let Some(value) = &patch.reach_anywhere {
        put(REACH_ANYWHERE, value);
    }
    if let Some(value) = &patch.reach_ssh_port {
        put(REACH_SSH_PORT, value);
    }
    if let Some(value) = &patch.reach_relay {
        put(REACH_RELAY, value);
    }
    if let Some(value) = &patch.push_relay {
        put(PUSH_RELAY, value);
    }
    if let Some(value) = &patch.notify_default {
        put(NOTIFY_DEFAULT, value);
    }
    if let Some(value) = &patch.notify_from_computer {
        put(NOTIFY_FROM_COMPUTER, value);
    }
    if let Some(value) = &patch.share_pages {
        put(SHARE_PAGES, value);
    }
    if let Some(value) = &patch.speech {
        put(SPEECH, value);
    }
    if let Some(value) = &patch.speech_cleanup {
        put(SPEECH_CLEANUP, value);
    }
    if let Some(value) = &patch.speech_words {
        put(SPEECH_WORDS, value);
    }
    if let Some(value) = &patch.local_model_folders {
        put(LOCAL_MODEL_FOLDERS, value);
    }
    if let Some(value) = &patch.local_model_card {
        put(LOCAL_MODEL_CARD, value);
    }
    if let Some(value) = &patch.local_model_memory_limit {
        put(LOCAL_MODEL_MEMORY_LIMIT, value);
    }
    if let Some(value) = &patch.local_model_program_folder {
        put(LOCAL_MODEL_PROGRAM_FOLDER, value);
    }
    if let Some(value) = &patch.local_model_program {
        put(LOCAL_MODEL_PROGRAM, value);
    }
    if let Some(value) = &patch.local_model_servers {
        put(LOCAL_MODEL_SERVERS, value);
    }
    if let Some(value) = &patch.local_model_preset {
        put(LOCAL_MODEL_PRESET, value);
    }
    let edit = conn.transaction().map_err(sql("write the settings"))?;
    for (key, value) in &values {
        edit.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            params![key, value],
        )
        .map_err(sql("write the settings"))?;
    }
    edit.commit().map_err(sql("write the settings"))?;
    Ok(read(conn)?)
}

/// A value written as its JSON.
trait ErasedJson {
    fn json(&self) -> String;
}

impl<T: Serialize> ErasedJson for T {
    fn json(&self) -> String {
        serde_json::to_string(self).expect("a setting is JSON")
    }
}

fn sql(action: &'static str) -> impl FnOnce(rusqlite::Error) -> Error {
    move |err| Error::io(action, std::io::Error::other(err))
}

type Listener = Box<dyn Fn(&HostSettings) + Send + Sync>;

/// The settings as the host serves them: read from and written to the store,
/// with every accepted write told to each listener.
pub struct SettingsService {
    store: Arc<Mutex<Store>>,
    /// Held from a write until its listeners have been told, so they hear
    /// the writes in the order they were made.
    writing: Mutex<()>,
    listeners: RwLock<Vec<Listener>>,
}

impl SettingsService {
    pub fn new(store: Arc<Mutex<Store>>) -> Self {
        Self {
            store,
            writing: Mutex::new(()),
            listeners: RwLock::new(Vec::new()),
        }
    }

    /// The settings now.
    pub fn read(&self) -> Result<HostSettings> {
        read(self.store().connection())
    }

    /// Applies `patch` and tells every listener the settings after it. A
    /// refused patch changes nothing and tells nobody.
    pub fn write(
        &self,
        patch: &HostSettingsPatch,
    ) -> std::result::Result<HostSettings, SettingsWriteError> {
        let _order = lock(&self.writing);
        let settings = write(self.store().connection_mut(), patch)?;
        for listener in self
            .listeners
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            listener(&settings);
        }
        Ok(settings)
    }

    /// Applies the patch `edit` makes of the settings as they are now, with
    /// no other write between the read and the write, so two edits of one
    /// list never lose each other's change. `edit` answering `None` writes
    /// nothing, tells nobody and answers the settings as they are.
    pub fn update(
        &self,
        edit: impl FnOnce(&HostSettings) -> Option<HostSettingsPatch>,
    ) -> std::result::Result<HostSettings, SettingsWriteError> {
        let _order = lock(&self.writing);
        let current = self.read()?;
        let Some(patch) = edit(&current) else {
            return Ok(current);
        };
        let settings = write(self.store().connection_mut(), &patch)?;
        for listener in self
            .listeners
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            listener(&settings);
        }
        Ok(settings)
    }

    /// Calls `listener` with the whole settings after every accepted write.
    pub fn on_change(&self, listener: impl Fn(&HostSettings) + Send + Sync + 'static) {
        self.listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Box::new(listener));
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        lock(&self.store)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
