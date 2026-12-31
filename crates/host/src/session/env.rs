//! The environment every session's program gets, whatever backend runs it.
//!
//! It is the host's own environment with two kinds of change (the desktop's
//! spike page applies the same rules to its single terminal, in
//! `packages/desktop/src/main/pty.ts`):
//!
//! - Variables a hosted agent must not inherit are removed. Claude Code
//!   stamps `CLAUDECODE` and `CLAUDE_CODE_*` on every process it spawns; a
//!   host started from inside a session would hand them on, and the hosted
//!   `claude` would decide it is a nested child and stop saving its
//!   transcript. The Electron and Node variables leak from a dev toolchain.
//!   `AI_AGENT` names the agent a program runs under, and `OSC7577_TOKEN` is
//!   the key of the terminal an agent was started in: both are another
//!   session's. So is what Pi sets for the programs it runs, each by its name:
//!   the user's own settings of Pi are `PI_*` too, and stay.
//! - `FLOTI_LAUNCH_DIR` ([`LAUNCH_DIR_ENV`]) names a session's own launch
//!   folder to `floti hook`, and the host sets it for each launch that runs
//!   the hook; one the host inherited, a parent session's, is removed, so a
//!   child never writes its status into its parent's folder.
//! - `FLOTI_SESSION` ([`SESSION_ENV`]) says a program runs in a session, a
//!   command child's too. The host sets it for each launch, and a plain
//!   terminal, which the user opens for themselves, never has it: one the
//!   host inherited is removed.
//! - `FLOTI_DRIVE_OTHER_AGENT` ([`DRIVE_AGENT_ENV`]) asks a host built for
//!   tests to offer a second fake backend, as a `pnpm dev --drive` window's
//!   host does. It is the host's to read and no session's.
//! - The terminal is advertised as what the client renders: `xterm-256color`
//!   with true colour and hyperlinks, and `NO_COLOR` is dropped. Claude Code
//!   resolves colour depth from `COLORTERM` first, and writes OSC 8 links only
//!   for a terminal that says it takes them.
//!
//! On macOS and Linux each launch also carries the user's login shell's
//! variables (read once by the host, `platform::login_env`), ahead of its
//! backend's own ([`login_launch_env`]), as a terminal app's new window would
//! have them, so a session whose host or keeper started at sign-in finds
//! what `/etc/paths`, Homebrew or a version manager put on `PATH`. They
//! travel with the launch, so a keeper that has run since before the read,
//! an older release's included, applies them as it applies any launch's.
//! Of them, what every session is stripped of or given here is left out, so
//! everything above still holds over them.
//!
//! Names are compared without regard to case, because Windows treats them
//! that way and a duplicate that differs only in case would reach the program.

use std::ffi::{OsStr, OsString};

/// The variable naming a session's launch folder to `floti hook`: where it
/// reads the launch's rules and writes the session's status.
pub const LAUNCH_DIR_ENV: &str = "FLOTI_LAUNCH_DIR";

/// The variable every session's program has, whatever it runs and whoever
/// started it, and so whatever that program runs. What an agent may not do
/// from its shell is refused where it is set.
pub const SESSION_ENV: &str = "FLOTI_SESSION";

/// The variable a `pnpm dev --drive` window sets to give its host, when that
/// host was built with the `testkit` feature, the other fake agent as a
/// second backend: the folder that fake keeps its conversations in.
pub const DRIVE_AGENT_ENV: &str = "FLOTI_DRIVE_OTHER_AGENT";

/// Variables removed from every session's environment.
pub const STRIPPED_ENV: &[&str] = &[
    "ELECTRON_RUN_AS_NODE",
    "ELECTRON_RENDERER_URL",
    "ELECTRON_IS_DEV",
    "NODE_OPTIONS",
    "NODE_ENV",
    "VITE_DEV_SERVER_URL",
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_BRIDGE_SESSION_ID",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_PID",
    "AI_AGENT",
    "OSC7577_TOKEN",
    "PI_CODING_AGENT",
    "PI_SESSION_ID",
    "PI_SESSION_FILE",
    "PI_PROVIDER",
    "PI_MODEL",
    "PI_REASONING_LEVEL",
    "OPENCODE_SESSION_ID",
    "NO_COLOR",
    LAUNCH_DIR_ENV,
    SESSION_ENV,
    DRIVE_AGENT_ENV,
];

