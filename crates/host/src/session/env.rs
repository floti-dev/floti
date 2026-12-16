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
//! - `FLOTI_LAUNCH_DIR` ([`LAUNCH_DIR_ENV`]) names a session's own launch
//!   folder to `floti hook`, and the host sets it for each launch that runs
//!   the hook; one the host inherited, a parent session's, is removed, so a
//!   child never writes its status into its parent's folder.
//! - `FLOTI_DRIVE_OTHER_AGENT` ([`DRIVE_AGENT_ENV`]) asks a host built for
//!   tests to offer a second fake backend, as a `pnpm dev --drive` window's
//!   host does. It is the host's to read and no session's.
//! - The terminal is advertised as what the client renders: `xterm-256color`
//!   with true colour and hyperlinks, and `NO_COLOR` is dropped. Claude Code
//!   resolves colour depth from `COLORTERM` first, and writes OSC 8 links only
//!   for a terminal that says it takes them.
//!
//! On macOS and Linux the host's own environment is first given what the
//! user's login shell adds to it ([`with_login`], read by
//! `platform::login_env`), as a terminal app's new window would have it, so
//! a session started at sign-in finds what `/etc/paths`, Homebrew or a
//! version manager put on `PATH`. Everything above is applied on top of it.
//!
//! Names are compared without regard to case, because Windows treats them
//! that way and a duplicate that differs only in case would reach the program.

use std::ffi::{OsStr, OsString};

/// The variable naming a session's launch folder to `floti hook`: where it
/// reads the launch's rules and writes the session's status.
pub const LAUNCH_DIR_ENV: &str = "FLOTI_LAUNCH_DIR";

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
    "NO_COLOR",
    LAUNCH_DIR_ENV,
    DRIVE_AGENT_ENV,
];

/// Variables removed from every session's environment by their prefix: the
/// agent tools' address and token are a session's own, put there by the host
/// at launch, never a parent's passed on.
pub const STRIPPED_PREFIXES: &[&str] = &["FLOTI_AGENT_"];

/// Variables every session gets, replacing any the host had.
pub const TERMINAL_ENV: &[(&str, &str)] = &[
    ("TERM", "xterm-256color"),
    ("COLORTERM", "truecolor"),
    ("FORCE_HYPERLINK", "1"),
];

/// What a login shell sets about itself, which says nothing about a session:
/// its folder, the one before it, its depth and the last command it ran.
pub const SHELL_OWN_ENV: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_"];

/// `inherited` with each of the `login` shell's variables in place of the
/// one of the same name, and those it added after them, less
/// [`SHELL_OWN_ENV`]. Without `login` it is `inherited` as it is.
pub fn with_login(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
    login: Option<&[(OsString, OsString)]>,
) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = inherited.into_iter().collect();
    let Some(login) = login else {
        return env;
    };
    for (name, value) in login {
        if SHELL_OWN_ENV.iter().any(|own| same_name(name, own)) {
            continue;
        }
        env.retain(|(existing, _)| !same_name(existing, name));
        env.push((name.clone(), value.clone()));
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
            !STRIPPED_ENV
                .iter()
                .any(|stripped| same_name(name, stripped))
                && !has_stripped_prefix(name)
                && !TERMINAL_ENV.iter().any(|(set, _)| same_name(name, set))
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
            ("TERM", "dumb"),
        ]);
        let login = pairs(&[
            ("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"),
            ("HOME", "/Users/someone"),
            ("NVM_DIR", "/Users/someone/.nvm"),
            ("TERM", "dumb"),
            ("CLAUDECODE", "1"),
            ("FLOTI_AGENT_TOKEN", "the shell's"),
            ("PWD", "/Users/someone"),
            ("OLDPWD", "/"),
            ("SHLVL", "2"),
            ("_", "/usr/bin/env"),
        ]);
        let env = session_env(
            with_login(inherited, Some(&login)),
            pairs(&[("FLOTI_AGENT_TOKEN", "its own")]),
        );
        assert_eq!(
            value(&env, "PATH"),
            ["/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"]
        );
        assert_eq!(value(&env, "NVM_DIR"), ["/Users/someone/.nvm"]);
        assert_eq!(value(&env, "HOME"), ["/Users/someone"]);
        assert_eq!(value(&env, "TERM"), ["xterm-256color"]);
        assert_eq!(value(&env, "FLOTI_AGENT_TOKEN"), ["its own"]);
        for gone in ["CLAUDECODE", "PWD", "OLDPWD", "SHLVL", "_"] {
            assert!(value(&env, gone).is_empty(), "{gone} reached the session");
        }
    }

    #[test]
    fn without_a_login_shell_the_host_s_own_environment_is_kept_as_it_is() {
        let inherited = pairs(&[("PATH", "/usr/bin:/bin"), ("PWD", "/somewhere")]);
        assert_eq!(with_login(inherited.clone(), None), inherited);
    }

    #[test]
    fn a_variable_the_host_had_and_the_login_shell_did_not_print_is_kept() {
        let env = with_login(
            pairs(&[("KEPT", "host"), ("path", "/usr/bin")]),
            Some(&pairs(&[("PATH", "/usr/local/bin:/usr/bin")])),
        );
        assert_eq!(value(&env, "KEPT"), ["host"]);
        assert_eq!(value(&env, "PATH"), ["/usr/local/bin:/usr/bin"]);
    }

    #[test]
    fn a_backend_variable_replaces_one_the_host_had() {
        let env = session_env(pairs(&[("Path", "/a")]), pairs(&[("PATH", "/b")]));
        assert_eq!(value(&env, "PATH"), ["/b"]);
    }
}
