//! Whether Claude Code is signed in, judged only from artefacts existing.
//!
//! Three signals, in order: one of [`SIGN_IN_VARS`] is set in the host's
//! environment (whether, never its value), which signs Claude Code in with a
//! key or token, or sends it to a cloud provider with its own sign-in;
//! `.credentials.json` exists and is not empty, judged from its metadata and
//! never opened; `.claude.json` records a completed onboarding with a user
//! id, which a login kept in a keychain still leaves behind. "No" only when
//! none of them is there: it decides which backend a child or a launch that
//! names none runs on. A config folder that cannot be read is Unknown, never
//! "no".

use std::path::{Path, PathBuf};

use floti_protocol::Knowable;
use serde_json::Value;

use crate::agent::SignIn;
use crate::platform::folders::UserEnv;

/// The sentence for "no": what to run to sign in.
pub const NOT_SIGNED_IN: &str =
    "Claude Code is not signed in. Run claude in a terminal and sign in.";

/// The file Claude Code keeps its own state in: `.claude.json` inside the
/// config folder when it is there, otherwise beside it, where the CLI keeps
/// it for the default `~/.claude`.
fn claude_config_file(config_dir: &Path) -> PathBuf {
    let inside = config_dir.join(".claude.json");
    if inside.exists() {
        return inside;
    }
    match config_dir.parent() {
        Some(parent) => parent.join(".claude.json"),
        None => inside,
    }
}

/// The variables that sign Claude Code in, or hand its sign-in to a cloud
/// provider, without any file of its own: an API key, an auth token, an OAuth
/// token, Bedrock and Vertex.
pub const SIGN_IN_VARS: [&str; 5] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
];

/// The first of [`SIGN_IN_VARS`] set in `env`, by name. Only whether each is
/// set is asked; no value is read or kept.
pub(super) fn sign_in_var(env: &UserEnv) -> Option<&'static str> {
    SIGN_IN_VARS
        .into_iter()
        .find(|name| env.var(name).is_some())
}

pub(super) fn signed_in(config_dir: &Path, sign_in_var: Option<&str>) -> SignIn {
    let yes = |signal: &str| SignIn {
        signed_in: Knowable::Known(true),
        signal: signal.to_owned(),
    };
    let no = || SignIn {
        signed_in: Knowable::Known(false),
        signal: NOT_SIGNED_IN.to_owned(),
    };
    if let Some(name) = sign_in_var {
        return yes(&format!("{name} is set"));
    }
    match std::fs::read_dir(config_dir) {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return no(),
        Err(err) => {
            return SignIn {
                signed_in: Knowable::Unknown,
                signal: format!("{} could not be read: {err}", config_dir.display()),
            };
        }
    }
    let credentials = config_dir.join(".credentials.json");
    if std::fs::metadata(&credentials).is_ok_and(|meta| meta.is_file() && meta.len() > 0) {
        return yes(".credentials.json is present");
    }
    if onboarding_recorded(&claude_config_file(config_dir)) {
        return yes(".claude.json records a completed sign-in");
    }
    no()
}

fn onboarding_recorded(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    let Ok(root) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    root.get("hasCompletedOnboarding").and_then(Value::as_bool) == Some(true)
        && root.get("userID").is_some_and(Value::is_string)
}
