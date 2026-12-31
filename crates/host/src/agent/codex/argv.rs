//! Codex's command line for one launch, and the `-c key=value` overrides
//! that carry everything Floti gives it.
//!
//! Codex reads the `value` of each `-c` as TOML (and a value that is not
//! TOML as a literal string), so every value here is written by a TOML
//! serializer, never by joining strings: a path or a command holding a space,
//! a quote, `&` or `'` reaches Codex as written. A key is a dotted path of
//! bare keys, which is all Codex reads.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use floti_protocol::channels::common::PermissionMode;
use toml::Value;

use super::local;

/// Codex's subcommands, which its first positional argument would be read
/// as: a prompt that is one of them is passed with a leading space.
const SUBCOMMANDS: [&str; 30] = [
    "agents",
    "exec",
    "e",
    "review",
    "login",
    "logout",
    "mcp",
    "plugin",
    "app-server",
    "remote-control",
    "app",
    "completion",
    "update",
    "doctor",
    "sandbox",
    "debug",
    "apply",
    "a",
    "resume",
    "queue",
    "archive",
    "delete",
    "migrate-rollouts",
    "migrate-nfs-db",
    "unarchive",
    "fork",
    "cloud",
    "exec-server",
    "features",
    "help",
];

/// One `-c key=value` override: the two arguments.
pub fn config(key: &str, value: impl Into<Value>) -> [OsString; 2] {
    debug_assert!(
        is_dotted_key(key),
        "{key} is not a dotted path of bare keys"
    );
    let value: Value = value.into();
    ["-c".into(), format!("{key}={value}").into()]
}

/// Whether `key` is a dotted path of bare TOML keys, the only keys Codex's
/// `-c` reads.
pub fn is_dotted_key(key: &str) -> bool {
    key.split('.').all(is_bare_key)
}

/// Whether `word` is a bare TOML key: letters, digits, `_` and `-`.
pub fn is_bare_key(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The arguments that run Codex in `mode`: its approval policy and sandbox,
/// as the design maps Floti's modes to its own. Auto is `--approve-for-me`
/// alone: it runs in the workspace-write sandbox and asks its own reviewer,
/// and Codex refuses to start (exit 2) when `-s` or `-a` is given with it.
pub fn permission_args(mode: PermissionMode) -> Vec<OsString> {
    let words: &[&str] = match mode {
        PermissionMode::Plan => &["-s", "read-only", "-a", "never"],
        PermissionMode::Manual | PermissionMode::AcceptEdits => {
            &["-s", "workspace-write", "-a", "on-request"]
        }
        PermissionMode::DontAsk => &["-s", "workspace-write", "-a", "never"],
        PermissionMode::BypassPermissions => &["--dangerously-bypass-approvals-and-sandbox"],
        PermissionMode::Auto => &["--approve-for-me"],
    };
    words.iter().map(OsString::from).collect()
}

/// A conversation a launch reopens: `codex resume <id> -C <folder>`.
#[derive(Debug, Clone, Copy)]
pub struct Resume<'a> {
    /// Codex's own id for it.
    pub conversation_id: &'a str,
    /// The folder history recorded it in.
    pub folder: &'a Path,
}

/// What a launch on a local model is given of them. Every field of the provider
/// a `-c` can set is ([`local::GIVEN`]), as Codex takes what is left out from
/// the user's config. The key is in the variable
/// `key_env`, never here.
#[derive(Debug, Clone, Copy)]
pub struct Local<'a> {
    pub base_url: &'a str,
    pub key_env: &'a str,
    /// The file that lists them.
    pub catalog: &'a Path,
}

/// What one launch passes, before the overrides the host adds for the hook.
pub struct Argv<'a> {
    /// The conversation it reopens, or `None` for a new one.
    pub resume: Option<Resume<'a>>,
    /// The way to this computer's models, for a launch on one.
    pub local: Option<Local<'a>>,
    pub extra_folders: &'a [PathBuf],
    /// The marker files Codex finds its project's root by, for a session
    /// inside a workspace.
    pub root_markers: Option<&'a str>,
    pub developer_instructions: Option<&'a str>,
    pub tool_args: &'a [OsString],
    pub permission_args: &'a [OsString],
    pub model: Option<&'a str>,
    /// The effort, as `model_reasoning_effort` spells it.
    pub effort: Option<&'a str>,
    pub prompt: Option<&'a str>,
}

