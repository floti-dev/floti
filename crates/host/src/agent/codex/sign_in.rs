//! Whether Codex is signed in, as its own `codex login status` says.
//!
//! Codex keeps its sign-in in `auth.json` in its config folder, or in the
//! OS's keyring where its config says so, and its sandbox's own secrets in
//! `.sandbox-secrets`. Floti opens none of them: it asks Codex. The answer's
//! first words are all it reads ("Logged in using ChatGPT", "Not logged
//! in"). The way it signed in is kept only when it is one Floti knows
//! ([`KNOWN_WAYS`]); any other is just "signed in". For a key Codex prints
//! part of it after the way ("Logged in using an API key - sk-…"), so
//! nothing Codex printed past a known way's own words is kept, logged or
//! passed on.

use floti_protocol::Knowable;

use crate::agent::SignIn;

/// What a person runs to sign Codex in.
pub const SIGN_IN_COMMAND: &str = "codex login";

/// The sentence for "no": what to run to sign in.
pub const NOT_SIGNED_IN: &str = "Codex is not signed in. Run codex login in a terminal.";

/// The ways of signing in Floti names, as `codex login status` spells them
/// after "Logged in using ".
pub const KNOWN_WAYS: [&str; 2] = ["ChatGPT", "an API key"];

/// The answer `codex login status` gave: its exit status and everything it
/// printed, or `None` when it would not run.
pub fn from_status(answer: Option<(bool, String)>) -> SignIn {
    let Some((succeeded, printed)) = answer else {
        return SignIn {
            signed_in: Knowable::Unknown,
            signal: "codex login status did not run".to_owned(),
        };
    };
    for line in printed.lines().map(str::trim) {
        if let Some(said) = line.strip_prefix("Logged in using ") {
            let way = KNOWN_WAYS.into_iter().find(|way| {
                said.strip_prefix(way)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            });
            return SignIn {
                signed_in: Knowable::Known(succeeded),
                signal: match (succeeded, way) {
                    (true, Some(way)) => {
                        format!("codex login status says it is logged in using {way}")
                    }
                    (true, None) => "codex login status says it is signed in".to_owned(),
                    (false, _) => "codex login status failed".to_owned(),
                },
            };
        }
        if line.starts_with("Not logged in") {
            return SignIn {
                signed_in: Knowable::Known(false),
                signal: NOT_SIGNED_IN.to_owned(),
            };
        }
    }
    SignIn {
        signed_in: Knowable::Unknown,
        signal: "codex login status answered with nothing Floti reads".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(succeeded: bool, printed: &str) -> SignIn {
        from_status(Some((succeeded, printed.to_owned())))
    }

    #[test]
    fn logged_in_is_signed_in_naming_the_way_and_nothing_after_it() {
        let chatgpt = said(true, "Logged in using ChatGPT\n");
        assert_eq!(chatgpt.signed_in, Knowable::Known(true));
        assert_eq!(
            chatgpt.signal,
            "codex login status says it is logged in using ChatGPT"
        );
        let key = said(true, "Logged in using an API key - sk-proj-***ABCDE\n");
        assert_eq!(key.signed_in, Knowable::Known(true));
        assert!(!key.signal.contains("sk-"), "{}", key.signal);
        assert!(key.signal.ends_with("an API key"), "{}", key.signal);
    }

    #[test]
    fn a_way_floti_does_not_know_is_just_signed_in_with_none_of_its_words() {
        for printed in [
            "Logged in using a token sk-secret-1234
",
            "Logged in using ChatGPTsk-secret
",
            "Logged in using an API keysk-secret
",
        ] {
            let other = said(true, printed);
            assert_eq!(other.signed_in, Knowable::Known(true), "{printed}");
            assert_eq!(
                other.signal, "codex login status says it is signed in",
                "{printed}"
            );
        }
    }

    #[test]
    fn not_logged_in_is_no_with_what_to_run() {
        let no = said(false, "Not logged in\n");
        assert_eq!(no.signed_in, Knowable::Known(false));
        assert_eq!(no.signal, NOT_SIGNED_IN);
    }

    #[test]
    fn anything_else_is_unknown_and_never_echoed() {
        let odd = said(false, "error: something sk-secret went wrong");
        assert_eq!(odd.signed_in, Knowable::Unknown);
        assert!(!odd.signal.contains("sk-secret"));
        assert_eq!(from_status(None).signed_in, Knowable::Unknown);
    }
}
