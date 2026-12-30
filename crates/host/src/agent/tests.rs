//! The trait's own rules: what a backend declares follows from the parts it
//! has, an undeclared part answers Unknown, versions are checked without
//! blocking, and a launch names the parts of a workspace it could not take.

use std::path::PathBuf;

use floti_protocol::{
    BackendFeature, BackendId, Knowable, Support, WorkspacePart, WorkspaceSupport,
};

use super::*;
use crate::testkit::TestDirs;

#[test]
fn a_server_is_summed_up_by_its_first_line_and_of_a_long_one_the_sentences_that_fit() {
    assert_eq!(summary_of("What it is for.\n\nMore."), "What it is for.");
    assert_eq!(summary_of("\n  "), "");
    let sentence = format!("{}. ", "é".repeat(99));
    let long = sentence.repeat(4);
    assert_eq!(summary_of(&long), sentence.repeat(2).trim_end());
    let words = "word ".repeat(80);
    let summary = summary_of(&words);
    assert!(summary.ends_with("word…"), "{summary}");
    assert!(summary.chars().count() <= 250, "{summary}");
}

/// The smallest backend there is: it runs a program and declares nothing
/// else.
struct RunOnly {
    id: BackendId,
}

impl RunOnly {
    fn new() -> Self {
        Self {
            id: BackendId::new("run-only"),
        }
    }
}

impl AgentBackend for RunOnly {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "Run only"
    }

    fn launch(&self, request: &LaunchRequest, folder: &LaunchFolder) -> Result<Launch> {
        Ok(Launch::plain(LaunchSpec {
            program: "run-only".into(),
            args: Vec::new(),
            cwd: request.folder.clone(),
            env: Vec::new(),
            conversation_id: None,
            launch_folder: Some(folder.path().to_path_buf()),
        }))
    }
}

/// A backend with instructions and skills but no equivalent for commands,
/// subagents or workflows, as an agent without slash commands is.
struct SkillsOnly {
    id: BackendId,
}

impl AgentBackend for SkillsOnly {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn name(&self) -> &str {
        "Skills only"
    }

    fn workspace(&self) -> WorkspaceSupport {
        WorkspaceSupport::taking(
            ["AGENTS.md"],
            [WorkspacePart::Instructions, WorkspacePart::Skills],
        )
    }

    fn launch(&self, request: &LaunchRequest, folder: &LaunchFolder) -> Result<Launch> {
        let mut launch = RunOnly::new().launch(request, folder)?;
        launch.not_taken = parts_not_taken(&self.workspace(), &request.composition.overlays);
        Ok(launch)
    }
}

#[test]
fn a_backend_that_only_runs_answers_unknown_to_every_other_question() {
    let backend = RunOnly::new();
    let session = SessionRef {
        pid: std::process::id(),
        conversation_id: None,
    };
    assert_eq!(backend.read_status(&session), Knowable::Unknown);
    assert_eq!(backend.read_conversations(), Knowable::Unknown);
    assert_eq!(backend.read_config_files(None), Knowable::Unknown);
    assert_eq!(backend.read_sign_in(), Knowable::Unknown);
    assert!(backend.resumer().is_none());
    assert!(backend.agent_tools().is_none());
    assert!(backend.permissions().is_none());
    assert!(backend.tested_range().is_none());
    assert!(backend.credential_paths().is_empty());
}

#[test]
fn a_backend_that_only_runs_says_no_to_each_tool_call_question_and_enforces_no_rule() {
    let backend = RunOnly::new();
    assert_eq!(
        backend.tool_support(),
        ToolSupport {
            backgrounds_long_calls: false,
            keeps_long_calls: false,
            background_command_wakes: false,
            mcp_tasks: false,
            mcp_tools: false,
        }
    );
    backend.check_rules(&ToolRules::default()).unwrap();
    let err = backend
        .check_rules(&ToolRules {
            allowed_tools: vec!["Read".into()],
            ..ToolRules::default()
        })
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "run-only cannot enforce the allowed_tools rule Read"
    );
}

#[test]
fn a_backend_declares_exactly_the_parts_it_has() {
    let descriptor = RunOnly::new().capabilities();
    assert_eq!(descriptor.features, vec![BackendFeature::Run]);
    for feature in BackendFeature::ALL {
        let expected = if feature == BackendFeature::Run {
            Support::Declared
        } else {
            Support::Unknown
        };
        assert_eq!(descriptor.support(feature), expected, "{feature:?}");
    }
    // A plain session takes the folder of a workspace and nothing in it.
    assert_eq!(descriptor.workspace, WorkspaceSupport::default());
    assert_eq!(
        descriptor.workspace.cannot_take,
        WorkspacePart::ALL.to_vec()
    );
}

