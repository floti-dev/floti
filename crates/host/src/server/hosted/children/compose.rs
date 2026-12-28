//! What an agent adds to a child's launch: its model and effort for the backend
//! the child runs on, its permission, its tool rules and its body.
//!
//! The agent's profile has already been chosen (or the folder's); what the
//! profile gives is the base, and the agent's own choices replace it.

use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::Profile;

use crate::agent::{AgentBackend, AgentInstructions, Composition};
use crate::agent_definitions::AgentDefinition;

/// The composition of a child of `agent` on `backend`, in `mode` (the agent's
/// permission or the profile's, already lowered to the parent's), or the
/// reason the backend cannot run it, as a fragment of a sentence.
///
/// # Errors
///
/// Why `backend` cannot run the agent: its adapter cannot enforce a rule,
/// there is an effort and no effort setting, or there is a body and no way to
/// take it.
pub(in crate::server::hosted) fn agent_composition(
    agent: &AgentDefinition,
    backend: &dyn AgentBackend,
    profile: Option<&Profile>,
    mode: Option<PermissionMode>,
) -> Result<Composition, String> {
    if let Some(reason) = agent.refusal_on(backend, mode) {
        return Err(reason);
    }
    let mut composition = super::super::composition_of(profile, backend.id());
    composition.permission_mode = mode;
    if let Some(model) = agent.model_for(backend.id()) {
        composition.model = Some(model.to_owned());
    }
    if let Some(effort) = agent.effort_for(backend.id()) {
        composition.effort = Some(effort);
    }
    composition.pi = composition.pi.joined(&agent.pi);
    composition.allowed_tools.clone_from(&agent.allowed_tools);
    composition
        .disallowed_tools
        .clone_from(&agent.disallowed_tools);
    let body = agent.instructions.trim();
    if !body.is_empty() {
        composition.instructions = Some(AgentInstructions {
            agent: agent.name.clone(),
            body: body.to_owned(),
        });
    }
    Ok(composition)
}

/// The separator between the names in a Remote Control line.
const LINE_SEPARATOR: &str = " \u{203a} ";

/// What a child gets of its parent's Remote Control.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct InheritedRemoteControl {
    /// The name the child runs Remote Control under: its parent's line and
    /// its own name. `None` when its parent has none, or its backend has no
    /// Remote Control.
    pub name: Option<String>,
    /// The parent has Remote Control and the child's backend has none, so the
    /// child runs without and the start's answer says so.
    pub backend_has_none: bool,
}

