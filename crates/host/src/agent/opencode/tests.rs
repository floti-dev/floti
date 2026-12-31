//! OpenCode's launch as Floti composes it, and what it makes of the program it
//! finds. OpenCode run as a session, as the fake, is driven by the contract
//! suite and `tests/it/fake_opencode.rs`.

use std::path::Path;

use floti_protocol::channels::sessions::EffortLevel;
use serde_json::{Value, json};

use super::*;
use crate::agent::availability::{Availability, availability, presence};
use crate::agent::first_message;
use crate::agent::guidance::HOLDS_THE_TURN;
use crate::agent::local::{LOCAL_KEY_ENV, LocalModelGiven, Thinking};
use crate::agent::rules::PathStyle;
use crate::agent_tools::DirectAccess;
use crate::testkit::{FakeOpenCode, TestDirs};
use crate::workspace::setup::backend_status;

fn launch_folder(dirs: &TestDirs) -> LaunchFolder {
    LaunchFolder::create(&dirs.folder("floti data")).unwrap()
}

fn launch_with(
    fake: &FakeOpenCode,
    dirs: &TestDirs,
    prompt: Option<&str>,
    composition: Composition,
) -> Result<Launch> {
    fake.backend().launch(
        &LaunchRequest {
            folder: dirs.folder("my project"),
            name: "a session".into(),
            prompt: prompt.map(str::to_owned),
            composition,
        },
        &launch_folder(dirs),
    )
}

fn json_env(launch: &Launch, name: &str) -> Value {
    let mut found = launch.spec.env.iter().filter(|(key, _)| key == name);
    let (_, value) = found.next().unwrap_or_else(|| panic!("{name}"));
    assert!(found.next().is_none(), "{name} once");
    serde_json::from_str(value.to_str().unwrap()).unwrap()
}

/// The arguments given to OpenCode itself, after the script Node runs.
fn args(launch: &Launch) -> Vec<&str> {
    let all: Vec<&str> = launch
        .spec
        .args
        .iter()
        .map(|arg| arg.to_str().unwrap())
        .collect();
    let first = all.iter().position(|arg| *arg == "--standalone").unwrap();
    all[first..].to_vec()
}

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).unwrap().count()
}

#[test]
fn a_launch_is_a_config_and_a_plugin_of_its_own_and_writes_nothing_of_the_users() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    let composition = Composition {
        model: Some("openrouter/anthropic/claude-demo".into()),
        effort: Some(EffortLevel::new("high")),
        ..Composition::default()
    };
    let launch = launch_with(&fake, &dirs, Some("read it\n\"twice\""), composition).unwrap();

    let id = launch.spec.conversation_id.as_deref().unwrap();
    assert!(id.starts_with("ses_") && id.len() == 36, "{id}");
    assert_eq!(args(&launch), ["--standalone", "--session", id]);
    assert_eq!(launch.first_message.as_deref(), Some("read it\n\"twice\""));
    let folder = launch.spec.launch_folder.as_deref().unwrap();
    let config = json_env(&launch, CONFIG_ENV);
    assert_eq!(config["automations"], false);
    assert_eq!(
        config["permissions"],
        json!([{ "action": "*", "resource": "*", "effect": "ask" }])
    );
    let [plugin] = config["plugins"].as_array().unwrap().as_slice() else {
        panic!("{config}");
    };
    let package = Path::new(plugin["package"].as_str().unwrap());
    assert!(package.starts_with(folder), "{}", package.display());
    assert_eq!(
        std::fs::read_to_string(package.join("index.ts")).unwrap(),
        plugin::PLUGIN
    );
    assert_eq!(
        plugin["options"],
        json!({
            "folder": folder,
            "sessionID": id,
            "reopened": false,
            "servers": [],
            "pinned": [],
            "model": { "providerID": "openrouter", "id": "anthropic/claude-demo" },
            "effort": "high",
        })
    );
    assert_eq!(
        json_env(&launch, CONFIG_ENV)["agents"],
        json!({ "title": { "model": "openrouter/anthropic/claude-demo" } })
    );
    assert_eq!(
        json_env(&launch, SCREEN_CONFIG_ENV),
        json!({
            "tabs": { "mode": "off" },
            "keybinds": { "session.interrupt": "escape,ctrl+]" },
        })
    );
    assert_eq!(fake.asked(), ["--version"]);
    assert_eq!(files_in(fake.dir()), 1, "its log of what it was asked");
    assert_eq!(files_in(&dirs.folder("my project")), 0);
}

