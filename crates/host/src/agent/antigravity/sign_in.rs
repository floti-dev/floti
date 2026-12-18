//! Whether Antigravity is signed in, as its own `agy login --status` says,
//! and whether its first-run setup is finished.
//!
//! agy keeps its sign-in in the OS's credential store and, once its Shared
//! Server has run, in `antigravity-oauth-token` in its state root. Floti
//! opens neither: it asks agy. As measured on 1.6.0:
//!
//! - exit 0 (`Signed in as <account> (Google OAuth).`) is signed in. The
//!   account is never kept, logged or passed on.
//! - exit 1 saying it `could not verify saved credentials` (offline, in
//!   0.17 s) is Unknown: agy cannot tell either.
//! - exit 1 saying it is `not signed in` is signed out. That is also agy's
//!   answer on a host reached over SSH (`SSH_CONNECTION` set), where it
//!   cannot use the OS's sign-in.
//! - anything else is Unknown.
//!
//! Onboarding is agy's own state, not a setting: on a fresh state root its
//! TUI opens on a colour-scheme screen, writes no report and waits there.
//! So a state root without the record of its finished onboarding
//! (`cache/onboarding.json`) is not ready to run unattended
//! ([`onboarding_finished`]).

use std::path::Path;

use floti_protocol::Knowable;

use crate::agent::SignIn;
use crate::agent::ask::Answer;

/// What a person runs to sign agy in.
pub const SIGN_IN_COMMAND: &str = "agy login";

/// The sentence for "no": what to run to sign in.
pub const NOT_SIGNED_IN: &str = "Antigravity is not signed in. Run agy login in a terminal.";

/// What a person runs once to finish agy's own first-run setup.
pub const SETUP_COMMAND: &str = "agy";

/// Where agy records its finished onboarding, under its state root.
pub const ONBOARDING_RECORD: [&str; 2] = ["cache", "onboarding.json"];

/// What `agy login --status` answered, or `None` when it did not run or
/// did not answer within its bound.
pub fn from_status(answer: Option<&Answer>) -> SignIn {
    let Some(answer) = answer else {
        return SignIn {
            signed_in: Knowable::Unknown,
            signal: "agy login --status did not answer".to_owned(),
        };
    };
    if answer.succeeded {
        return SignIn {
            signed_in: Knowable::Known(true),
            signal: "agy login --status says it is signed in".to_owned(),
        };
    }
    let said = format!("{}\n{}", answer.stdout, answer.stderr).to_lowercase();
    match answer.code {
        Some(1) if said.contains("could not verify saved credentials") => SignIn {
            signed_in: Knowable::Unknown,
            signal: "agy login --status could not verify its saved credentials, as when this computer is offline".to_owned(),
        },
        Some(1) if said.contains("not signed in") => SignIn {
            signed_in: Knowable::Known(false),
            signal: NOT_SIGNED_IN.to_owned(),
        },
        _ => SignIn {
            signed_in: Knowable::Unknown,
            signal: "agy login --status answered with nothing Floti reads".to_owned(),
        },
    }
}

/// Whether agy's onboarding is finished in the state root `state_dir`: its
/// record is there, and does not say both kinds of onboarding are still
/// to do. A record Floti cannot read as one does not hold a launch up.
pub fn onboarding_finished(state_dir: &Path) -> bool {
    let record = ONBOARDING_RECORD
        .iter()
        .fold(state_dir.to_path_buf(), |path, part| path.join(part));
    let Ok(text) = std::fs::read(&record) else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&text) else {
        return true;
    };
    let done = |key: &str| value.get(key).and_then(serde_json::Value::as_bool);
    !matches!(
        (
            done("onboardingComplete"),
            done("consumerOnboardingComplete")
        ),
        (Some(false), Some(false) | None) | (None, Some(false))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answered(succeeded: bool, code: i32, stdout: &str, stderr: &str) -> SignIn {
        from_status(Some(&Answer {
            succeeded,
            code: Some(code),
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
        }))
    }

    #[test]
    fn exit_0_is_signed_in_and_the_account_is_never_kept() {
        let yes = answered(
            true,
            0,
            "Signed in as someone@example.com (Google OAuth).\n",
            "",
        );
        assert_eq!(yes.signed_in, Knowable::Known(true));
        assert!(!yes.signal.contains("example.com"), "{}", yes.signal);
    }

    #[test]
    fn exit_1_asking_to_sign_in_is_signed_out_over_ssh_too() {
        let no = answered(
            false,
            1,
            "",
            "Error: not signed in; run 'agy.exe login' to sign in\n",
        );
        assert_eq!(no.signed_in, Knowable::Known(false));
        assert_eq!(no.signal, NOT_SIGNED_IN);
    }

    #[test]
    fn exit_1_that_could_not_verify_credentials_offline_is_unknown() {
        let offline = answered(
            false,
            1,
            "",
            "Error: could not verify saved credentials: Post \"https://oauth2.googleapis.com/token\": proxyconnect tcp: refused\n",
        );
        assert_eq!(offline.signed_in, Knowable::Unknown);
        assert!(offline.signal.contains("offline"), "{}", offline.signal);
        assert!(!offline.signal.contains("googleapis"), "{}", offline.signal);
    }

    #[test]
    fn anything_else_is_unknown_and_never_echoed() {
        for (code, said) in [
            (2, "Error: not signed in"),
            (1, "panic: secret-7781"),
            (3, "something else"),
        ] {
            let odd = answered(false, code, said, "");
            assert_eq!(odd.signed_in, Knowable::Unknown, "{code} {said}");
            assert!(!odd.signal.contains("secret-7781"));
        }
        assert_eq!(from_status(None).signed_in, Knowable::Unknown);
    }

    #[test]
    fn onboarding_is_finished_only_where_its_record_says_so() {
        let dirs = crate::testkit::TestDirs::new();
        let state = dirs.folder("agy state");
        assert!(!onboarding_finished(&state), "no record");
        let cache = state.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let write = |text: &str| std::fs::write(cache.join("onboarding.json"), text).unwrap();
        write(r#"{"onboardingComplete":true,"consumerOnboardingComplete":true}"#);
        assert!(onboarding_finished(&state));
        write(r#"{"consumerOnboardingComplete":true}"#);
        assert!(onboarding_finished(&state));
        write(r#"{"onboardingComplete":false,"consumerOnboardingComplete":false}"#);
        assert!(!onboarding_finished(&state), "both still to do");
        write(r#"{"onboardingComplete":false}"#);
        assert!(!onboarding_finished(&state));
        write("not json");
        assert!(onboarding_finished(&state), "unreadable holds nothing up");
    }
}