/// The arguments, in order: the profile of a launch on a local model, which
/// Codex takes only ahead of a subcommand; for a resume `resume <id> -C <folder>`, then
/// Codex's update check off, since the menu it opens on when there is a newer
/// Codex installs that one and ends at the first Enter, then the folders,
/// the project root's markers, the developer instructions, the tools, the
/// mode, the model and its effort, then the opening prompt, or a resume's
/// next turn, as the last positional argument. The hook's overrides come
/// after, where Codex reads them as well as before it.
pub fn build(argv: &Argv<'_>) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    if argv.local.is_some() {
        args.push("--profile".into());
        args.push(local::PROFILE.into());
    }
    if let Some(resume) = argv.resume {
        args.push("resume".into());
        args.push(resume.conversation_id.into());
        args.push("-C".into());
        args.push(resume.folder.as_os_str().to_owned());
    }
    args.extend(config("check_for_update_on_startup", false));
    if let Some(given) = argv.local {
        let of_provider = |key: &str| format!("model_providers.{}.{key}", local::PROVIDER);
        args.extend(config("model_provider", local::PROVIDER));
        args.extend(config(&of_provider("name"), "Local"));
        args.extend(config(&of_provider("base_url"), given.base_url));
        args.extend(config(&of_provider("env_key"), given.key_env));
        args.extend(config(&of_provider("wire_api"), "responses"));
        args.extend(config(&of_provider("requires_openai_auth"), false));
        args.extend(config(&of_provider("supports_websockets"), false));
        args.extend(config("model_catalog_json", path_value(given.catalog)));
    }
    for folder in argv.extra_folders {
        args.push("--add-dir".into());
        args.push(folder.clone().into_os_string());
    }
    if let Some(marker) = argv.root_markers {
        args.extend(config(
            "project_root_markers",
            Value::Array(vec![Value::String(marker.to_owned())]),
        ));
    }
    if let Some(text) = argv.developer_instructions {
        args.extend(config("developer_instructions", text));
    }
    args.extend(argv.tool_args.iter().cloned());
    args.extend(argv.permission_args.iter().cloned());
    if let Some(model) = argv.model.filter(|model| !model.trim().is_empty()) {
        args.push("-m".into());
        args.push(model.into());
    }
    if let Some(effort) = argv.effort {
        args.extend(config("model_reasoning_effort", effort));
    }
    if let Some(prompt) = argv.prompt.filter(|prompt| !prompt.trim().is_empty()) {
        args.push(positional(prompt).into());
    }
    args
}

/// `prompt` as Codex's one positional argument: one it would read as an
/// option (a leading `-`) or as a subcommand gets a leading space, which the
/// model reads past. Codex has no `--` here: the hook's overrides follow the
/// prompt, and after `--` they would be read as the prompt too.
pub fn positional(prompt: &str) -> String {
    if prompt.starts_with('-') || SUBCOMMANDS.contains(&prompt) {
        format!(" {prompt}")
    } else {
        prompt.to_owned()
    }
}

