//! The launch folder's `rules.json`: a launch's rule set, mode and folders,
//! written by the host before the agent starts and read by `floti hook`.
//!
//! ```json
//! {
//!   "version": 1,
//!   "mode": "acceptEdits",
//!   "folders": {
//!     "style": "windows",
//!     "working": "C:\\work\\app",
//!     "additional": [],
//!     "home": "C:\\Users\\someone"
//!   },
//!   "rules": {
//!     "allow": ["read(**)", "command(git status *)"],
//!     "ask": [],
//!     "deny": ["read(~/.ssh/**)"]
//!   }
//! }
//! ```
//!
//! Rules are written in Floti's grammar; Claude Code's spelling is read too.
//! The mode is the protocol's `PermissionMode`, spelled as on the wire.

use floti_protocol::channels::common::PermissionMode;
use serde::{Deserialize, Serialize};

use super::{Action, Decision, RuleSet, SessionFolders, Verdict, judge};

/// The name of the file in the launch folder.
pub const RULES_FILE: &str = "rules.json";

/// The form's version. A file of another version is refused, never guessed
/// at.
const VERSION: u32 = 1;

/// What a launch's rules are: what `rules.json` holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchRules {
    pub mode: PermissionMode,
    pub folders: SessionFolders,
    pub rules: RuleSet,
}

/// A `rules.json` that does not parse, saying what is wrong and where.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{RULES_FILE} does not parse: {0}")]
pub struct LaunchRulesError(String);

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Form {
    version: u32,
    mode: PermissionMode,
    folders: SessionFolders,
    rules: RuleSet,
}

impl LaunchRules {
    /// The `rules.json` text.
    pub fn to_json(&self) -> String {
        let form = Form {
            version: VERSION,
            mode: self.mode,
            folders: self.folders.clone(),
            rules: self.rules.clone(),
        };
        serde_json::to_string_pretty(&form).expect("a rule set serializes")
    }

    /// A launch's rules from `rules.json` text.
    pub fn from_json(text: &str) -> Result<Self, LaunchRulesError> {
        let form: Form =
            serde_json::from_str(text).map_err(|error| LaunchRulesError(error.to_string()))?;
        if form.version != VERSION {
            return Err(LaunchRulesError(format!(
                "it is version {}, and this floti reads version {VERSION}",
                form.version
            )));
        }
        Ok(Self {
            mode: form.mode,
            folders: form.folders,
            rules: form.rules,
        })
    }

    /// What becomes of `action` under these rules: see [`super::decide`].
    pub fn decide(&self, action: &Action) -> Decision {
        self.judge(action).decision
    }

    /// What becomes of `action` under these rules alone, whatever the mode:
    /// what they name is decided as [`Self::decide`] decides it, and what
    /// they do not is [`Decision::Defer`], left to an agent running in the
    /// same mode of its own, as Auto leaves it to the agent's judge.
    pub fn decide_by_rules(&self, action: &Action) -> Decision {
        self.judge_by_rules(action).decision
    }

    /// [`Self::decide`]'s decision with its reason: see [`judge`].
    pub fn judge(&self, action: &Action) -> Verdict {
        judge(&self.rules, self.mode, &self.folders, action)
    }

    /// [`Self::decide_by_rules`]'s decision with its reason: see [`judge`].
    pub fn judge_by_rules(&self, action: &Action) -> Verdict {
        judge(&self.rules, PermissionMode::Auto, &self.folders, action)
    }
}

#[cfg(test)]
mod tests {
    use super::super::PathStyle;
    use super::*;