#[test]
fn flotis_tools_are_servers_of_the_launchs_config_and_the_token_is_only_in_a_variable() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    let families = [("floti-agents", "agents"), ("floti-sessions", "sessions")];
    let composition = Composition {
        agent_tools: families
            .map(|(name, path)| AgentToolServer {
                name: name.into(),
                url: format!("http://127.0.0.1:4100/mcp/{path}"),
                token: "secret-token".into(),
                ..AgentToolServer::default()
            })
            .into(),
        ..Composition::default()
    };
    let launch = launch_with(&fake, &dirs, None, composition).unwrap();
    let config = json_env(&launch, CONFIG_ENV);
    let servers = config["mcp"]["servers"].as_object().unwrap();
    assert_eq!(servers.len(), 2);
    assert_eq!(
        config["plugins"][0]["options"]["servers"],
        json!(["floti-agents", "floti-sessions"])
    );
    assert_eq!(
        servers["floti-agents"],
        json!({
            "type": "remote",
            "url": "http://127.0.0.1:4100/mcp/agents",
            "headers": { "Authorization": "Bearer {env:FLOTI_AGENT_TOKEN}" },
            "oauth": false,
            "codemode": true,
            "pool": false,
        })
    );
    let named: Vec<_> = launch
        .spec
        .env
        .iter()
        .filter(|(_, value)| value.to_string_lossy().contains("secret-token"))
        .map(|(name, _)| name.to_str().unwrap())
        .collect();
    assert_eq!(named, ["FLOTI_AGENT_TOKEN"]);
    assert!(!args(&launch).iter().any(|arg| arg.contains("secret")));

    let without = launch_with(&fake, &dirs, None, Composition::default()).unwrap();
    assert!(json_env(&without, CONFIG_ENV)["mcp"].is_null());
    assert_eq!(fake.backend().waiting_guidance(), HOLDS_THE_TURN);
}

