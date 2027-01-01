use std::sync::{Arc, Mutex};

use floti_protocol::BackendId;
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch, SpeechWord};

use super::*;
use crate::store::Store;
use crate::testkit::TestDirs;

/// A store, the service over it, and every settings a listener was told.
struct World {
    store: Arc<Mutex<Store>>,
    service: SettingsService,
    told: Arc<Mutex<Vec<HostSettings>>>,
    /// Last: fields drop in order, and the folder goes only once nothing in it is open.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let store = Arc::new(Mutex::new(Store::open(&dirs.data).unwrap()));
        let service = SettingsService::new(Arc::clone(&store));
        let told = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&told);
        service.on_change(move |settings| seen.lock().unwrap().push(settings.clone()));
        Self {
            store,
            service,
            told,
            dirs,
        }
    }

    fn told(&self) -> Vec<HostSettings> {
        std::mem::take(&mut *self.told.lock().unwrap())
    }

    fn stored(&self) -> HostSettings {
        read(self.store.lock().unwrap().connection()).unwrap()
    }

    fn raw(&self, key: &str, value: &str) {
        self.store
            .lock()
            .unwrap()
            .connection()
            .execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, value],
            )
            .unwrap();
    }

    fn path(&self, name: &str) -> String {
        self.dirs.root().join(name).display().to_string()
    }

    fn refusal(&self, patch: HostSettingsPatch) -> String {
        let before = self.stored();
        let err = self
            .service
            .write(&patch)
            .expect_err("the patch is refused");
        assert_eq!(self.stored(), before, "a refused patch writes nothing");
        assert!(self.told().is_empty(), "a refused patch tells nobody");
        err.to_string()
    }
}

#[test]
fn refuses_a_malformed_value_with_the_validators_sentence_and_keeps_what_was_stored() {
    let world = World::new();
    world
        .service
        .write(&HostSettingsPatch {
            transcript_archive_max_bytes: Some(2048),
            ..Default::default()
        })
        .unwrap();
    world.told();

    let refused = world.refusal(HostSettingsPatch {
        transcript_archive_max_bytes: Some(999),
        ..Default::default()
    });
    assert_eq!(
        refused,
        "settings rejected: transcriptArchiveMaxBytes: expected 1024 to 68719476736, got 999"
    );
    assert_eq!(world.stored().transcript_archive_max_bytes, 2048);
}

#[test]
fn a_patch_with_one_bad_value_writes_none_of_its_good_ones() {
    let world = World::new();
    let refused = world.refusal(HostSettingsPatch {
        scan_roots: Some(vec![world.path("projects")]),
        terminal_shell: Some(Some("pwsh.exe".into())),
        ..Default::default()
    });
    assert_eq!(
        refused,
        "settings rejected: terminalShell: expected an absolute path, got \"pwsh.exe\""
    );
    assert!(world.stored().scan_roots.is_empty());
}