#[test]
fn a_backend_without_commands_or_subagents_names_them_and_its_launch_lists_what_it_could_not_take()
{
    let dirs = TestDirs::new();
    let workspace = dirs.folder("workspace");
    std::fs::write(workspace.join("AGENTS.md"), "rules").unwrap();
    for part in ["skills/think", "commands", "agents"] {
        std::fs::create_dir_all(workspace.join(".claude").join(part)).unwrap();
    }
    let backend = SkillsOnly {
        id: BackendId::new("skills-only"),
    };

    let descriptor = backend.capabilities();
    assert_eq!(descriptor.workspace.instruction_files, vec!["AGENTS.md"]);
    assert_eq!(
        descriptor.workspace.cannot_take,
        vec![
            WorkspacePart::Commands,
            WorkspacePart::Subagents,
            WorkspacePart::Workflows,
            WorkspacePart::ClaudeSkills,
            WorkspacePart::Codex,
            WorkspacePart::Pi,
            WorkspacePart::AgentsPlugins,
        ]
    );

    let launch = backend
        .launch(
            &LaunchRequest {
                folder: workspace.clone(),
                composition: Composition {
                    overlays: vec![workspace],
                    ..Composition::default()
                },
                ..LaunchRequest::default()
            },
            &LaunchFolder::create(&dirs.data).unwrap(),
        )
        .unwrap();
    // The workspace holds no workflows, so only what it holds is named:
    // `.claude/skills` are Claude Code's own.
    assert_eq!(
        launch.not_taken,
        vec![
            WorkspacePart::Commands,
            WorkspacePart::Subagents,
            WorkspacePart::ClaudeSkills
        ]
    );
}

#[test]
fn only_an_agent_with_records_or_reports_of_its_own_tells_that_it_started() {
    assert!(StatusOrigin::Records.tells_its_start());
    assert!(StatusOrigin::OwnReports.tells_its_start());
    assert!(!StatusOrigin::Hook.tells_its_start());
    assert!(!StatusOrigin::Reports.tells_its_start());
}

#[test]
fn a_version_inside_the_range_is_tested_and_one_outside_is_untested_naming_it() {
    let range = TestedVersions {
        min: Version(2, 1, 277),
        below: Version(2, 2, 0),
    };
    assert_eq!(
        range.check("2.1.277 (Claude Code)\n"),
        VersionCheck::Tested(Version(2, 1, 277))
    );
    assert_eq!(
        range.check("2.1.999 (Claude Code)"),
        VersionCheck::Tested(Version(2, 1, 999))
    );
    for (output, version) in [
        ("2.1.276 (Claude Code)", Version(2, 1, 276)),
        ("2.2.0 (Claude Code)", Version(2, 2, 0)),
    ] {
        assert_eq!(range.check(output), VersionCheck::Untested { version });
    }
    assert_eq!(range.min, Version(2, 1, 277));
    assert_eq!(range.below, Version(2, 2, 0));
}

#[test]
fn a_version_that_cannot_be_read_is_unknown() {
    let range = TestedVersions {
        min: Version(2, 1, 277),
        below: Version(2, 2, 0),
    };
    for output in ["", "Claude Code", "version 2.1", "v2..1.3"] {
        assert_eq!(range.check(output), VersionCheck::Unknown, "{output:?}");
    }
    assert_eq!(
        Version::find_in("build 12 of 2.1.300-beta"),
        Some(Version(2, 1, 300))
    );
}