#[test]
fn what_opencode_reads_itself_is_not_composed_and_the_rest_is_named_in_the_config() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    let write = |folder: &Path, name: &str, text: &str| {
        let file = folder.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    let elsewhere = dirs.folder("shared tools");
    write(&elsewhere, "AGENTS.md", "# tools rules");
    write(
        &elsewhere,
        ".agents/skills/plan/SKILL.md",
        "---\nname: plan\ndescription: Plan.\n---\n",
    );
    let project = dirs.folder("my project");
    write(&project, "AGENTS.md", "# project rules");
    write(&project, "CLAUDE.md", "# claude rules");
    // Found by OpenCode itself.
    write(
        &project,
        ".agents/skills/ship/SKILL.md",
        "---\nname: ship\ndescription: Ship.\n---\n",
    );
    let composition = Composition {
        overlays: vec![elsewhere.clone(), project],
        artifacts_skill: true,
        ..Composition::default()
    };
    let launch = launch_with(&fake, &dirs, None, composition).unwrap();
    assert!(launch.composed_instructions && launch.not_taken.is_empty());

    let config = json_env(&launch, CONFIG_ENV);
    let [file] = config["instructions"].as_array().unwrap().as_slice() else {
        panic!("{config}");
    };
    let text = std::fs::read_to_string(file.as_str().unwrap()).unwrap();
    assert_eq!(text.matches("# tools rules").count(), 1, "{text}");
    assert_eq!(text.matches("# claude rules").count(), 1, "{text}");
    assert!(!text.contains("# project rules"), "{text}");

    let skills: Vec<&Path> = config["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|folder| Path::new(folder.as_str().unwrap()))
        .collect();
    let folder = launch.spec.launch_folder.as_deref().unwrap();
    assert_eq!(
        skills,
        [
            elsewhere.join(".agents/skills").as_path(),
            &folder.join(shipped_skills::artifacts_folder()),
        ]
    );
    assert!(json_env(&launch, CONFIG_ENV)["mcp"].is_null());
}

/// Beside this, OpenCode shows the model each family's name and instructions.
#[test]
fn what_floti_adds_to_a_plain_session_is_within_its_budget() {
    let dirs = TestDirs::new();
    let text = FakeOpenCode::install(&dirs)
        .backend()
        .floti_instructions(&first_message::plain_session())
        .expect("Floti's sections");
    // 900 tokens of 4.3 characters.
    first_message::within(3_870, &[&text, &first_message::skill()]);
}

#[test]
fn a_first_message_is_the_hosts_to_type_in_a_new_session_and_a_reopened_one() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    let with = |prompt| launch_with(&fake, &dirs, prompt, Composition::default()).unwrap();
    let launch = with(Some("--version"));
    assert_eq!(launch.first_message.as_deref(), Some("--version"));
    assert_eq!(args(&launch).len(), 3);
    let plugin = &json_env(&launch, CONFIG_ENV)["plugins"][0]["options"];
    assert_eq!(plugin["reopened"], false);
    assert_eq!(with(Some(" \n")).first_message, None);
    assert_eq!(with(None).first_message, None);

    let request = ResumeRequest {
        conversation_id: "ses_before".into(),
        folder: dirs.folder("my project"),
        prompt: Some("go on".into()),
        composition: Composition::default(),
    };
    let launch = fake
        .backend()
        .resume(&request, &launch_folder(&dirs))
        .unwrap();
    assert_eq!(args(&launch), ["--standalone", "--session", "ses_before"]);
    assert_eq!(launch.spec.conversation_id.as_deref(), Some("ses_before"));
    assert_eq!(launch.first_message.as_deref(), Some("go on"));
    let plugin = &json_env(&launch, CONFIG_ENV)["plugins"][0]["options"];
    assert_eq!(plugin["reopened"], true);
}

#[test]
fn a_model_named_without_its_provider_is_refused() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    for named in ["gpt-demo", "/gpt-demo", "openai/"] {
        let composition = Composition {
            model: Some(named.into()),
            ..Composition::default()
        };
        let refused = launch_with(&fake, &dirs, None, composition).unwrap_err();
        assert!(refused.to_string().contains(named), "{refused}");
    }
}

/// The config of the file `launch` names, or `None` where it names none.
fn config_file(launch: &Launch) -> Option<Value> {
    let mut named = (launch.spec.env.iter()).filter(|(name, _)| name == CONFIG_FILE_ENV);
    let (_, file) = named.next()?;
    assert!(named.next().is_none(), "it is named once");
    let text = std::fs::read_to_string(file).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

/// A launch beside the local model `one`, or on it.
fn beside_local(on_it: bool) -> Composition {
    let one = LocalModelGiven {
        id: "org/one:Q4".into(),
        name: "One".into(),
        context: 8192,
        pictures: false,
        thinking: Thinking {
            switch: true,
            levels: false,
            by_effort: false,
        },
        responses: true,
    };
    Composition {
        model: on_it.then(|| format!("local/{}", one.id)),
        effort: on_it.then(|| EffortLevel::new("high")),
        local_models: Some(DirectAccess {
            url: "http://127.0.0.1:9/local-models".into(),
            token: "the-token".into(),
        }),
        local_model: on_it.then(|| one.clone()),
        local_model_list: vec![one],
        ..Composition::default()
    }
}

#[test]
fn every_launch_has_the_local_models_and_one_on_them_names_it_for_all_it_asks() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);

    for on_it in [true, false] {
        let launch = launch_with(&fake, &dirs, None, beside_local(on_it)).unwrap();
        let config = json_env(&launch, CONFIG_ENV);
        assert!(config.get("providers").is_none());
        let file = config_file(&launch).unwrap();
        let provider = &file["providers"]["floti-local"];
        assert_eq!(provider["models"]["org/one:Q4"]["name"], "One");
        assert_eq!(provider["settings"]["apiKey"], "{env:FLOTI_LOCAL_KEY}");
        assert!(!format!("{config}{file}").contains("the-token"));
        let token = launch
            .spec
            .env
            .iter()
            .filter(|(_, value)| value == "the-token");
        let names: Vec<_> = token.map(|(name, _)| name).collect();
        assert_eq!(names, [LOCAL_KEY_ENV]);

        let options = &config["plugins"][0]["options"];
        if on_it {
            let named = "floti-local/org/one:Q4";
            assert_eq!(
                options["model"],
                json!({ "providerID": "floti-local", "id": "org/one:Q4" })
            );
            assert_eq!(options["effort"], "medium");
            assert_eq!(config["agents"]["title"]["model"], named);
            assert!(config["agents"].get("compaction").is_none());
        } else {
            assert!(options.get("model").is_none() && config.get("agents").is_none());
        }
    }
}