/// The Remote Control a child called `child` gets on `backend`, when its
/// parent runs it under `parent` (`None` when Floti did not launch the parent
/// with it). A grandchild's line is its whole line of parents.
pub(super) fn inherited_remote_control(
    parent: Option<&str>,
    child: &str,
    backend: &dyn AgentBackend,
) -> InheritedRemoteControl {
    let Some(parent) = parent else {
        return InheritedRemoteControl::default();
    };
    if backend.remote_control() {
        InheritedRemoteControl {
            name: Some(format!("{parent}{LINE_SEPARATOR}{child}")),
            backend_has_none: false,
        }
    } else {
        InheritedRemoteControl {
            name: None,
            backend_has_none: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use floti_protocol::BackendId;
    use floti_protocol::channels::sessions::EffortLevel;

    use super::*;
    use crate::agent::PlainCommandBackend;
    use crate::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
    use crate::agent_definitions::parse::parse_definition;
    use crate::platform::process_tree;
    use crate::testkit::{OtherAgent, TestDirs};

    fn claude(dirs: &TestDirs) -> ClaudeCodeBackend {
        ClaudeCodeBackend::new(
            ClaudeCodeSettings {
                program: crate::testkit::node().into(),
                leading_args: Vec::new(),
                config_dir: dirs.home.join(".claude"),
                pass_config_dir: true,
                sign_in_var: None,
                search_first: Vec::new(),
            },
            Arc::new(process_tree::Native),
        )
    }

    fn agent(source: &str) -> AgentDefinition {
        parse_definition("tuned", source).expect("a good agent")
    }

    fn profile(model: &str, effort: EffortLevel, mode: PermissionMode) -> Profile {
        Profile {
            id: 4,
            name: "Acme".into(),
            root: "C:/work".into(),
            overlays: vec!["C:/work/workspace".into()],
            access: vec!["C:/work/shared".into()],
            model: Some(model.to_owned()),
            effort: Some(effort.clone()),
            permission_mode: Some(mode),
            agent: None,
            mcp: Vec::new(),
            opening_prompt: None,
            pinned_order: None,
            session_agents: None,
            remote_control: None,
            backend: None,
            // A profile that names no backend keeps its choices as Claude
            // Code's.
            models: [(BackendId::CLAUDE_CODE.to_owned(), model.to_owned())].into(),
            efforts: [(BackendId::CLAUDE_CODE.to_owned(), effort)].into(),
            pi: None,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    const TUNED: &str = "---\n\
        model:\n  claude-code: opus\n  other-agent: small\n\
        effort:\n  claude-code: max\n\
        allowed_tools: Read\n\
        disallowed_tools: Edit\n\
        ---\n\
        Work carefully.\n";

    #[test]
    fn the_agents_choices_for_the_backend_replace_the_profiles_and_the_rest_of_the_profile_stays() {
        let dirs = TestDirs::new();
        let profile = profile(
            "profile-model",
            EffortLevel::new("low"),
            PermissionMode::AcceptEdits,
        );
        let composition = agent_composition(
            &agent(TUNED),
            &claude(&dirs),
            Some(&profile),
            Some(PermissionMode::Plan),
        )
        .expect("claude-code can run it");
        assert_eq!(composition.model.as_deref(), Some("opus"));
        assert_eq!(composition.effort, Some(EffortLevel::new("max")));
        assert_eq!(composition.permission_mode, Some(PermissionMode::Plan));
        assert_eq!(composition.allowed_tools, ["Read"]);
        assert_eq!(composition.disallowed_tools, ["Edit"]);
        let body = composition.instructions.expect("the body");
        assert_eq!(
            (body.agent.as_str(), body.body.as_str()),
            ("tuned", "Work carefully.")
        );
        // What the profile gave and the agent did not stays.
        assert_eq!(
            composition.overlays,
            [std::path::PathBuf::from("C:/work/workspace")]
        );
        assert_eq!(
            composition.extra_folders,
            [std::path::PathBuf::from("C:/work/shared")]
        );
    }

    #[test]
    fn an_agent_that_gives_nothing_leaves_the_profile_as_it_is_and_the_mode_is_the_one_passed() {
        let dirs = TestDirs::new();
        let profile = profile(
            "profile-model",
            EffortLevel::new("low"),
            PermissionMode::AcceptEdits,
        );
        let composition = agent_composition(
            &agent("---\n---\n"),
            &claude(&dirs),
            Some(&profile),
            Some(PermissionMode::AcceptEdits),
        )
        .unwrap();
        assert_eq!(composition.model.as_deref(), Some("profile-model"));
        assert_eq!(composition.effort, Some(EffortLevel::new("low")));
        assert_eq!(
            composition.permission_mode,
            Some(PermissionMode::AcceptEdits)
        );
        assert!(composition.allowed_tools.is_empty() && composition.disallowed_tools.is_empty());
        // No body: no instructions of the agent's.
        assert_eq!(composition.instructions, None);

        let none = agent_composition(&agent("---\n---\n"), &claude(&dirs), None, None).unwrap();
        assert_eq!(none.model, None);
        assert_eq!(none.permission_mode, None);
    }

    #[test]
    fn a_body_of_only_whitespace_adds_no_instructions() {
        let dirs = TestDirs::new();
        let composition =
            agent_composition(&agent("---\n---\n  \n\n"), &claude(&dirs), None, None).unwrap();
        assert_eq!(composition.instructions, None);
    }

    #[test]
    fn the_other_agent_gets_its_own_model_and_its_hooks_rules_and_cannot_be_given_the_effort() {
        let dirs = TestDirs::new();
        let other = OtherAgent::new(&dirs).backend();
        assert_eq!(other.id(), &BackendId::new("other-agent"));
        let small = agent("---\nmodel:\n  other-agent: small\n---\nBody.\n");
        let composition = agent_composition(&small, &other, None, None).unwrap();
        assert_eq!(composition.model.as_deref(), Some("small"));
        assert!(composition.instructions.is_some());

        // Its rules are its hook's, which reads every rule Floti can.
        let tuned = agent_composition(&agent(TUNED), &other, None, None).unwrap();
        assert_eq!(tuned.disallowed_tools, ["Edit"]);
        let unreadable = agent(
            "---
disallowed_tools: frobnicate(x)
---
",
        );
        let refused =
            agent_composition(&unreadable, &other, None, None).expect_err("it cannot run it");
        assert!(
            refused.contains("disallowed_tools rule frobnicate(x)")
                && refused.contains("other-agent"),
            "{refused}"
        );
        let efforty = agent("---\neffort:\n  other-agent: high\n---\n");
        let refused = agent_composition(&efforty, &other, None, None).expect_err("no effort");
        assert!(
            refused.contains("effort") && refused.contains("other-agent"),
            "{refused}"
        );
    }

    #[test]
    fn pis_options_of_the_profile_and_the_agent_reach_the_launch_and_another_backend_drops_them() {
        use floti_protocol::channels::sessions::PiOptions;

        use crate::agent::{LaunchFolder, LaunchRequest};

        let dirs = TestDirs::new();
        let other = OtherAgent::new(&dirs).backend();
        let owned = |list: &[&str]| list.iter().map(|&item| item.to_owned()).collect();
        let mut profile = profile("opus", EffortLevel::new("low"), PermissionMode::Manual);
        profile.pi = Some(PiOptions {
            extensions: owned(&["npm:pi-notes"]),
            tools: owned(&["-bash", "+grep"]),
            models: owned(&["openai/*"]),
        });
        let role = agent(
            "---\npi_extensions: ./own.ts\npi_tools: \"+bash\"\npi_models: anthropic/claude\n---\n",
        );
        let composition = agent_composition(&role, &other, Some(&profile), None).unwrap();
        assert_eq!(
            composition.pi,
            PiOptions {
                extensions: owned(&["npm:pi-notes", "./own.ts"]),
                tools: owned(&["+grep", "+bash"]),
                models: owned(&["anthropic/claude"]),
            }
        );

        let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
        let mut request = LaunchRequest {
            folder: dirs.folder("my project"),
            name: "kid".into(),
            prompt: None,
            composition,
        };
        // Its launch, without the id each conversation is given.
        let args = |request: &LaunchRequest| {
            let launch = other.launch(request, &folder).expect("it launches");
            let id = launch.spec.conversation_id.clone().unwrap_or_default();
            let mut args = launch.spec.args;
            args.retain(|arg| arg.to_string_lossy() != id);
            args
        };
        let with = args(&request);
        request.composition.pi = PiOptions::default();
        assert_eq!(with, args(&request));
    }

    #[test]
    fn a_child_takes_the_profiles_model_and_effort_for_its_own_backend_and_no_others() {
        use crate::agent::{LaunchFolder, LaunchRequest};
        use crate::testkit::FakeCodex;

        let dirs = TestDirs::new();
        let codex = FakeCodex::install(&dirs).backend();
        let claude = claude(&dirs);
        let plain = agent("---\n---\n");
        let claudes = profile("opus", EffortLevel::new("xhigh"), PermissionMode::Manual);

        // On Claude Code a Claude Code profile gives both.
        let same = agent_composition(&plain, &claude, Some(&claudes), None).unwrap();
        assert_eq!(same.model.as_deref(), Some("opus"));
        assert_eq!(same.effort, Some(EffortLevel::new("xhigh")));

        // On Codex it gives neither, and the rest of the profile stays: the
        // child runs on Codex's defaults, with no model or effort on its
        // command line.
        let crossed =
            agent_composition(&plain, &codex, Some(&claudes), Some(PermissionMode::Auto)).unwrap();
        assert_eq!(
            (crossed.model.as_ref(), crossed.effort.as_ref()),
            (None, None)
        );
        assert_eq!(
            crossed.overlays,
            [std::path::PathBuf::from("C:/work/workspace")]
        );
        let folder = LaunchFolder::create(&dirs.folder("floti data")).unwrap();
        let launch = codex
            .launch(
                &LaunchRequest {
                    folder: dirs.folder("my project"),
                    name: "kid".into(),
                    prompt: Some("first task".into()),
                    composition: crossed,
                },
                &folder,
            )
            .expect("it launches");
        let words: Vec<String> = launch
            .spec
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(
            !words
                .iter()
                .any(|word| word == "-m" || word.starts_with("model_reasoning_effort=")),
            "{words:?}"
        );
        assert!(
            words.iter().any(|word| word == "--approve-for-me"),
            "{words:?}"
        );

        // A profile that keeps choices for both backends gives each its own,
        // whichever backend the profile names.
        let mut both = claudes.clone();
        both.backend = Some(codex.id().clone());
        both.models
            .insert("codex".to_owned(), "gpt-6-luna".to_owned());
        both.efforts
            .insert("codex".to_owned(), EffortLevel::new("high"));
        let on_codex = agent_composition(&plain, &codex, Some(&both), None).unwrap();
        assert_eq!(on_codex.model.as_deref(), Some("gpt-6-luna"));
        assert_eq!(on_codex.effort, Some(EffortLevel::new("high")));
        let on_claude = agent_composition(&plain, &claude, Some(&both), None).unwrap();
        assert_eq!(on_claude.model.as_deref(), Some("opus"));
        assert_eq!(on_claude.effort, Some(EffortLevel::new("xhigh")));

        // An agent that gives only a model for Codex keeps the profile's
        // Codex effort; one that gives its own for Codex replaces both.
        let partial = agent("---\nmodel:\n  codex: gpt-6.3\n---\n");
        let chosen = agent_composition(&partial, &codex, Some(&both), None).unwrap();
        assert_eq!(chosen.model.as_deref(), Some("gpt-6.3"));
        assert_eq!(chosen.effort, Some(EffortLevel::new("high")));
        let partial_on_claude_profile =
            agent_composition(&partial, &codex, Some(&claudes), None).unwrap();
        assert_eq!(partial_on_claude_profile.model.as_deref(), Some("gpt-6.3"));
        assert_eq!(partial_on_claude_profile.effort, None);
        let tuned = agent("---\nmodel:\n  codex: gpt-6-luna\neffort:\n  codex: low\n---\n");
        let chosen = agent_composition(&tuned, &codex, Some(&claudes), None).unwrap();
        assert_eq!(chosen.model.as_deref(), Some("gpt-6-luna"));
        assert_eq!(chosen.effort, Some(EffortLevel::new("low")));
    }

    #[test]
    fn a_child_runs_remote_control_under_its_parents_line_and_its_own_name() {
        let dirs = TestDirs::new();
        let claude = claude(&dirs);
        let top = inherited_remote_control(Some("api-refactor"), "worker", &claude);
        assert_eq!(top.name.as_deref(), Some("api-refactor \u{203a} worker"));
        assert!(!top.backend_has_none);
        // Its own child gets the whole line.
        let deeper = inherited_remote_control(top.name.as_deref(), "helper", &claude);
        assert_eq!(
            deeper.name.as_deref(),
            Some("api-refactor \u{203a} worker \u{203a} helper")
        );
    }

    #[test]
    fn a_parent_without_remote_control_gives_none_and_says_nothing_of_it() {
        let dirs = TestDirs::new();
        let inherited = inherited_remote_control(None, "worker", &claude(&dirs));
        assert_eq!(inherited, InheritedRemoteControl::default());
        let other = OtherAgent::new(&dirs).backend();
        assert_eq!(
            inherited_remote_control(None, "worker", &other),
            InheritedRemoteControl::default()
        );
    }

    #[test]
    fn a_backend_without_remote_control_starts_the_child_without_it_and_says_so() {
        let dirs = TestDirs::new();
        let other = OtherAgent::new(&dirs).backend();
        assert!(!other.remote_control());
        let inherited = inherited_remote_control(Some("api-refactor"), "worker", &other);
        assert_eq!(inherited.name, None);
        assert!(inherited.backend_has_none);
    }

    #[test]
    fn a_plain_command_line_cannot_run_an_agent_at_all() {
        let plain = PlainCommandBackend::new(
            BackendId::new("my-cli"),
            "My CLI",
            "my-cli",
            Vec::<String>::new(),
        );
        let refused = agent_composition(&agent("---\n---\n"), &plain, None, None)
            .expect_err("a plain command takes no task");
        assert!(refused.contains("my-cli"), "{refused}");
    }
}