/// Variables removed from every session's environment by their prefix: the
/// agent tools' address and token are a session's own, put there by the host
/// at launch, never a parent's passed on; and what Antigravity sets for the
/// programs it runs (`ANTIGRAVITY_CONVERSATION_ID` among them) names its
/// conversation, so a session started from inside one, of any agent, would
/// otherwise be taken for part of it.
pub const STRIPPED_PREFIXES: &[&str] = &["FLOTI_AGENT_", "ANTIGRAVITY_"];

/// Variables every session gets, replacing any the host had.
pub const TERMINAL_ENV: &[(&str, &str)] = &[
    ("TERM", "xterm-256color"),
    ("COLORTERM", "truecolor"),
    ("FORCE_HYPERLINK", "1"),
];

/// What a login shell sets about itself, which says nothing about a session:
/// its folder, the one before it, its depth and the last command it ran.
pub const SHELL_OWN_ENV: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_"];

/// A launch's own variables: the `login` shell's first, less
/// [`SHELL_OWN_ENV`] and what [`session_env`] strips or sets for every
/// session, then the backend's `extra`, which replace them. Without `login`
/// it is `extra` as it is.
pub fn login_launch_env(
    login: Option<&[(OsString, OsString)]>,
    extra: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = login
        .unwrap_or_default()
        .iter()
        .filter(|(name, _)| {
            !SHELL_OWN_ENV
                .iter()
                .chain(STRIPPED_ENV)
                .chain(TERMINAL_ENV.iter().map(|(set, _)| set))
                .any(|own| same_name(name, own))
                && !has_stripped_prefix(name)
        })
        .cloned()
        .collect();
    for (name, value) in extra {
        env.retain(|(existing, _)| !same_name(existing, &name));
        env.push((name, value));
    }
    env
}

/// The environment for one session: `inherited` (the host's own) with
/// [`STRIPPED_ENV`] removed and [`TERMINAL_ENV`] set, then the backend's
/// `extra` variables for this launch on top.
pub fn session_env(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
    extra: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = inherited
        .into_iter()
        .filter(|(name, _)| {
            !is_a_sessions(name) && !TERMINAL_ENV.iter().any(|(set, _)| same_name(name, set))
        })
        .collect();
    env.extend(
        TERMINAL_ENV
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value))),
    );
    for (name, value) in extra {
        env.retain(|(existing, _)| !same_name(existing, &name));
        env.push((name, value));
    }
    env
}

/// Takes out of this process's environment what marks it as a session's:
/// [`STRIPPED_ENV`] and [`STRIPPED_PREFIXES`]. What `floti update` and `floti
/// restart` start (the host, the desktop app, floti itself) inherits their
/// environment and is no session's, whatever shell they were typed in.
///
/// # Safety
///
/// Called while this process has only its main thread, so nothing reads the
/// environment meanwhile.
pub unsafe fn leave_session() {
    let mine: Vec<OsString> = std::env::vars_os()
        .map(|(name, _)| name)
        .filter(|name| is_a_sessions(name))
        .collect();
    for name in mine {
        // SAFETY: the caller's.
        unsafe { std::env::remove_var(name) };
    }
}

fn is_a_sessions(name: &OsStr) -> bool {
    STRIPPED_ENV.iter().any(|own| same_name(name, own)) || has_stripped_prefix(name)
}

/// `env` without the variables `set` already names.
pub fn unless_set<'a>(
    env: Vec<(OsString, OsString)>,
    set: impl IntoIterator<Item = &'a OsString>,
) -> Vec<(OsString, OsString)> {
    let set: Vec<&OsString> = set.into_iter().collect();
    env.into_iter()
        .filter(|(name, _)| !set.iter().any(|set| same_name(set, name)))
        .collect()
}

fn same_name(a: &OsStr, b: impl AsRef<OsStr>) -> bool {
    a.eq_ignore_ascii_case(b.as_ref())
}