#[test]
fn a_launch_has_every_local_model_or_beside_a_config_file_of_the_users_as_many_as_fit() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    let composition = || {
        let mut composition = beside_local(true);
        let one = composition.local_model_list.remove(0);
        let others = (0..999).map(|at| LocalModelGiven {
            id: format!("ollama/some-model-of-somebody:{at}b-instruct"),
            name: format!("some-model-of-somebody:{at}b-instruct"),
            ..one.clone()
        });
        composition.local_model_list = others.chain([one.clone()]).collect();
        composition
    };
    let models = |config: &Value| {
        let models = &config["providers"]["floti-local"]["models"];
        models.as_object().unwrap().clone()
    };

    let launch = launch_with(&fake, &dirs, None, composition()).unwrap();
    assert_eq!(models(&config_file(&launch).unwrap()).len(), 1000);

    let theirs = dirs.folder("theirs").join("opencode.json");
    std::fs::write(&theirs, "{}").unwrap();
    let mut settings = fake.settings();
    let named = (CONFIG_FILE_ENV.into(), theirs.into_os_string());
    settings.env.push(named);
    let request = LaunchRequest {
        folder: dirs.folder("my project"),
        composition: composition(),
        ..LaunchRequest::default()
    };
    let launch = OpenCodeBackend::new(settings)
        .launch(&request, &launch_folder(&dirs))
        .unwrap();
    assert_eq!(config_file(&launch), Some(json!({})), "theirs stays");
    let config = json_env(&launch, CONFIG_ENV);
    let given = models(&config);
    // The one it is on is the last of them all.
    assert!(given.contains_key("org/one:Q4"));
    assert!(given.contains_key("ollama/some-model-of-somebody:0b-instruct"));
    assert!((50..200).contains(&given.len()), "{}", given.len());
    let takes = config.to_string().len();
    assert!((30_000..32_700).contains(&takes), "{takes}");
}

#[test]
fn a_provider_of_the_users_under_flotis_name_is_left_alone() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    let theirs = r#"{ "providers": { "floti-local": {} } }"#;
    std::fs::write(dirs.folder("my project").join("opencode.json"), theirs).unwrap();

    let launch = launch_with(&fake, &dirs, None, beside_local(false)).unwrap();
    assert!(json_env(&launch, CONFIG_ENV).get("providers").is_none());
    assert_eq!(config_file(&launch), None);
    assert!(
        launch
            .spec
            .env
            .iter()
            .all(|(name, _)| name != LOCAL_KEY_ENV)
    );
    let refused = launch_with(&fake, &dirs, None, beside_local(true)).unwrap_err();
    assert!(refused.to_string().contains("floti-local"), "{refused}");
}