#[test]
fn a_new_conversation_id_is_a_fresh_version_four_uuid() {
    let one = new_conversation_id();
    let two = new_conversation_id();
    assert_ne!(one, two);
    let groups: Vec<&str> = one.split('-').collect();
    assert_eq!(
        groups.iter().map(|group| group.len()).collect::<Vec<_>>(),
        vec![8, 4, 4, 4, 12]
    );
    assert!(groups[2].starts_with('4'));
    assert!(matches!(groups[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b'));
}

#[test]
fn parts_not_taken_reads_every_overlay_and_names_each_part_once() {
    let dirs = TestDirs::new();
    let one = dirs.folder("one");
    let two = dirs.folder("two");
    std::fs::create_dir_all(one.join(".claude").join("commands")).unwrap();
    std::fs::create_dir_all(two.join(".claude").join("commands")).unwrap();
    std::fs::create_dir_all(two.join(".claude").join("workflows")).unwrap();
    let support = WorkspaceSupport::taking(["AGENTS.md"], [WorkspacePart::Instructions]);
    assert_eq!(
        parts_not_taken(&support, &[one, two, PathBuf::from("not there")]),
        vec![WorkspacePart::Commands, WorkspacePart::Workflows]
    );
}

fn live(pid: u32, conversation: &str, proc_start: Option<&str>) -> LiveRecord {
    LiveRecord {
        file: format!("{pid}.json"),
        key: pid.to_string(),
        pid,
        shared_process: false,
        details_pending: false,
        proc_start: proc_start.map(str::to_owned),
        conversation_id: Some(conversation.to_owned()),
        cwd: None,
        name: None,
        version: None,
        entrypoint: None,
        started_at_ms: None,
        activity: None,
        waiting_for: None,
        status_since_ms: None,
        background: None,
    }
}

#[test]
fn a_session_joins_its_pinned_process_then_its_conversation_then_its_pty() {
    let records = [
        live(10, "first", Some("t10")),
        live(20, "second", None),
        live(30, "third", Some("t30")),
    ];
    let join = |conversation: Option<&str>, pty: Option<u32>, pinned: Option<RecordPin>| {
        join_record(
            &records,
            &RecordJoin {
                conversation_id: conversation.map(str::to_owned),
                pty_pid: pty,
                pinned,
                started_at_ms: None,
            },
        )
        .map(|record| record.pid)
    };
    let pin = |pid, start: Option<&str>| {
        Some(RecordPin {
            pid,
            proc_start: start.map(str::to_owned),
        })
    };

    // The conversation id before the pty's pid.
    assert_eq!(join(Some("second"), Some(10), None), Some(20));
    // The pty's pid when the conversation is not listed.
    assert_eq!(join(Some("gone"), Some(30), None), Some(30));
    assert_eq!(join(None, None, None), None);

    // A pin is authoritative, even over a conversation id that matches
    // another record: a cleared conversation is a new id in the same
    // process.
    assert_eq!(join(Some("second"), None, pin(10, Some("t10"))), Some(10));
    // A pid the machine reused is not the pinned process.
    assert_eq!(join(Some("first"), Some(10), pin(10, Some("other"))), None);
    // A start time missing on either side is no guard, not a mismatch.
    assert_eq!(join(None, None, pin(20, Some("t20"))), Some(20));
    assert_eq!(join(None, None, pin(30, None)), Some(30));
}

#[test]
fn a_record_held_by_a_process_the_agent_shares_is_never_a_hosted_sessions_own() {
    // One process holds every thread: its pid and the conversation both
    // match, and still neither joins it, pinned or not.
    let shared = LiveRecord {
        file: "t-1.lock".into(),
        key: "t-1".into(),
        shared_process: true,
        ..live(40, "t-1", Some("t40"))
    };
    let records = [shared];
    for join in [
        RecordJoin {
            conversation_id: Some("t-1".into()),
            pty_pid: Some(40),
            pinned: None,
            started_at_ms: None,
        },
        RecordJoin {
            conversation_id: None,
            pty_pid: None,
            pinned: Some(RecordPin {
                pid: 40,
                proc_start: Some("t40".into()),
            }),
            started_at_ms: None,
        },
    ] {
        assert_eq!(join_record(&records, &join), None, "{join:?}");
    }
}

#[test]
fn a_record_that_started_before_its_session_is_not_joined_unless_within_a_clock_step() {
    const LAUNCHED: u64 = 1_800_000_000_000;
    let started = |pid, at: Option<u64>| LiveRecord {
        started_at_ms: at,
        ..live(pid, "resumed", None)
    };
    let join = |records: &[LiveRecord], launched: Option<u64>| {
        join_record(
            records,
            &RecordJoin {
                conversation_id: Some("resumed".into()),
                pty_pid: Some(10),
                pinned: None,
                started_at_ms: launched,
            },
        )
        .map(|record| record.pid)
    };

    // A crashed run's leftover is refused by the conversation and by the pty.
    let leftover = started(10, Some(LAUNCHED - 60_000));
    assert_eq!(join(std::slice::from_ref(&leftover), Some(LAUNCHED)), None);
    // The session's own is taken wherever the leftover sorts.
    let own = started(20, Some(LAUNCHED + 400));
    assert_eq!(join(&[leftover.clone(), own], Some(LAUNCHED)), Some(20));
    // A small step of the clock is still the session's own.
    let stepped = started(20, Some(LAUNCHED - LAUNCH_CLOCK_SLACK_MS));
    assert_eq!(join(&[stepped], Some(LAUNCHED)), Some(20));
    // A missing start on either side is no guard.
    assert_eq!(join(&[started(20, None)], Some(LAUNCHED)), Some(20));
    assert_eq!(join(&[leftover], None), Some(10));
}
