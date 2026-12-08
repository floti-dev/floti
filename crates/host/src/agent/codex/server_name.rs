//! A Floti tool family's name as Codex's config key, and back.
//!
//! A family's name is `[a-z0-9-]` (`floti-browser`, `floti-plugin-trackr`).
//! Codex names an MCP tool `mcp__<key>__<tool>`, where a `-` in the key would
//! read as part of a word in some of its own spellings, so the key keeps the
//! name with each `-` as `_` (`floti_browser`). Only a key starting with
//! `floti_` is read back as a family's; any other server is the user's own
//! and keeps its name.

/// The key Codex's config holds the family `floti_name` under.
pub fn codex(floti_name: &str) -> String {
    floti_name.replace('-', "_")
}

/// The name of the server whose key is `codex_key`: a Floti family's for a
/// key starting with `floti_`, else the key as it is.
pub fn floti(codex_key: &str) -> String {
    if codex_key.starts_with("floti_") {
        codex_key.replace('_', "-")
    } else {
        codex_key.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_familys_name_goes_there_and_back() {
        for name in ["floti-browser", "floti-agents", "floti-plugin-trackr"] {
            assert_eq!(floti(&codex(name)), name);
        }
        assert_eq!(codex("floti-plugin-trackr"), "floti_plugin_trackr");
    }

    #[test]
    fn a_users_own_server_keeps_its_name() {
        assert_eq!(floti("node_repl"), "node_repl");
    }
}