#[test]
fn version_1_is_shown_as_too_old_with_how_to_upgrade_and_nothing_more_of_it_is_run() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    fake.report_version("1.14.20");
    let backend = fake.backend();
    // What the disk tells does not say it until something has asked.
    assert_eq!(presence(&backend, None), Availability::Ready);
    assert!(fake.asked().is_empty());

    let found = availability(&backend, None);
    assert_eq!(found.state, Availability::TooOld);
    assert_eq!(presence(&backend, None), Availability::TooOld);
    let reason = found.reason("OpenCode").unwrap();
    assert!(
        reason.contains("1.14.20") && reason.contains("npm install -g @opencode/cli"),
        "{reason}"
    );
    let sentence = "OpenCode 1.14.20 is too old for Floti, which needs 2.7.0 or later. To upgrade, run: npm uninstall -g opencode-ai; npm install -g @opencode/cli";
    let status = backend_status(&backend, None).unwrap();
    assert!(status.installed && !status.tested);
    assert_eq!(status.error.as_deref(), Some(sentence));

    let request = LaunchRequest {
        folder: dirs.folder("my project"),
        prompt: Some("hello".into()),
        ..LaunchRequest::default()
    };
    let refused = backend.launch(&request, &launch_folder(&dirs)).unwrap_err();
    assert_eq!(refused.to_string(), sentence);
    assert_eq!(fake.asked(), ["--version"]);
}

#[test]
fn a_program_that_names_no_version_is_not_started() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    fake.report_version("dev");
    let refused = launch_with(&fake, &dirs, None, Composition::default()).unwrap_err();
    assert!(refused.to_string().contains("which version"), "{refused}");
    assert_eq!(
        availability(&fake.backend(), None).state,
        Availability::Unknown
    );
    // It may be version 1.
    assert!(fake.asked().iter().all(|asked| asked == "--version"));
}

#[test]
fn the_installer_that_put_it_there_is_the_one_that_updates_it() {
    let dirs = TestDirs::new();
    let backend = FakeOpenCode::install(&dirs).backend();
    let own = own_bin_folder(&dirs.home).join("opencode");
    assert_eq!(
        backend.update(Some(&own), ShellFamily::Posix),
        "curl -fsSL https://opencode.ai/v2/install | bash"
    );
    for (path, shell) in [
        (Some(own.as_path()), ShellFamily::PowerShell),
        (Some(Path::new("/usr/bin/opencode")), ShellFamily::Posix),
        (None, ShellFamily::Posix),
    ] {
        assert_eq!(
            backend.update(path, shell),
            "npm uninstall -g opencode-ai; npm install -g @opencode/cli"
        );
    }
}

#[test]
fn its_folders_are_the_users_and_what_moves_them_reaches_every_run() {
    let dirs = TestDirs::new();
    let mut env = dirs.user_env();
    let usual = OpenCodeSettings::from_env(&env).unwrap();
    assert_eq!(usual.config_dir, dirs.home.join(".config").join("opencode"));
    assert!(usual.env.is_empty());
    assert!(usual.search_first.contains(&own_bin_folder(&dirs.home)));

    let moved = dirs.folder("moved data");
    let database = dirs.folder("elsewhere").join("own.db");
    env.vars
        .insert("XDG_DATA_HOME".into(), moved.clone().into_os_string());
    env.vars
        .insert(DATABASE_ENV.into(), database.clone().into_os_string());
    let settings = OpenCodeSettings::from_env(&env).unwrap();
    assert_eq!(settings.env.len(), 2);
    let paths = OpenCodeBackend::new(settings).credential_paths();
    let data = moved.join("opencode");
    for path in [
        data.join("opencode.db"),
        data.join("opencode.db-wal"),
        data.join("auth.json"),
        database,
        dirs.home.join(".config/opencode/service.json"),
    ] {
        assert!(paths.contains(&path), "{}", path.display());
    }
}

#[test]
fn a_picture_is_pasted_by_itself_and_a_stop_is_ordered() {
    let input = FakeOpenCode::install(&TestDirs::new())
        .backend()
        .input()
        .unwrap();
    assert!(input.takes_orders);
    assert!(input.names_a_command("/review"));
    let parts = input
        .pastes(&["/a.png".into()], "look", PathStyle::Posix)
        .unwrap();
    assert_eq!(
        parts,
        [
            ("/a.png".to_owned(), Duration::from_secs(1)),
            ("look".to_owned(), INPUT_PAUSE)
        ]
    );
}