/// `path` as a TOML string.
pub fn path_value(path: &Path) -> Value {
    Value::String(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of a `-c` argument, read back as Codex reads it.
    fn read_back(argument: &OsString) -> (String, Value) {
        let text = argument.to_string_lossy();
        let (key, value) = text.split_once('=').expect("key=value");
        let document: toml::Table = format!("v = {value}").parse().expect("a TOML value");
        (key.to_owned(), document["v"].clone())
    }

    #[test]
    fn a_value_holding_quotes_ampersands_and_newlines_reads_back_as_written() {
        let text = "line one\nsay \"hi\" & it's 100% 'done'\\";
        let [flag, argument] = config("developer_instructions", text);
        assert_eq!(flag, "-c");
        assert_eq!(
            read_back(&argument),
            (
                "developer_instructions".to_owned(),
                Value::String(text.to_owned())
            )
        );
    }

    #[test]
    fn the_five_modes_and_auto_map_to_codexs_own_flags() {
        let words = |mode| {
            permission_args(mode)
                .into_iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(words(PermissionMode::Plan), "-s read-only -a never");
        assert_eq!(
            words(PermissionMode::Manual),
            "-s workspace-write -a on-request"
        );
        assert_eq!(
            words(PermissionMode::AcceptEdits),
            "-s workspace-write -a on-request"
        );
        assert_eq!(
            words(PermissionMode::DontAsk),
            "-s workspace-write -a never"
        );
        assert_eq!(
            words(PermissionMode::BypassPermissions),
            "--dangerously-bypass-approvals-and-sandbox"
        );
        assert_eq!(words(PermissionMode::Auto), "--approve-for-me");
    }

    #[test]
    fn a_prompt_codex_would_read_as_an_option_or_a_subcommand_is_kept_a_prompt() {
        assert_eq!(positional("fix the build"), "fix the build");
        assert_eq!(positional("--help me"), " --help me");
        assert_eq!(positional("review"), " review");
        assert_eq!(positional("review the diff"), "review the diff");
    }

    #[test]
    fn the_prompt_is_the_last_argument_after_the_folders_overrides_mode_model_and_effort() {
        let extra = [PathBuf::from("/shared notes")];
        let tools: Vec<OsString> = config("mcp_servers.floti_agents.url", "http://127.0.0.1:1/mcp")
            .into_iter()
            .collect();
        let mode = permission_args(PermissionMode::Manual);
        let args = build(&Argv {
            resume: None,
            local: None,
            extra_folders: &extra,
            root_markers: Some("workspace.yaml"),
            developer_instructions: Some("be brief"),
            tool_args: &tools,
            permission_args: &mode,
            model: Some("gpt-6-luna"),
            effort: Some("high"),
            prompt: Some("first task"),
        });
        let words: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            words,
            [
                "-c",
                "check_for_update_on_startup=false",
                "--add-dir",
                "/shared notes",
                "-c",
                "project_root_markers=[\"workspace.yaml\"]",
                "-c",
                "developer_instructions=\"be brief\"",
                "-c",
                "mcp_servers.floti_agents.url=\"http://127.0.0.1:1/mcp\"",
                "-s",
                "workspace-write",
                "-a",
                "on-request",
                "-m",
                "gpt-6-luna",
                "-c",
                "model_reasoning_effort=\"high\"",
                "first task",
            ]
        );
    }

    #[test]
    fn a_resume_names_the_conversation_and_its_folder_first_and_its_next_turn_last() {
        let folder = PathBuf::from("/work/it's & done");
        let mode = permission_args(PermissionMode::DontAsk);
        let args = build(&Argv {
            resume: Some(Resume {
                conversation_id: "0190aaaa-0000-7000-8000-000000000001",
                folder: &folder,
            }),
            local: None,
            extra_folders: &[],
            root_markers: None,
            developer_instructions: None,
            tool_args: &[],
            permission_args: &mode,
            model: None,
            effort: None,
            prompt: Some("carry on"),
        });
        let words: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            words,
            [
                "resume",
                "0190aaaa-0000-7000-8000-000000000001",
                "-C",
                "/work/it's & done",
                "-c",
                "check_for_update_on_startup=false",
                "-s",
                "workspace-write",
                "-a",
                "never",
                "carry on",
            ]
        );
    }

    #[test]
    fn a_launch_on_a_local_model_names_its_profile_ahead_of_the_subcommand() {
        let folder = PathBuf::from("/work");
        let catalog = PathBuf::from("/launch folder/local-models.json");
        let args = build(&Argv {
            resume: Some(Resume {
                conversation_id: "0190aaaa-0000-7000-8000-000000000001",
                folder: &folder,
            }),
            local: Some(Local {
                base_url: "http://127.0.0.1:9/local/v1",
                key_env: "A_KEY",
                catalog: &catalog,
            }),
            extra_folders: &[],
            root_markers: None,
            developer_instructions: None,
            tool_args: &[],
            permission_args: &[],
            model: Some("one"),
            effort: None,
            prompt: None,
        });
        let words: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        for field in local::GIVEN {
            let key = format!("model_providers.floti_local.{field}=");
            assert!(words.iter().any(|word| word.starts_with(&key)), "{field}");
        }
        assert_eq!(
            words,
            [
                "--profile",
                "floti-local",
                "resume",
                "0190aaaa-0000-7000-8000-000000000001",
                "-C",
                "/work",
                "-c",
                "check_for_update_on_startup=false",
                "-c",
                "model_provider=\"floti_local\"",
                "-c",
                "model_providers.floti_local.name=\"Local\"",
                "-c",
                "model_providers.floti_local.base_url=\"http://127.0.0.1:9/local/v1\"",
                "-c",
                "model_providers.floti_local.env_key=\"A_KEY\"",
                "-c",
                "model_providers.floti_local.wire_api=\"responses\"",
                "-c",
                "model_providers.floti_local.requires_openai_auth=false",
                "-c",
                "model_providers.floti_local.supports_websockets=false",
                "-c",
                "model_catalog_json=\"/launch folder/local-models.json\"",
                "-m",
                "one",
            ]
        );
    }

    #[test]
    fn only_dotted_bare_keys_are_keys() {
        assert!(is_dotted_key(
            "mcp_servers.floti-plugin-x.tools.get.approval_mode"
        ));
        assert!(!is_dotted_key("mcp_servers.my server.url"));
        assert!(!is_dotted_key("a..b"));
        assert!(!is_bare_key("tool.name"));
    }
}
