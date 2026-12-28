//! What Claude Code counts a conversation's context against. Its records do
//! not say, so it is worked out here, as its own status line does:
//!
//! - From [`COUNTS_COMPACTION_SINCE`] on, the size it compacts at, or the
//!   model's whole window with auto-compact off; before, always the window
//!   (code.claude.com/docs/en/statusline, "Context window fields").
//! - The window is the one Claude Code told `floti hook` for this model, else
//!   the one the model is known to have (docs/en/model-config, "Extended
//!   context").
//! - The size it compacts at is, highest first, `CLAUDE_CODE_AUTO_COMPACT_WINDOW`,
//!   the `--autocompact` flag, and the first settings file that sets one, a
//!   model's own before the one for every model; else `auto`, and never more
//!   than the window (docs/en/model-config, "Set the auto-compact window" and
//!   "Default auto-compact thresholds").
//!
//! Claude Code raises the size by itself for a conversation that starts out
//! too full for it, and says so nowhere: one that holds more than its size has
//! no size here.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::agent::launch_folder::ContextTold;

const LONG: u64 = 1_000_000;
const SHORT: u64 = 200_000;
/// What `auto` is on a model whose own window is [`LONG`].
const AUTO: u64 = 400_000;
/// The least a size can be set to.
const LEAST: u64 = 100_000;
/// The first Claude Code whose status line counts against the size it
/// compacts at.
const COUNTS_COMPACTION_SINCE: [u32; 3] = [2, 1, 336];

const SIZE_VAR: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";
const SHARE_VAR: &str = "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE";
const NO_AUTO_VAR: &str = "DISABLE_AUTO_COMPACT";
const NO_COMPACT_VAR: &str = "DISABLE_COMPACT";
const NO_LONG_VAR: &str = "CLAUDE_CODE_DISABLE_1M_CONTEXT";

/// The variables of Claude Code's own environment the size depends on
/// (docs/en/env-vars).
const VARS: [&str; 5] = [
    SIZE_VAR,
    SHARE_VAR,
    NO_AUTO_VAR,
    NO_COMPACT_VAR,
    NO_LONG_VAR,
];

/// What an event of Claude Code's, `event`, and the environment it ran the
/// hook in say of the context. A subagent's says nothing of the session's.
pub(super) fn told_by(event: &Value, env: &dyn Fn(&str) -> Option<String>) -> Option<ContextTold> {
    if event.get("agent_id").is_some_and(|id| !id.is_null()) {
        return None;
    }
    let window = event
        .get("context_window")
        .and_then(|told| told.get("context_window_size")?.as_u64());
    let model = event.get("model").and_then(Value::as_str);
    Some(ContextTold {
        window: model
            .zip(window)
            .map(|(model, size)| (model.to_owned(), size)),
        env: VARS
            .into_iter()
            .filter_map(|name| Some((name.to_owned(), env(name)?)))
            .collect::<BTreeMap<_, _>>(),
    })
}

/// Where the size is read from.
pub(super) struct Sources<'a> {
    /// What the session's hook was told, where it has run.
    pub told: Option<&'a ContextTold>,
    /// The environment the session was started in, for one whose hook has not.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    pub argv: &'a [String],
    /// The settings files, the one that decides first.
    pub settings: &'a [Value],
}

impl Sources<'_> {
    fn var(&self, name: &str) -> Option<String> {
        let value = match self.told {
            Some(told) => told.env.get(name).cloned(),
            // A settings file's variable replaces the one it was started with.
            None => self
                .settings
                .iter()
                .find_map(|file| file.get("env")?.get(name)?.as_str().map(str::to_owned))
                .or_else(|| (self.env)(name)),
        };
        value.filter(|value| !value.trim().is_empty())
    }

    fn is_on(&self, name: &str) -> bool {
        self.var(name).is_some_and(|value| {
            ["1", "true", "yes", "on"].contains(&value.trim().to_ascii_lowercase().as_str())
        })
    }

    fn window(&self, model: &str, known: Option<u64>) -> Option<u64> {
        let told = self.told.and_then(|told| told.window.as_ref());
        if let Some((_, size)) = told.filter(|(told, _)| same_model(told, model)) {
            return Some(*size);
        }
        let held_short = self.is_on(NO_LONG_VAR);
        known.map(|size| if held_short { size.min(SHORT) } else { size })
    }

    fn compacts_by_itself(&self) -> bool {
        let set = self
            .settings
            .iter()
            .find_map(|file| file.get("autoCompactEnabled")?.as_bool());
        set != Some(false) && !self.is_on(NO_AUTO_VAR) && !self.is_on(NO_COMPACT_VAR)
    }

    fn chosen(&self, model: &str) -> Option<Size> {
        self.var(SIZE_VAR)
            .and_then(|text| tokens(&text))
            .map(|size| Size::Tokens(size.max(LEAST)))
            .or_else(|| flag(self.argv))
            .or_else(|| self.settings.iter().find_map(|file| set_in(file, model)))
    }
}

