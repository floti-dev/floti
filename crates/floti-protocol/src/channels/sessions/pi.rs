//! What a launch of Pi is given beside its model: a profile's and a role's
//! Pi options.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Options of Pi's own for one launch, kept in a profile or a role (protocol
/// 4.40). They go with the launch alone and change none of Pi's settings;
/// another backend's launch takes none of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct PiOptions {
    /// Extensions and packages loaded beside the user's own, each as Pi's
    /// `-e` takes it: a path on the host, or an `npm:` or `git:` spec.
    pub extensions: Vec<String>,
    /// Tools turned on (`+name`) or off (`-name`), as Pi's `--tools` takes
    /// them; any other tool stays as Pi has it. A name without a sign is
    /// refused: Pi reads a plain list as the only tools there are.
    pub tools: Vec<String>,
    /// The models Pi cycles through, in order, as its `--models` takes them:
    /// a model's id or a pattern. Empty leaves them to Pi's own settings.
    pub models: Vec<String>,
}

impl PiOptions {
    /// Whether they give nothing.
    pub fn is_empty(&self) -> bool {
        self.extensions.is_empty() && self.tools.is_empty() && self.models.is_empty()
    }

    /// The same options trimmed, without blanks or repeats. A tool named
    /// twice is as it was named last, and models written as one list with
    /// commas are each their own.
    #[must_use]
    pub fn cleaned(&self) -> Self {
        let mut tools: Vec<String> = Vec::new();
        for tool in kept(self.tools.iter().map(String::as_str)) {
            tools.retain(|earlier| tool_name(earlier) != tool_name(&tool));
            tools.push(tool);
        }
        Self {
            extensions: kept(self.extensions.iter().map(String::as_str)),
            tools,
            models: kept(self.models.iter().flat_map(|model| model.split(','))),
        }
    }

    /// [`Self::cleaned`], or `None` where that gives nothing.
    #[must_use]
    pub fn given(&self) -> Option<Self> {
        Some(self.cleaned()).filter(|options| !options.is_empty())
    }

    /// Why one of the tools is not a tool turned on or off, as a sentence
    /// fragment, or `None` when each is.
    pub fn tools_problem(&self) -> Option<String> {
        self.tools
            .iter()
            .map(|tool| tool.trim())
            .find(|tool| !tool.is_empty() && !is_tool_choice(tool))
            .map(|tool| {
                format!(
                    "the Pi tool {tool} must be one tool's exact name after + for on or - for off"
                )
            })
    }

    /// What a launch with a profile's options (these) and a role's gets: the
    /// extensions of both, the role's word on a tool both name, and the
    /// role's models where it has any.
    #[must_use]
    pub fn joined(&self, role: &Self) -> Self {
        let both = |ours: &[String], theirs: &[String]| [ours, theirs].concat();
        let models = if role.models.is_empty() {
            &self.models
        } else {
            &role.models
        };
        Self {
            extensions: both(&self.extensions, &role.extensions),
            tools: both(&self.tools, &role.tools),
            models: models.clone(),
        }
        .cleaned()
    }
}

/// Whether `tool` turns one tool on or off: a sign, then its exact name. Pi
/// does not start with a pattern after a sign.
pub fn is_tool_choice(tool: &str) -> bool {
    tool.strip_prefix(['+', '-']).is_some_and(|name| {
        !name.is_empty()
            && !name.starts_with(['+', '-'])
            && !name.contains(|c: char| {
                matches!(c, ',' | '*' | '?') || c.is_whitespace() || c.is_control()
            })
    })
}

/// A tool's name without its sign.
fn tool_name(tool: &str) -> &str {
    tool.strip_prefix(['+', '-']).unwrap_or(tool)
}

/// `items` trimmed, in order, without blanks or repeats.
fn kept<'a>(items: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items.map(str::trim).filter(|item| !item.is_empty()) {
        if !out.iter().any(|seen| seen == item) {
            out.push(item.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(extensions: &[&str], tools: &[&str], models: &[&str]) -> PiOptions {
        let owned = |list: &[&str]| list.iter().map(|&item| item.to_owned()).collect();
        PiOptions {
            extensions: owned(extensions),
            tools: owned(tools),
            models: owned(models),
        }
    }

    #[test]
    fn options_are_kept_trimmed_and_once_and_a_tool_as_it_was_named_last() {
        assert_eq!(
            options(
                &[" npm:pi-notes ", "", "C:/my ext/a, b.ts", "npm:pi-notes"],
                &["+grep", " -bash", "+bash", " "],
                &["openai/gpt, anthropic/*:high", "openai/gpt"],
            )
            .cleaned(),
            options(
                &["npm:pi-notes", "C:/my ext/a, b.ts"],
                &["+grep", "+bash"],
                &["openai/gpt", "anthropic/*:high"],
            )
        );
        assert_eq!(options(&[" "], &[""], &[","]).given(), None);
    }

    #[test]
    fn a_tool_is_one_name_after_a_sign() {
        assert_eq!(
            options(&[], &["+grep", "-bash", ""], &[]).tools_problem(),
            None
        );
        for bad in [
            "bash",
            "+",
            "-",
            "+a,b",
            "- bash",
            "--bash",
            "+mcp__docs__*",
        ] {
            let problem = options(&[], &["+grep", bad], &[]).tools_problem();
            assert!(problem.is_some_and(|text| text.contains(bad)), "{bad}");
        }
    }

    #[test]
    fn a_roles_tools_win_its_extensions_add_up_and_its_models_replace_the_profiles() {
        let profile = options(&["npm:a", "npm:b"], &["+grep", "-bash"], &["one"]);
        let role = options(&["npm:b", "npm:c"], &["+bash"], &["two", "three"]);
        assert_eq!(
            profile.joined(&role),
            options(
                &["npm:a", "npm:b", "npm:c"],
                &["+grep", "+bash"],
                &["two", "three"]
            )
        );
        assert_eq!(profile.joined(&PiOptions::default()), profile);
        assert_eq!(PiOptions::default().joined(&role), role);
    }
}
