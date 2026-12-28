//! How large a Claude model's context window is in Claude Code, which its
//! records do not say (code.claude.com/docs/en/model-config, "Extended
//! context").

const LONG: u64 = 1_000_000;
const SHORT: u64 = 200_000;

/// The window of `model`, by the id an answer records and the one that was
/// `asked` for, or `None` where they do not tell it: Opus 4.6 and Sonnet 4.6
/// have either of two.
pub(super) fn window_of(model: &str, asked: Option<&str>) -> Option<u64> {
    let long = |id: &str| id.to_ascii_lowercase().ends_with("[1m]");
    if long(model) || asked.is_some_and(long) {
        return Some(LONG);
    }
    // Another provider puts its own name before it.
    let (_, id) = model.split_once("claude-")?;
    let mut parts = id.split(['-', '@', ':']);
    let family = parts.next()?;
    let major: u32 = parts.next()?.parse().ok()?;
    // A longer number is the model's date.
    let minor: u32 = parts
        .next()
        .filter(|part| part.len() <= 2)
        .and_then(|part| part.parse().ok())
        .unwrap_or(0);
    match (family, (major, minor)) {
        ("fable" | "mythos", _) => Some(LONG),
        ("opus", version) if version >= (4, 7) => Some(LONG),
        ("sonnet", version) if version >= (5, 0) => Some(LONG),
        ("haiku", version) if version >= (5, 5) => Some(LONG),
        ("opus" | "haiku", (4, 5)) => Some(SHORT),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