    fn launch(mode: PermissionMode, style: PathStyle) -> LaunchRules {
        let folders = match style {
            PathStyle::Windows => SessionFolders::new(
                style,
                r"C:\Users\Some One\My App",
                vec![r"D:\Shared Notes".into()],
                r"C:\Users\Some One",
            ),
            PathStyle::Posix => {
                SessionFolders::new(style, "/home/some one/my app", Vec::new(), "/home/some one")
            }
        }
        .unwrap();
        LaunchRules {
            mode,
            folders,
            rules: RuleSet::parse(
                "allow: read(**), Bash(git status:*), mcp__floti-agents__agents_start\n\
                 ask: write(**), web(*)\n\
                 deny: command(rm *), write(.env*), read(~/.ssh/**), command(echo \"a, b\")",
            )
            .unwrap(),
        }
    }

    #[test]
    fn every_mode_and_style_round_trips() {
        for mode in [
            PermissionMode::Plan,
            PermissionMode::Manual,
            PermissionMode::AcceptEdits,
            PermissionMode::DontAsk,
            PermissionMode::BypassPermissions,
            PermissionMode::Auto,
        ] {
            for style in [PathStyle::Windows, PathStyle::Posix] {
                let rules = launch(mode, style);
                let text = rules.to_json();
                assert_eq!(LaunchRules::from_json(&text).unwrap(), rules, "{text}");
            }
        }
    }

    #[test]
    fn the_file_reads_as_its_documentation_shows() {
        let text = r#"{
            "version": 1,
            "mode": "acceptEdits",
            "folders": {
                "style": "windows",
                "working": "C:\\work\\app",
                "home": "C:\\Users\\someone"
            },
            "rules": { "allow": ["read(**)", "Bash(git status:*)"], "deny": ["read(~/.ssh/**)"] }
        }"#;
        let rules = LaunchRules::from_json(text).unwrap();
        assert_eq!(rules.mode, PermissionMode::AcceptEdits);
        assert_eq!(rules.folders.working(), r"C:\work\app");
        assert!(rules.folders.additional().is_empty());
        assert_eq!(
            rules.rules.to_string(),
            "allow: read(**), command(git status *)\ndeny: read(~/.ssh/**)\n"
        );
        let written: serde_json::Value = serde_json::from_str(&rules.to_json()).unwrap();
        assert_eq!(written["mode"], "acceptEdits");
        assert_eq!(written["rules"]["allow"][1], "command(git status *)");
        assert_eq!(written["folders"]["style"], "windows");
    }

    #[test]
    fn a_file_that_does_not_parse_is_refused_saying_what_is_wrong() {
        let good = launch(PermissionMode::Manual, PathStyle::Posix).to_json();
        let refused = |text: &str| LaunchRules::from_json(text).unwrap_err().to_string();
        let with = |from: &str, to: &str| {
            assert!(good.contains(from), "{from} in {good}");
            good.replacen(from, to, 1)
        };
        let error = refused(&with("\"read(**)\"", "\"frobnicate(x)\""));
        assert!(
            error.contains("allow[0]: `frobnicate(x)` is not a rule"),
            "{error}"
        );
        let error = refused(&with("\"web(*)\"", "\"web(http://x/)\""));
        assert!(
            error.contains("ask[1]: `web(http://x/)` is not a rule"),
            "{error}"
        );
        let error = refused(&with("\"manual\"", "\"sometimes\""));
        assert!(error.contains("sometimes"), "{error}");
        let error = refused(&with("\"/home/some one/my app\"", "\"my app\""));
        assert!(
            error.contains("the working folder `my app` is not an absolute POSIX path"),
            "{error}"
        );
        let error = refused(&with("\"version\": 1", "\"version\": 2"));
        assert!(
            error.contains("version 2, and this floti reads version 1"),
            "{error}"
        );
        let error = refused(&with("\"version\": 1", "\"version\": 1, \"extra\": true"));
        assert!(error.contains("extra"), "{error}");
        let error = refused(&with("\"style\": \"posix\"", "\"style\": \"amiga\""));
        assert!(error.contains("amiga"), "{error}");
        assert!(refused("").starts_with("rules.json does not parse"));
        assert!(refused("{}").contains("version"));
        assert!(refused(&good[..good.len() / 2]).starts_with("rules.json does not parse"));
    }
}