fn has_stripped_prefix(name: &OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_uppercase();
    STRIPPED_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        list.iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect()
    }

    fn value<'a>(env: &'a [(OsString, OsString)], name: &str) -> Vec<&'a OsStr> {
        env.iter()
            .filter(|(existing, _)| same_name(existing, name))
            .map(|(_, value)| value.as_os_str())
            .collect()
    }

    #[test]
    fn a_variable_the_user_has_set_is_not_set_again() {
        let set = pairs(&[("path", "/bin"), ("VITE", "mine")]);
        let own = pairs(&[("Vite", "ours"), ("OTHER", "ours")]);
        // Names are compared as Windows compares them.
        assert_eq!(
            unless_set(own, set.iter().map(|(name, _)| name)),
            pairs(&[("OTHER", "ours")])
        );
    }

    #[test]
    fn strips_claude_code_session_variables_and_advertises_the_terminal() {
        let env = session_env(
            pairs(&[
                ("PATH", "/bin"),
                ("CLAUDECODE", "1"),
                ("CLAUDE_CODE_SESSION_ID", "abc"),
                ("claude_pid", "42"),
                ("NODE_OPTIONS", "--inspect"),
                ("NO_COLOR", "1"),
                ("term", "dumb"),
                ("COLORTERM", "no"),
            ]),
            pairs(&[("FLOTI_EXTRA", "yes")]),
        );
        assert_eq!(value(&env, "PATH"), ["/bin"]);
        for gone in [
            "CLAUDECODE",
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_PID",
            "NODE_OPTIONS",
            "NO_COLOR",
        ] {
            assert!(value(&env, gone).is_empty(), "{gone} reached the session");
        }
        assert_eq!(value(&env, "TERM"), ["xterm-256color"]);
        assert_eq!(value(&env, "COLORTERM"), ["truecolor"]);
        assert_eq!(value(&env, "FORCE_HYPERLINK"), ["1"]);
        assert_eq!(value(&env, "FLOTI_EXTRA"), ["yes"]);
    }

    #[test]
    fn a_floti_agent_variable_the_host_inherited_never_reaches_a_session() {
        let env = session_env(
            pairs(&[
                ("FLOTI_AGENT_TOKEN", "a parent's"),
                ("floti_agent_url", "http://127.0.0.1:1/mcp/agents"),
                ("FLOTI_AGENTS", "kept: not a FLOTI_AGENT_ name"),
            ]),
            pairs(&[("FLOTI_AGENT_TOKEN", "its own")]),
        );
        assert_eq!(value(&env, "FLOTI_AGENT_TOKEN"), ["its own"]);
        assert!(value(&env, "FLOTI_AGENT_URL").is_empty());
        assert_eq!(value(&env, "FLOTI_AGENTS").len(), 1);
    }

    #[test]
    fn what_antigravity_set_for_its_programs_never_reaches_a_session() {
        let env = session_env(
            pairs(&[
                ("ANTIGRAVITY_CONVERSATION_ID", "a parent's conversation"),
                ("antigravity_anything", "x"),
                ("ANTIGRAVITYX", "kept: not an ANTIGRAVITY_ name"),
            ]),
            Vec::new(),
        );
        assert!(value(&env, "ANTIGRAVITY_CONVERSATION_ID").is_empty());
        assert!(value(&env, "ANTIGRAVITY_ANYTHING").is_empty());
        assert_eq!(value(&env, "ANTIGRAVITYX").len(), 1);
    }

    #[test]
    fn the_session_opencode_names_to_its_programs_reaches_no_other() {
        let env = session_env(
            pairs(&[("OPENCODE_SESSION_ID", "x"), ("OPENCODE_DB", "x")]),
            Vec::new(),
        );
        assert!(value(&env, "OPENCODE_SESSION_ID").is_empty());
        assert_eq!(value(&env, "OPENCODE_DB"), ["x"], "the user's setting");
    }

    #[test]
    fn what_pi_set_for_its_programs_never_reaches_a_session_and_the_users_settings_of_it_do() {
        let set = [
            "pi_session_id",
            "PI_SESSION_FILE",
            "PI_PROVIDER",
            "PI_MODEL",
            "PI_REASONING_LEVEL",
            "PI_CODING_AGENT",
            "AI_AGENT",
            "OSC7577_TOKEN",
        ];
        let own = ["PI_CODING_AGENT_DIR", "PI_OFFLINE", "PI_CACHE_RETENTION"];
        let outside: Vec<(&str, &str)> = set.iter().chain(&own).map(|name| (*name, "x")).collect();
        let env = session_env(pairs(&outside), Vec::new());
        for name in set {
            assert!(value(&env, name).is_empty(), "{name}");
        }
        for name in own {
            assert_eq!(value(&env, name), ["x"], "{name}");
        }
    }

    #[test]
    fn a_launch_folder_the_host_inherited_never_reaches_a_session_and_its_own_does() {
        let env = session_env(
            pairs(&[("floti_launch_dir", "a parent's launch folder")]),
            Vec::new(),
        );
        assert!(value(&env, LAUNCH_DIR_ENV).is_empty());
        let env = session_env(
            pairs(&[("FLOTI_LAUNCH_DIR", "a parent's launch folder")]),
            pairs(&[(LAUNCH_DIR_ENV, "its own")]),
        );
        assert_eq!(value(&env, LAUNCH_DIR_ENV), ["its own"]);
    }

    #[test]
    fn a_sessions_mark_comes_from_its_own_launch_alone() {
        let outside = pairs(&[("floti_session", "a parent's")]);
        let env = session_env(outside.clone(), Vec::new());
        assert!(value(&env, SESSION_ENV).is_empty());
        let marked = login_launch_env(Some(&outside), pairs(&[(SESSION_ENV, "1")]));
        assert_eq!(value(&session_env(outside, marked), SESSION_ENV), ["1"]);
    }

    #[test]
    fn the_drive_windows_second_backend_variable_never_reaches_a_session() {
        let env = session_env(
            pairs(&[
                ("FLOTI_DRIVE_OTHER_AGENT", "the fake's folder"),
                ("floti_drive_other_agent", "the fake's folder"),
            ]),
            Vec::new(),
        );
        assert!(value(&env, DRIVE_AGENT_ENV).is_empty());
    }

    #[test]
    fn path_comes_from_the_login_shell_and_floti_s_variables_win_over_it() {
        let inherited = pairs(&[
            ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin"),
            ("HOME", "/Users/someone"),
            ("KEPT", "the keeper's"),
            ("TERM", "dumb"),
        ]);
        let login = pairs(&[
            ("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"),
            ("HOME", "/Users/someone"),
            ("NVM_DIR", "/Users/someone/.nvm"),
            ("TERM", "dumb"),
            ("colorterm", "no"),
            ("NO_COLOR", "1"),
            ("CLAUDECODE", "1"),
            ("FLOTI_LAUNCH_DIR", "the shell's"),
            ("FLOTI_AGENT_TOKEN", "the shell's"),
            ("PWD", "/Users/someone"),
            ("OLDPWD", "/"),
            ("SHLVL", "2"),
            ("_", "/usr/bin/env"),
        ]);
        let env = session_env(
            inherited,
            login_launch_env(Some(&login), pairs(&[("FLOTI_AGENT_TOKEN", "its own")])),
        );
        assert_eq!(
            value(&env, "PATH"),
            ["/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"]
        );
        assert_eq!(value(&env, "NVM_DIR"), ["/Users/someone/.nvm"]);
        assert_eq!(value(&env, "HOME"), ["/Users/someone"]);
        assert_eq!(value(&env, "KEPT"), ["the keeper's"]);
        assert_eq!(value(&env, "TERM"), ["xterm-256color"]);
        assert_eq!(value(&env, "COLORTERM"), ["truecolor"]);
        assert_eq!(value(&env, "FLOTI_AGENT_TOKEN"), ["its own"]);
        for gone in [
            "NO_COLOR",
            "CLAUDECODE",
            "FLOTI_LAUNCH_DIR",
            "PWD",
            "OLDPWD",
            "SHLVL",
            "_",
        ] {
            assert!(value(&env, gone).is_empty(), "{gone} reached the session");
        }
    }

    #[test]
    fn a_backend_variable_replaces_the_login_shell_s() {
        let env = login_launch_env(
            Some(&pairs(&[("PATH", "/login"), ("A", "login")])),
            pairs(&[("path", "/backend")]),
        );
        assert_eq!(value(&env, "PATH"), ["/backend"]);
        assert_eq!(value(&env, "A"), ["login"]);
    }

    #[test]
    fn without_a_login_shell_a_launch_carries_only_its_own_variables() {
        let extra = pairs(&[("FLOTI_LAUNCH_DIR", "its own"), ("PWD", "kept")]);
        assert_eq!(login_launch_env(None, extra.clone()), extra);
    }

    #[test]
    fn a_backend_variable_replaces_one_the_host_had() {
        let env = session_env(pairs(&[("Path", "/a")]), pairs(&[("PATH", "/b")]));
        assert_eq!(value(&env, "PATH"), ["/b"]);
    }
}