#[test]
fn each_value_is_refused_in_its_own_sentence() {
    let world = World::new();
    let projects = world.path("projects");
    let cases: Vec<(HostSettingsPatch, &str)> = vec![
        (
            HostSettingsPatch {
                scan_roots: Some(vec![projects.clone(), "relative/root".into()]),
                ..Default::default()
            },
            "scanRoots: expected an absolute path, got \"relative/root\"",
        ),
        (
            HostSettingsPatch {
                scan_roots: Some(vec!["  ".into()]),
                ..Default::default()
            },
            "scanRoots: expected every root to be a path, got \"  \"",
        ),
        (
            HostSettingsPatch {
                pinned_projects: Some(vec![projects.clone(), projects.to_uppercase()]),
                ..Default::default()
            },
            "twice",
        ),
        (
            HostSettingsPatch {
                pinned_projects: Some(vec![String::new()]),
                ..Default::default()
            },
            "pinnedProjects: expected every pin to be a path, got \"\"",
        ),
        (
            HostSettingsPatch {
                pinned_projects: Some(
                    (0..=PINNED_PROJECTS_MAX)
                        .map(|n| world.path(&format!("p{n}")))
                        .collect(),
                ),
                ..Default::default()
            },
            "pinnedProjects: expected at most 200 projects, got 201",
        ),
        (
            HostSettingsPatch {
                first_run_completed_at: Some(Some("yesterday".into())),
                ..Default::default()
            },
            "firstRunCompletedAt: expected an ISO timestamp or null, got \"yesterday\"",
        ),
        (
            HostSettingsPatch {
                backend_paths: Some([(BackendId::claude_code(), "claude".to_owned())].into()),
                ..Default::default()
            },
            "backendPaths: expected an absolute path, got \"claude\" for claude-code",
        ),
        (
            HostSettingsPatch {
                terminal_shell: Some(Some(String::new())),
                ..Default::default()
            },
            "terminalShell: expected an absolute path or null, got \"\"",
        ),
        (
            HostSettingsPatch {
                transcript_archive_max_bytes: Some(64 * 1024 * 1024 * 1024 + 1),
                ..Default::default()
            },
            "transcriptArchiveMaxBytes: expected 1024 to 68719476736, got 68719476737",
        ),
    ];
    for (patch, expected) in cases {
        let refused = world.refusal(patch);
        assert!(refused.starts_with("settings rejected: "), "{refused}");
        assert!(
            refused.contains(expected),
            "{refused} does not say {expected}"
        );
    }
}