/// A size as it is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Size {
    Auto,
    Tokens(u64),
}

/// What Claude Code of `version` counts `model`'s context against, whose
/// window is `known` where the model tells it, or `None` where it cannot be
/// told.
pub(super) fn counted_against(
    model: &str,
    known: Option<u64>,
    version: Option<&str>,
    from: &Sources<'_>,
) -> Option<u64> {
    let window = from.window(model, known)?;
    let before = version
        .and_then(numbers)
        .is_some_and(|version| version < COUNTS_COMPACTION_SINCE);
    if before || !from.compacts_by_itself() {
        return Some(window);
    }
    let size = match from.chosen(model) {
        Some(Size::Tokens(size)) => size,
        // A share of its own makes the default the whole window.
        Some(Size::Auto) | None if is_long(model) && from.var(SHARE_VAR).is_none() => AUTO,
        Some(Size::Auto) | None => window,
    };
    Some(size.min(window))
}

/// The size one settings file sets for `model`.
fn set_in(file: &Value, model: &str) -> Option<Size> {
    let size = |of: &Value| {
        let value = of.get("autoCompactWindow")?;
        if value.as_str() == Some("auto") {
            return Some(Size::Auto);
        }
        value
            .as_u64()
            .filter(|size| *size >= LEAST)
            .map(Size::Tokens)
    };
    let own = file
        .get("modelSettings")
        .and_then(Value::as_object)
        .and_then(|models| {
            models.get(model).and_then(size).or_else(|| {
                models
                    .iter()
                    .filter(|(name, _)| same_model(name, model))
                    .find_map(|(_, of)| size(of))
            })
        });
    own.or_else(|| size(file))
}

/// The size the arguments `argv` give, which end where the prompt begins.
fn flag(argv: &[String]) -> Option<Size> {
    const FLAG: &str = "--autocompact";
    let mut args = argv.iter().take_while(|arg| *arg != "--");
    let value = loop {
        let arg = args.next()?;
        if arg == FLAG {
            break args.next()?.as_str();
        }
        if let Some(value) = arg.strip_prefix(FLAG).and_then(|it| it.strip_prefix('=')) {
            break value;
        }
    };
    if value.eq_ignore_ascii_case("auto") {
        return Some(Size::Auto);
    }
    // A bare number this small is in thousands here, unlike the variable's.
    let size = match value.parse::<u64>() {
        Ok(thousands @ 100..=1000) => thousands * 1000,
        _ => tokens(value)?,
    };
    (size >= LEAST).then_some(Size::Tokens(size))
}

/// `text` as a count of tokens: a number, or one of thousands (`500k`) or
/// millions (`1M`).
fn tokens(text: &str) -> Option<u64> {
    let text = text.trim();
    let (number, unit) = match text.char_indices().next_back()? {
        (at, 'k' | 'K') => (&text[..at], 1e3),
        (at, 'm' | 'M') => (&text[..at], 1e6),
        _ => (text, 1.0),
    };
    let count = number.parse::<f64>().ok()? * unit;
    (count.is_finite() && count >= 1.0).then_some(count as u64)
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .map(str::parse::<u32>);
    let mut next = || parts.next()?.ok();
    Some([next()?, next()?, next()?])
}

/// A Claude model by its family and version, whoever serves it and whatever
/// its date.
fn identity(model: &str) -> Option<(String, u32, u32)> {
    // Another provider puts its own name before it.
    let model = model.to_ascii_lowercase();
    let (_, id) = model.split_once("claude-")?;
    let mut parts = id.split(['-', '@', ':', '[']);
    let family = parts.next()?;
    let major = parts.next()?.parse().ok()?;
    // A longer number is the model's date.
    let minor = parts
        .next()
        .filter(|part| part.len() <= 2)
        .and_then(|part| part.parse().ok())
        .unwrap_or(0);
    Some((family.to_owned(), major, minor))
}