/// Its models are asked for when a client looks, by a run that starts nothing
/// of the user's, and never while there is something of version 1's to convert.
#[test]
fn it_is_asked_nothing_but_its_version_before_version_2_has_run() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    fake.list_models(&["openai/demo", "openrouter/x/demo"]);
    fake.connect(r#"[{"id":"openai","connections":[{"type":"env","name":"A_KEY"}]}]"#);
    let backend = fake.backend();
    let look = || {
        backend.read_choices_ahead();
        backend.choices_read_within(crate::testkit::PATIENCE);
        backend.capabilities().models
    };
    let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let told = Arc::clone(&ran);
    backend.use_whereabouts(Arc::new(move || {
        Ok(crate::agent::Whereabouts {
            ran: told.load(std::sync::atomic::Ordering::Relaxed),
            ..Default::default()
        })
    }));
    fake.write("data/opencode/opencode.db", "version 1's");

    assert!(!backend.reads_choices_at_start());
    assert!(look().is_empty());
    assert_eq!(backend.signed_in().signed_in, Knowable::Unknown);
    assert!(fake.asked().iter().all(|asked| asked == "--version"));

    ran.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(look(), ["openai/demo", "openrouter/x/demo"]);
    assert_eq!(backend.signed_in().signed_in, Knowable::Known(true));
    look();
    let asked = fake.asked();
    let lists = asked.iter().filter(|line| line.starts_with("models"));
    assert_eq!(lists.count(), 1, "{asked:?}");
}

/// How many times it was asked for its models.
fn lists(fake: &FakeOpenCode) -> usize {
    let asked = fake.asked();
    asked
        .iter()
        .filter(|line| line.starts_with("models"))
        .count()
}

#[test]
fn its_models_are_read_again_once_the_database_changed_and_not_before() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    fake.write("state/opencode/latest/tui/kept.json", "{}");
    fake.write("data/opencode/opencode.db", "before");
    fake.list_models(&["opencode/demo"]);
    let backend = fake.backend();
    let look = || {
        backend.read_choices_ahead();
        backend.choices_read_within(crate::testkit::PATIENCE);
        backend.capabilities().models
    };
    assert_eq!(look(), ["opencode/demo"]);
    assert_eq!(look(), ["opencode/demo"]);
    assert_eq!(lists(&fake), 1);

    fake.list_models(&["opencode/demo", "openrouter/x/demo"]);
    fake.write("data/opencode/opencode.db-wal", "a sign-in");
    assert_eq!(look(), ["opencode/demo", "openrouter/x/demo"]);
    look();
    assert_eq!(lists(&fake), 2);
}

#[test]
fn its_sign_in_is_the_users_own_run_and_its_models_are_read_again_after_it() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    fake.list_models(&["opencode/demo"]);
    fake.write("data/opencode/opencode.db", "version 1's");
    let backend = fake.backend();
    assert!(backend.capabilities().connects_providers);

    let sign_in = backend.provider_sign_in().expect("it has one");
    let command = sign_in.command().unwrap();
    let tail: Vec<_> = command.args.iter().rev().take(2).rev().collect();
    assert_eq!(tail, ["auth", "login"]);
    assert_eq!(command.folder, dirs.home);
    assert!(command.env.iter().all(|(name, _)| name != CONFIG_ENV));
    assert_eq!(lists(&fake), 0, "nothing is run for the command alone");

    sign_in.ended();
    backend.choices_read_within(crate::testkit::PATIENCE);
    assert_eq!(backend.capabilities().models, ["opencode/demo"]);
}

/// Version 1 has the same commands, and is asked neither.
#[test]
fn version_1_is_asked_for_neither_its_models_nor_its_sign_ins() {
    let dirs = TestDirs::new();
    let fake = FakeOpenCode::install(&dirs);
    fake.report_version("1.14.20");
    let backend = fake.backend();
    backend.read_choices_ahead();
    backend.choices_read_within(crate::testkit::PATIENCE);
    assert!(backend.models().is_empty());
    assert_eq!(backend.signed_in().signed_in, Knowable::Unknown);
    assert!(fake.asked().iter().all(|asked| asked == "--version"));
}