#[test]
fn every_listener_is_told_the_whole_settings_after_each_change() {
    let world = World::new();
    let roots = vec![world.path("projects")];
    let after = world
        .service
        .write(&HostSettingsPatch {
            scan_roots: Some(roots.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(after.scan_roots, roots);
    let after_second = world
        .service
        .write(&HostSettingsPatch {
            session_mcp: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(world.told(), vec![after, after_second.clone()]);
    assert_eq!(
        after_second.scan_roots, roots,
        "a patch leaves the rest alone"
    );
    assert!(!after_second.session_mcp);
    assert_eq!(world.service.read().unwrap(), after_second);
}

#[test]
fn a_nullable_setting_sent_as_null_is_cleared_and_one_left_out_is_kept() {
    let world = World::new();
    let shell = world.path("shell");
    world
        .service
        .write(&HostSettingsPatch {
            terminal_shell: Some(Some(shell.clone())),
            first_run_completed_at: Some(Some("2026-10-28T10:00:00.000Z".into())),
            ..Default::default()
        })
        .unwrap();
    let cleared = world
        .service
        .write(&HostSettingsPatch {
            terminal_shell: Some(None),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(cleared.terminal_shell, None);
    assert_eq!(
        cleared.first_run_completed_at.as_deref(),
        Some("2026-10-28T10:00:00.000Z")
    );
}

#[test]
fn a_new_store_reads_as_the_defaults() {
    let world = World::new();
    assert_eq!(world.stored(), defaults());
    let defaults = defaults();
    assert!(defaults.browser_mcp && defaults.session_mcp);
    assert!(!defaults.browser_mcp_local_only && !defaults.restore_without_asking);
    assert_eq!(defaults.transcript_archive_max_bytes, 1024 * 1024 * 1024);
}

#[test]
fn the_agents_settings_default_to_on_with_4_children_8_on_the_host_depth_2_and_16_starts() {
    let world = World::new();
    let settings = world.stored();
    assert!(settings.session_agents);
    assert_eq!(settings.agent_children_per_parent, 4);
    assert_eq!(settings.agent_sessions_per_host, 8);
    assert_eq!(settings.agent_depth, 2);
    assert_eq!(settings.agent_starts_per_parent, 16);
}

#[test]
fn an_agent_heavy_per_host_an_earlier_release_stored_is_ignored_and_left_as_it_is() {
    let world = World::new();
    // What an earlier release kept, at any value, good or not.
    for value in ["3", "0", "{ not json"] {
        world.raw("agentHeavyPerHost", value);
        assert_eq!(world.stored(), defaults(), "agentHeavyPerHost {value}");
    }

    let written = world
        .service
        .write(&HostSettingsPatch {
            session_mcp: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert!(!written.session_mcp);
    let stored: String = world
        .store
        .lock()
        .unwrap()
        .connection()
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'agentHeavyPerHost'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, "{ not json", "a write leaves it alone");
}

#[test]
fn the_update_check_is_on_until_turned_off_and_a_value_it_cannot_read_is_on() {
    let world = World::new();
    assert!(world.stored().update_check);

    let written = world
        .service
        .write(&HostSettingsPatch {
            update_check: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert!(!written.update_check);
    assert_eq!(world.told(), vec![written.clone()]);
    assert_eq!(world.stored(), written, "a later read finds what was kept");

    world.raw("updateCheck", "\"no\"");
    assert!(
        world.stored().update_check,
        "an unreadable row keeps the default"
    );
}

#[test]
fn the_default_agent_cli_is_claude_code_until_set_and_takes_any_agent_id_but_the_shell() {
    let world = World::new();
    assert_eq!(world.stored().default_backend, BackendId::claude_code());

    let written = world
        .service
        .write(&HostSettingsPatch {
            default_backend: Some(BackendId::new("codex")),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(written.default_backend, BackendId::new("codex"));
    assert_eq!(world.told(), vec![written.clone()]);
    assert_eq!(world.stored(), written, "a later read finds what was kept");

    for (bad, says) in [
        (
            "shell",
            "expected a program, got \"shell\", the plain shell",
        ),
        ("", "expected a program's id, got \"\""),
        ("-codex", "expected a program's id, got \"-codex\""),
        ("co dex", "expected a program's id, got \"co dex\""),
    ] {
        let refusal = world.refusal(HostSettingsPatch {
            default_backend: Some(BackendId::new(bad)),
            ..Default::default()
        });
        assert!(
            refusal.contains(&format!("defaultBackend: {says}")),
            "{bad:?}: {refusal}"
        );
    }

    for unreadable in ["42", "\"shell\"", "\"co dex\""] {
        world.raw("defaultBackend", unreadable);
        assert_eq!(
            world.stored().default_backend,
            BackendId::claude_code(),
            "{unreadable} keeps the default"
        );
    }
}

#[test]
fn sharing_pages_is_off_until_turned_on() {
    let world = World::new();
    assert!(!world.stored().share_pages);
    let written = world
        .service
        .write(&HostSettingsPatch {
            share_pages: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert!(written.share_pages);
    assert_eq!(world.stored(), written, "a later read finds what was kept");
    world.told();
    world.raw("sharePages", "\"yes\"");
    assert_eq!(world.stored(), defaults());
}

#[test]
fn voice_typing_is_off_until_turned_on_and_keeps_the_users_own_words() {
    let world = World::new();
    assert!(!world.stored().speech);
    assert!(!world.stored().speech_cleanup);
    assert!(world.stored().speech_words.is_empty());
    let words = vec![SpeechWord {
        word: "Trackr".into(),
        heard: vec!["tracker".into()],
        what: None,
    }];
    let written = world
        .service
        .write(&HostSettingsPatch {
            speech: Some(true),
            speech_cleanup: Some(true),
            speech_words: Some(words.clone()),
            ..Default::default()
        })
        .unwrap();
    assert!(written.speech);
    assert!(written.speech_cleanup);
    assert_eq!(written.speech_words, words);
    assert_eq!(world.stored(), written, "a later read finds what was kept");
    world.told();

    let long = "x".repeat(SPEECH_WORD_LETTERS_MAX + 1);
    for refused in [
        vec![SpeechWord::default()],
        vec![SpeechWord {
            word: long.clone(),
            ..SpeechWord::default()
        }],
        vec![SpeechWord {
            word: "Trackr".into(),
            heard: vec![" ".into()],
            what: None,
        }],
        vec![SpeechWord {
            word: "Trackr".into(),
            heard: vec!["tracker".into(); SPEECH_WORD_HEARD_MAX + 1],
            what: None,
        }],
        vec![words[0].clone(); SPEECH_WORDS_MAX + 1],
    ] {
        let patch = HostSettingsPatch {
            speech_words: Some(refused),
            ..Default::default()
        };
        assert!(world.service.write(&patch).is_err());
    }
    assert_eq!(world.stored(), written, "a refused list changes nothing");
}

#[test]
fn local_models_are_automatic_until_something_is_set_and_can_be_so_again() {
    let world = World::new();
    let settings = world.stored();
    assert!(settings.local_model_folders.is_empty());
    assert_eq!(settings.local_model_card, "automatic");
    assert_eq!(settings.local_model_memory_limit, None);
    assert!(settings.local_model_servers.is_empty());
    let folder = std::env::temp_dir().to_string_lossy().into_owned();
    let written = world
        .service
        .write(&HostSettingsPatch {
            local_model_folders: Some(vec![folder.clone()]),
            local_model_card: Some("a-card-2".into()),
            local_model_memory_limit: Some(Some(8 << 30)),
            local_model_program_folder: Some(Some(folder.clone())),
            local_model_program: Some(Some(folder.clone())),
            local_model_servers: Some(vec!["http://10.0.0.4:8000/v1".into()]),
            local_model_preset: Some(Some(folder.clone())),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(written.local_model_folders, std::slice::from_ref(&folder));
    assert_eq!(world.stored(), written, "a later read finds what was kept");
    world.told();
    for patch in [
        HostSettingsPatch {
            local_model_folders: Some(vec!["models".into()]),
            ..Default::default()
        },
        HostSettingsPatch {
            local_model_folders: Some(vec![folder.clone(), folder.to_uppercase()]),
            ..Default::default()
        },
        HostSettingsPatch {
            local_model_card: Some("A Card".into()),
            ..Default::default()
        },
        HostSettingsPatch {
            local_model_memory_limit: Some(Some(5)),
            ..Default::default()
        },
        HostSettingsPatch {
            local_model_program_folder: Some(Some("llama".into())),
            ..Default::default()
        },
        HostSettingsPatch {
            local_model_program: Some(Some("llama-server".into())),
            ..Default::default()
        },
        HostSettingsPatch {
            local_model_preset: Some(Some("models.ini".into())),
            ..Default::default()
        },
    ] {
        assert!(world.service.write(&patch).is_err(), "{patch:?}");
    }
    let cleared = world
        .service
        .write(&HostSettingsPatch {
            local_model_memory_limit: Some(None),
            local_model_program_folder: Some(None),
            local_model_program: Some(None),
            local_model_preset: Some(None),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(cleared.local_model_memory_limit, None);
    assert_eq!(cleared.local_model_program_folder, None);
    assert_eq!(cleared.local_model_program, None);
    assert_eq!(cleared.local_model_preset, None);
}

#[test]
fn a_model_servers_address_is_bare_and_there_once_and_is_not_repeated_when_refused() {
    let world = World::new();
    let write = |servers: &[&str]| {
        let patch = HostSettingsPatch {
            local_model_servers: Some(servers.iter().map(|&server| server.into()).collect()),
            ..Default::default()
        };
        world.service.write(&patch).map_err(|err| err.to_string())
    };
    let taken = [
        "http://localhost:8000",
        "https://models.example/v1/",
        "http://models.example",
        "http://models.example/team",
    ];
    assert_eq!(write(&taken).unwrap().local_model_servers, taken);
    for refused in [
        &["localhost:8000"][..],
        &["ftp://models.example"],
        &["http://me:secret@models.example"],
        &["http://models.example/?key=secret"],
        &[" http://models.example"],
        &["http://models.example", "HTTP://Models.example/"],
        &["http://models.example", "http://models.example:80/v1"],
    ] {
        let why = write(refused).unwrap_err();
        assert!(!why.contains("secret"), "{why}");
    }
    assert_eq!(world.stored().local_model_servers, taken);
}

#[test]
fn being_reached_from_anywhere_is_off_until_turned_on_and_keeps_its_port_and_relay() {
    let world = World::new();
    let settings = world.stored();
    assert!(!settings.reach_anywhere);
    assert_eq!(
        (settings.reach_ssh_port, settings.reach_relay.as_str()),
        (22, "")
    );

    let written = world
        .service
        .write(&HostSettingsPatch {
            reach_anywhere: Some(true),
            reach_ssh_port: Some(2222),
            reach_relay: Some("https://relay.example".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(written.reach_anywhere);
    assert_eq!(world.stored(), written, "a later read finds what was kept");
    world.told();

    let refused = world.refusal(HostSettingsPatch {
        reach_ssh_port: Some(0),
        reach_relay: Some("https://me:hunter2@relay.example".into()),
        ..Default::default()
    });
    assert_eq!(
        refused,
        "settings rejected: reachSshPort: expected 1 to 65535, got 0; \
         reachRelay: expected a relay's https:// address"
    );

    // What another build wrote and this one cannot use reads as not set.
    for (key, value) in [
        ("reachAnywhere", "\"yes\""),
        ("reachSshPort", "0"),
        ("reachRelay", "\"relay.example\""),
    ] {
        world.raw(key, value);
    }
    assert_eq!(world.stored(), defaults());
}

#[test]
fn a_phone_is_told_of_every_response_and_only_while_it_is_used_until_that_is_changed() {
    let world = World::new();
    world.raw("notifyDefault", "\"loud\"");
    assert_eq!(world.stored().notify_default, NotifyLevel::Every);
    assert!(!world.stored().notify_from_computer);
    let patch = HostSettingsPatch {
        notify_default: Some(NotifyLevel::NeedsMe),
        notify_from_computer: Some(true),
        ..Default::default()
    };
    let written = world.service.write(&patch).unwrap();
    assert_eq!(written.notify_default, NotifyLevel::NeedsMe);
    assert!(written.notify_from_computer);
    assert_eq!(world.stored(), written);
}

#[test]
fn the_push_relay_is_flotis_until_another_https_address_is_given() {
    let world = World::new();
    assert_eq!(world.stored().push_relay, "https://push.floti.dev");
    let own = |relay: &str| HostSettingsPatch {
        push_relay: Some(relay.into()),
        ..Default::default()
    };
    let written = world
        .service
        .write(&own("https://push.example.com"))
        .unwrap();
    assert_eq!(written.push_relay, "https://push.example.com");
    assert_eq!(world.stored(), written);
    world.told();
    for bad in ["", "https://me:hunter2@push.example.com"] {
        assert_eq!(
            world.refusal(own(bad)),
            "settings rejected: pushRelay: expected a relay's https:// address"
        );
    }
    world.raw("pushRelay", "\"http://push.example.com\"");
    assert_eq!(world.stored(), defaults());
}

#[test]
fn the_command_children_limit_defaults_to_4_and_is_kept_apart_from_the_agent_limits() {
    let world = World::new();
    assert_eq!(world.stored().agent_commands_per_parent, 4);

    let written = world
        .service
        .write(&HostSettingsPatch {
            agent_commands_per_parent: Some(7),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(written.agent_commands_per_parent, 7);
    assert_eq!(world.told(), vec![written.clone()]);
    assert_eq!(world.stored(), written, "a later read finds what was kept");
    assert_eq!(
        (
            written.agent_children_per_parent,
            written.agent_sessions_per_host,
            written.agent_depth,
            written.agent_starts_per_parent
        ),
        (4, 8, 2, 16),
        "no agent limit moved"
    );
}

#[test]
fn a_new_limit_is_kept_reported_to_every_listener_and_read_by_the_next_judge() {
    let world = World::new();
    let written = world
        .service
        .write(&HostSettingsPatch {
            session_agents: Some(false),
            agent_children_per_parent: Some(2),
            agent_sessions_per_host: Some(5),
            agent_depth: Some(3),
            agent_starts_per_parent: Some(40),
            ..Default::default()
        })
        .unwrap();
    assert!(!written.session_agents);
    assert_eq!(
        (
            written.agent_children_per_parent,
            written.agent_sessions_per_host,
            written.agent_depth,
            written.agent_starts_per_parent
        ),
        (2, 5, 3, 40)
    );
    assert_eq!(world.told(), vec![written.clone()]);
    assert_eq!(world.stored(), written, "a later read finds what was kept");

    // One limit at a time: the rest stay as they were.
    let depth = world
        .service
        .write(&HostSettingsPatch {
            agent_depth: Some(1),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(depth.agent_depth, 1);
    assert_eq!(depth.agent_children_per_parent, 2);
    assert!(!depth.session_agents);
}

#[test]
fn a_limit_outside_its_range_is_refused_in_its_own_sentence_and_writes_nothing() {
    let world = World::new();
    for (patch, sentence) in [
        (
            HostSettingsPatch {
                agent_children_per_parent: Some(0),
                ..Default::default()
            },
            "agentChildrenPerParent: expected 1 to 32, got 0",
        ),
        (
            HostSettingsPatch {
                agent_sessions_per_host: Some(129),
                ..Default::default()
            },
            "agentSessionsPerHost: expected 1 to 128, got 129",
        ),
        (
            HostSettingsPatch {
                agent_depth: Some(9),
                ..Default::default()
            },
            "agentDepth: expected 1 to 8, got 9",
        ),
        (
            HostSettingsPatch {
                agent_starts_per_parent: Some(0),
                ..Default::default()
            },
            "agentStartsPerParent: expected 1 to 1000, got 0",
        ),
        (
            HostSettingsPatch {
                agent_commands_per_parent: Some(33),
                ..Default::default()
            },
            "agentCommandsPerParent: expected 1 to 32, got 33",
        ),
    ] {
        assert_eq!(
            world.refusal(patch),
            format!("settings rejected: {sentence}")
        );
    }
    assert_eq!(world.stored(), defaults());
}

#[test]
fn an_unreadable_or_out_of_range_agents_row_keeps_its_default() {
    let world = World::new();
    world.raw("sessionAgents", "\"yes\"");
    world.raw("agentChildrenPerParent", "0");
    world.raw("agentSessionsPerHost", "{ not json");
    world.raw("agentDepth", "99");
    world.raw("agentStartsPerParent", "30");
    world.raw("agentCommandsPerParent", "0");
    let settings = world.stored();
    assert_eq!(
        settings.agent_commands_per_parent, 4,
        "0 is below the range"
    );
    assert!(settings.session_agents, "a string is not a boolean");
    assert_eq!(
        settings.agent_children_per_parent, 4,
        "0 is below the range"
    );
    assert_eq!(settings.agent_sessions_per_host, 8);
    assert_eq!(settings.agent_depth, 2, "99 is above the range");
    assert_eq!(settings.agent_starts_per_parent, 30, "a good row is read");
}

#[test]
fn an_unreadable_row_falls_back_to_its_default_and_the_rest_still_load() {
    let world = World::new();
    let roots = vec![world.path("projects")];
    world.raw("scanRoots", &serde_json::to_string(&roots).unwrap());
    world.raw("pinnedProjects", "{ not json");
    world.raw("browserMcp", "\"false\"");
    world.raw("theme", "\"dark\"");
    let settings = world.stored();
    assert_eq!(settings.scan_roots, roots);
    assert!(settings.pinned_projects.is_empty());
    assert!(settings.browser_mcp, "a string is not a boolean");
}

#[test]
fn todays_claude_path_reads_as_claude_codes_until_backend_paths_are_written() {
    let world = World::new();
    let picked = world.path("bin/claude");
    world.raw("claudePath", &serde_json::to_string(&picked).unwrap());
    assert_eq!(
        world.stored().backend_paths,
        [(BackendId::claude_code(), picked.clone())].into()
    );

    world
        .service
        .write(&HostSettingsPatch {
            backend_paths: Some(BTreeMap::new()),
            ..Default::default()
        })
        .unwrap();
    assert!(world.stored().backend_paths.is_empty());
}

#[test]
fn pins_keep_their_order_and_one_whose_folder_is_gone_is_kept() {
    let world = World::new();
    let pins = vec![world.path("alpha"), world.path("unplugged/tools")];
    world
        .service
        .write(&HostSettingsPatch {
            pinned_projects: Some(pins.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(world.stored().pinned_projects, pins);
}