fn same_model(a: &str, b: &str) -> bool {
    match (identity(a), identity(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a.eq_ignore_ascii_case(b),
    }
}

/// Whether `model`'s own window is [`LONG`], with nothing asked for.
fn is_long(model: &str) -> bool {
    identity(model).is_some_and(|(family, major, minor)| match family.as_str() {
        "fable" | "mythos" => true,
        "opus" => (major, minor) >= (4, 7),
        "sonnet" => major >= 5,
        "haiku" => (major, minor) >= (5, 5),
        _ => false,
    })
}

/// The window of `model`, by the id an answer records and the one that was
/// `asked` for, or `None` where they do not tell it: Opus 4.6 and Sonnet 4.6
/// have either of two.
pub(super) fn window_of(model: &str, asked: Option<&str>) -> Option<u64> {
    let long = |id: &str| id.to_ascii_lowercase().ends_with("[1m]");
    if long(model) || asked.is_some_and(long) || is_long(model) {
        return Some(LONG);
    }
    match identity(model)? {
        (family, 4, 5) if family == "opus" || family == "haiku" => Some(SHORT),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const OPUS: &str = "claude-opus-5-6";
    const NOW: Option<&str> = Some("2.1.358");

    #[derive(Default)]
    struct Given {
        told: Option<ContextTold>,
        env: Vec<(&'static str, &'static str)>,
        argv: Vec<&'static str>,
        settings: Vec<Value>,
    }

    impl Given {
        fn size_of(&self, model: &str, version: Option<&str>) -> Option<u64> {
            let env = |name: &str| {
                let found = self.env.iter().find(|(key, _)| *key == name);
                found.map(|(_, value)| (*value).to_owned())
            };
            let argv: Vec<String> = self.argv.iter().map(|arg| (*arg).to_owned()).collect();
            let from = Sources {
                told: self.told.as_ref(),
                env: &env,
                argv: &argv,
                settings: &self.settings,
            };
            counted_against(model, window_of(model, None), version, &from)
        }

        fn size(&self) -> Option<u64> {
            self.size_of(OPUS, NOW)
        }
    }

    fn told(window: Option<(&str, u64)>, env: &[(&str, &str)]) -> Option<ContextTold> {
        let owned = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        Some(ContextTold {
            window: window.map(|(model, size)| (model.to_owned(), size)),
            env: env.iter().map(owned).collect(),
        })
    }

    #[test]
    fn with_nothing_set_a_long_model_counts_against_auto_and_a_short_one_its_window() {
        let given = Given::default();
        assert_eq!(given.size(), Some(400_000));
        assert_eq!(given.size_of(OPUS, None), Some(400_000));
        assert_eq!(
            given.size_of(OPUS, Some("2.1.335 (Claude Code)")),
            Some(LONG)
        );
        assert_eq!(given.size_of("claude-haiku-4-5", NOW), Some(SHORT));
        assert_eq!(given.size_of("claude-opus-4-6[1m]", NOW), Some(LONG));
        assert_eq!(given.size_of("claude-opus-4-6", NOW), None);
        assert_eq!(given.size_of("my-gateway", NOW), None);
    }

    #[test]
    fn each_place_a_size_is_set_in_comes_before_the_ones_after_it() {
        let own = |size: Value| json!({ "modelSettings": { OPUS: { "autoCompactWindow": size } } });
        let every = |size: u64| json!({ "autoCompactWindow": size });
        let mut both = own(json!(700_000));
        both["autoCompactWindow"] = json!(600_000);
        let mut given = Given {
            env: vec![(SIZE_VAR, "900k")],
            argv: vec!["-n", "x", "--autocompact", "800"],
            settings: vec![both, every(500_000), own(json!(450_000))],
            ..Given::default()
        };
        assert_eq!(given.size(), Some(900_000));
        given.env = vec![(SIZE_VAR, "plenty")];
        assert_eq!(given.size(), Some(800_000), "a variable it cannot use");
        given.argv = vec!["--", "--autocompact", "800"];
        assert_eq!(given.size(), Some(700_000), "a prompt is no flag");
        assert_eq!(given.size_of("claude-fable-5-2", NOW), Some(600_000));
        given.settings.remove(0);
        assert_eq!(given.size(), Some(500_000), "the file before, not its kind");
        given.settings.remove(0);
        assert_eq!(given.size(), Some(450_000));
        assert_eq!(given.size_of("claude-fable-5-2", NOW), Some(400_000));

        given.settings = vec![own(json!("auto")), every(500_000)];
        assert_eq!(given.size(), Some(400_000), "auto is a choice too");
        given.settings = vec![own(json!(50_000)), every(500_000)];
        assert_eq!(given.size(), Some(500_000), "one too small is none");
        given.argv = vec!["--autocompact=auto"];
        assert_eq!(given.size(), Some(400_000));
    }

    #[test]
    fn a_size_is_read_as_each_place_writes_it_and_never_passes_the_window() {
        for (text, size) in [("200000", 200_000), ("200", LEAST), ("1M", LONG)] {
            let given = Given {
                env: vec![(SIZE_VAR, text)],
                ..Given::default()
            };
            assert_eq!(given.size(), Some(size), "{text}");
            let short = given.size_of("claude-haiku-4-5", NOW);
            assert_eq!(short, Some(size.min(SHORT)), "{text}");
        }
        for (text, size) in [("200", 200_000), ("0.5M", 500_000), ("50k", AUTO)] {
            let given = Given {
                argv: vec!["--autocompact", text],
                ..Given::default()
            };
            assert_eq!(given.size(), Some(size), "{text}");
        }
    }

    #[test]
    fn with_auto_compact_off_it_is_the_whole_window() {
        let off = || json!({ "autoCompactEnabled": false, "autoCompactWindow": 500_000 });
        let on = json!({ "autoCompactEnabled": true });
        let settings = |settings| Given {
            settings,
            ..Given::default()
        };
        assert_eq!(settings(vec![off()]).size(), Some(LONG));
        assert_eq!(settings(vec![on, off()]).size(), Some(500_000));
        for name in [NO_AUTO_VAR, NO_COMPACT_VAR, SHARE_VAR] {
            let given = Given {
                env: vec![(name, "1")],
                ..Given::default()
            };
            assert_eq!(given.size(), Some(LONG), "{name}");
        }
        let short = Given {
            env: vec![(NO_LONG_VAR, "1")],
            ..Given::default()
        };
        assert_eq!(short.size(), Some(SHORT));
    }

    #[test]
    fn what_claude_code_told_the_hook_comes_before_what_is_known_and_what_it_was_started_with() {
        let mut given = Given {
            told: told(Some(("claude-opus-4-6", 200_000)), &[(SIZE_VAR, "150000")]),
            env: vec![(SIZE_VAR, "900000")],
            settings: vec![json!({ "env": { SIZE_VAR: "800000" } })],
            ..Given::default()
        };
        assert_eq!(given.size_of("claude-opus-4-6", NOW), Some(150_000));
        assert_eq!(given.size(), Some(150_000), "another model's window");
        given.told = told(Some(("claude-opus-4-6[1m]", LONG)), &[]);
        assert_eq!(given.size_of("claude-opus-4-6", NOW), Some(LONG));
        assert_eq!(given.size(), Some(400_000));
        given.told = None;
        assert_eq!(given.size(), Some(800_000));
        given.settings.clear();
        assert_eq!(given.size(), Some(900_000));
    }

    #[test]
    fn an_event_tells_the_window_and_the_variables_but_not_a_subagents() {
        let env = |name: &str| (name == SIZE_VAR).then(|| "200k".to_owned());
        let mut event = json!({
            "hook_event_name": "Stop", "agent_type": "lead", "model": OPUS,
            "context_window": { "context_window_size": LONG },
        });
        let at = [(SIZE_VAR, "200k")];
        assert_eq!(told_by(&event, &env), told(Some((OPUS, LONG)), &at));
        event["agent_id"] = json!("a1");
        assert_eq!(told_by(&event, &env), None);
        let older = json!({ "hook_event_name": "Stop" });
        assert_eq!(told_by(&older, &env), told(None, &at));
    }

    #[test]
    fn a_window_is_told_only_for_a_model_known_to_have_one_size() {
        for (model, asked, window) in [
            ("claude-opus-5-6", None, Some(LONG)),
            ("claude-opus-5", None, Some(LONG)),
            ("claude-opus-4-7", None, Some(LONG)),
            ("claude-sonnet-5-20260601", None, Some(LONG)),
            ("claude-fable-5-2", None, Some(LONG)),
            ("claude-haiku-5-5", None, Some(LONG)),
            (
                "us.anthropic.claude-haiku-4-5-20251001-v1:0",
                None,
                Some(SHORT),
            ),
            ("claude-opus-4-5@20251101", None, Some(SHORT)),
            ("claude-opus-4-6", None, None),
            ("claude-opus-4-6", Some("claude-opus-4-6[1m]"), Some(LONG)),
            ("claude-sonnet-4-6[1M]", None, Some(LONG)),
            ("claude-sonnet-4-5-20250929", None, None),
            ("claude-opus-4-20250514", None, None),
            ("claude-next", None, None),
            ("my-gateway", Some("my-gateway"), None),
        ] {
            assert_eq!(window_of(model, asked), window, "{model} {asked:?}");
        }
    }
}
