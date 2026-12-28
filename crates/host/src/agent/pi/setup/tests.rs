use std::path::PathBuf;

use super::*;
use crate::testkit::TestDirs;

const MODELS: &str = r#"{
  // The laptop's.
  "providers": {
    "ollama": {
      "baseUrl": "http://localhost:11434/v1",
      "api": "openai-completions",
      "apiKey": "sk-written-down",
      "headers": { "x-team": "sk-in-a-header" },
      "models": [
        { "id": "small", "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 } }, // quick
        { "id": "large", "contextWindow": 32768 },
        { "type": "image", "id": "pictures", "api": "x" }
      ]
    },
    "anthropic": { "apiKey": "$ANTHROPIC_API_KEY" }
  }
}
"#;

struct Pi {
    folder: PathBuf,
    files: SetupFiles,
    _dirs: TestDirs,
}

fn pi() -> Pi {
    let dirs = TestDirs::new();
    let folder = dirs.folder("pi agent");
    Pi {
        files: SetupFiles::new(&folder),
        folder,
        _dirs: dirs,
    }
}

impl Pi {
    fn put(&self, name: &str, text: &str) {
        std::fs::write(self.folder.join(name), text).unwrap();
    }

    fn text(&self, name: &str) -> String {
        std::fs::read_to_string(self.folder.join(name)).unwrap()
    }

    /// The draft a form makes of server `id` before anything is changed.
    fn draft(&self, id: &str) -> PiServerDraft {
        let servers = self.files.read().unwrap().servers;
        let server = servers.into_iter().find(|server| server.id == id).unwrap();
        PiServerDraft {
            id: Some(server.id),
            name: server.name,
            base_url: server.base_url,
            api: server.api,
            key: None,
            developer_role: server.developer_role,
            reasoning_effort: server.reasoning_effort,
            models: server.models,
        }
    }
}

fn model(id: &str) -> PiServerModel {
    PiServerModel {
        id: id.to_owned(),
        context_window: None,
        max_tokens: None,
        reasoning: false,
    }
}

fn on(id: &str, on: bool) -> PiSwitch {
    PiSwitch {
        id: id.to_owned(),
        on,
    }
}

#[test]
fn a_server_is_changed_only_where_it_differs_and_its_key_is_told_to_nobody() {
    let pi = pi();
    pi.put("models.json", MODELS);
    let setup = pi.files.read().unwrap();
    assert_eq!(
        setup.servers.len(),
        1,
        "a provider of Pi's own is no server"
    );
    assert_eq!(setup.servers[0].key, PiKey::Set);
    let told = format!("{setup:?}{}", serde_json::to_string(&setup).unwrap());
    assert!(!told.contains("sk-"), "{told}");

    // Saved as it was, it is not written at all.
    let mut draft = pi.draft("ollama");
    assert!(pi.files.save_server(&draft).unwrap().1.is_none());

    draft.models[0].context_window = Some(8192);
    draft.models.remove(1);
    draft.models.push(model("new"));
    let written = pi.files.save_server(&draft).unwrap().1.unwrap();
    let expected = MODELS
        .replace(
            "\"cacheWrite\": 0 } }",
            "\"cacheWrite\": 0 }, \"contextWindow\": 8192 }",
        )
        .replace(
            "        { \"id\": \"large\", \"contextWindow\": 32768 },\n",
            "",
        )
        .replace(
            "\"api\": \"x\" }\n",
            "\"api\": \"x\" },\n        {\n          \"id\": \"new\"\n        }\n",
        );
    assert_eq!(pi.text("models.json"), expected);

    pi.files.undo(&written).unwrap();
    assert_eq!(pi.text("models.json"), MODELS);
    assert!(
        pi.files
            .undo(&written)
            .unwrap_err()
            .contains("changed since")
    );
}

#[test]
fn a_new_server_gets_an_id_of_its_own_and_goes_where_there_was_no_file() {
    let pi = pi();
    let mut draft = PiServerDraft {
        id: None,
        name: "OpenAI".to_owned(),
        base_url: "http://lab:8000/v1".to_owned(),
        api: OPENAI_API.to_owned(),
        key: Some("$LAB_KEY".to_owned()),
        developer_role: false,
        reasoning_effort: true,
        models: vec![PiServerModel {
            context_window: Some(32768),
            reasoning: true,
            ..model("qwen")
        }],
    };
    let (id, written) = pi.files.save_server(&draft).unwrap();
    assert_eq!(id, "openai-2", "Pi's own is not changed by it");
    assert_eq!(
        pi.text("models.json"),
        r#"{
  "providers": {
    "openai-2": {
      "name": "OpenAI",
      "baseUrl": "http://lab:8000/v1",
      "api": "openai-completions",
      "apiKey": "$LAB_KEY",
      "compat": {
        "supportsDeveloperRole": false
      },
      "models": [
        {
          "id": "qwen",
          "reasoning": true,
          "contextWindow": 32768
        }
      ]
    }
  }
}
"#
    );
    let server = &pi.files.read().unwrap().servers[0];
    let named = PiKey::Variable {
        name: "LAB_KEY".to_owned(),
    };
    assert_eq!(server.key, named);
    pi.files.undo(&written.unwrap()).unwrap();
    assert!(!pi.folder.join("models.json").exists());

    // Pi lists no model of a server without a key, so one is written that
    // stands for none.
    draft.key = Some(String::new());
    pi.files.save_server(&draft).unwrap();
    assert_eq!(pi.files.read().unwrap().servers[0].key, PiKey::None);
    pi.files.remove_server("openai-2").unwrap();
    assert_eq!(pi.files.read().unwrap().servers, []);
}

#[test]
fn a_draft_with_a_key_written_out_or_a_blank_is_refused_and_nothing_is_written() {
    let pi = pi();
    pi.put("models.json", MODELS);
    let draft = pi.draft("ollama");
    let with = |change: fn(&mut PiServerDraft)| {
        let mut draft = draft.clone();
        change(&mut draft);
        let Err(refused) = pi.files.save_server(&draft) else {
            panic!("it was saved");
        };
        refused
    };
    assert!(with(|draft| draft.key = Some("sk-typed".into())).contains("Floti keeps no key"));
    assert!(!with(|draft| draft.key = Some("sk-typed".into())).contains("sk-typed"));
    assert!(with(|draft| draft.name = " ".into()).contains("name"));
    assert!(with(|draft| draft.base_url = "ftp://lab".into()).contains("address"));
    assert!(with(|draft| draft.models[1].id = "small".into()).contains("twice"));
    assert!(with(|draft| draft.models[1].context_window = Some(0)).contains("above 0"));
    assert!(with(|draft| draft.id = Some("gone".into())).contains("any more"));
    assert_eq!(pi.text("models.json"), MODELS);
}

#[test]
fn a_file_pi_ignores_is_told_by_its_line_and_never_written() {
    let pi = pi();
    let broken = "{\n  \"providers\": {\n    \"lab\": { \"baseUrl\": \"\" }\n  }\n}\n";
    pi.put("models.json", broken);
    pi.put("settings.json", "{\n  \"packages\": [],\n}\n");
    let setup = pi.files.read().unwrap();
    let line = |file: &PiFile| file.problem.as_ref().and_then(|problem| problem.line);
    assert_eq!(
        (line(&setup.models_file), line(&setup.settings_file)),
        (Some(3), Some(2))
    );
    assert_eq!(setup.servers, []);

    let draft = PiServerDraft {
        id: None,
        name: "New".into(),
        base_url: "http://lab:1".into(),
        api: OPENAI_API.into(),
        key: None,
        developer_role: true,
        reasoning_effort: true,
        models: Vec::new(),
    };
    let refused = pi.files.save_server(&draft).err().unwrap();
    assert!(
        refused.contains("Line 3") && refused.contains("ignores"),
        "{refused}"
    );
    let patch = PiSettingsPatch {
        favorites: Some(vec!["a".into()]),
        ..PiSettingsPatch::default()
    };
    assert!(pi.files.change(&patch).err().unwrap().contains("Line 2"));
    assert_eq!(pi.text("models.json"), broken);
}

#[test]
fn a_setting_is_changed_beside_the_rest_and_one_back_to_pis_own_leaves_no_trace() {
    let pi = pi();
    let settings = "{\n  \"theme\": \"dark\",\n  \"extensions\": [\n    \"./mine.ts\"\n  ]\n}\n";
    pi.put("settings.json", settings);
    let patch = PiSettingsPatch {
        favorites: Some(vec![" a/b ".into(), "a/b".into(), "openai/*".into()]),
        tools: Some(vec![on("bash", false), on("grep", true)]),
        extensions: Some(vec![on("mcp", false)]),
    };
    pi.files.change(&patch).unwrap().unwrap();
    assert_eq!(
        pi.text("settings.json"),
        r#"{
  "theme": "dark",
  "extensions": [
    "./mine.ts",
    "-builtin:mcp"
  ],
  "enabledModels": [
    "a/b",
    "openai/*"
  ],
  "defaultTools": [
    "-bash",
    "+grep"
  ]
}
"#
    );
    let setup = pi.files.read().unwrap();
    assert_eq!(setup.favorites, ["a/b", "openai/*"]);
    assert!(!setup.extensions[0].on && setup.extensions[1].on);
    let tools: Vec<&str> = setup
        .tools
        .iter()
        .filter(|tool| tool.on)
        .map(|tool| tool.id.as_str())
        .collect();
    assert_eq!(tools, ["read", "edit", "write", "grep"]);

    let back = PiSettingsPatch {
        favorites: Some(Vec::new()),
        tools: Some(vec![on("bash", true), on("grep", false)]),
        extensions: Some(vec![on("mcp", true)]),
    };
    pi.files.change(&back).unwrap();
    assert_eq!(pi.text("settings.json"), settings);
    assert_eq!(
        std::fs::read_dir(&pi.folder).unwrap().count(),
        1,
        "its lock is gone"
    );
}

#[test]
fn a_tool_is_switched_whatever_way_the_list_was_written() {
    let owned = |list: &[&str]| {
        Some(
            list.iter()
                .map(|&entry| entry.to_owned())
                .collect::<Vec<_>>(),
        )
    };
    for (list, name, on, left) in [
        (None, "bash", false, owned(&["-bash"])),
        (owned(&["-bash"]), "bash", true, None),
        (owned(&["-bash", "+grep"]), "bash", true, owned(&["+grep"])),
        (owned(&["read", "ls"]), "ls", false, owned(&["read"])),
        (owned(&["read"]), "bash", true, owned(&["read", "+bash"])),
        (owned(&["read"]), "read", false, owned(&[])),
        (owned(&[]), "grep", true, owned(&["grep"])),
        (owned(&["read"]), "read", true, owned(&["read"])),
    ] {
        assert_eq!(
            with_tool(list.clone(), name, on),
            left,
            "{list:?} {name} {on}"
        );
        let has = tools_on(left.as_deref()).iter().any(|tool| tool == name);
        assert_eq!(has, on);
    }
}

#[test]
fn a_key_is_asked_with_only_where_it_belongs() {
    let pi = pi();
    pi.put("models.json", MODELS);
    let at = |address: &str| pi.files.key_of("ollama", &Url::parse(address).unwrap());
    assert_eq!(
        at("http://localhost:11434"),
        Ok(Some("sk-written-down".to_owned()))
    );
    assert!(at("http://elsewhere:11434").is_err());

    let of = |key: &str| resolved_key(key, |name| (name == "LAB").then(|| "secret".to_owned()));
    assert_eq!(of("${LAB}"), Ok(Some("secret".to_owned())));
    assert_eq!(of("a$$b"), Ok(Some("a$b".to_owned())));
    assert_eq!(of(NO_KEY), Ok(None));
    assert!(of("$OTHER").unwrap_err().contains("OTHER"));
    assert!(of("!pass lab").is_err());
    assert!(of("${LAB}-x").is_err());
    assert_eq!(of("a$"), Ok(Some("a$".to_owned())));

    assert_eq!(told_key_of("${LAB}-x"), PiKey::Set);
    assert_eq!(told_key_of("!pass lab"), PiKey::Command);
    assert_eq!(shown_address("http://me:pw@lab:1/v1"), "http://lab:1/v1");
}

#[test]
fn a_package_is_listed_without_a_sign_in_and_still_found_by_what_is_listed() {
    let pi = pi();
    let source = "git:https://me:token@example.com/a/b@v1";
    let ssh = "ssh://git@example.com/a/b";
    let written = serde_json::json!({ "packages": [source, { "source": ssh }] });
    pi.put("settings.json", &written.to_string());
    let shown = "git:https://example.com/a/b@v1";
    assert_eq!(pi.files.read().unwrap().packages, [shown, ssh]);
    assert_eq!(pi.files.package_shown_as(shown), Ok(source.to_owned()));
    assert_eq!(pi.files.package_shown_as("npm:a"), Ok("npm:a".to_owned()));
}

#[test]
fn a_proxied_provider_of_pis_own_is_saved_with_only_what_was_changed() {
    let pi = pi();
    let models = "{\n  \"providers\": {\n    \"anthropic\": { \"baseUrl\": \"https://proxy.example.com\" }\n  }\n}\n";
    pi.put("models.json", models);
    let mut draft = pi.draft("anthropic");
    draft.key = Some(String::new());
    assert!(pi.files.save_server(&draft).unwrap().1.is_none());

    draft.base_url = "https://other.example.com".to_owned();
    pi.files.save_server(&draft).unwrap();
    assert_eq!(
        pi.text("models.json"),
        models.replace("proxy.example", "other.example")
    );

    // Given a key and then none, it signs in as Pi does without the file.
    draft.key = Some("$PROXY_KEY".to_owned());
    pi.files.save_server(&draft).unwrap();
    assert!(pi.text("models.json").contains("$PROXY_KEY"));
    draft.key = Some(String::new());
    pi.files.save_server(&draft).unwrap();
    assert_eq!(
        pi.text("models.json"),
        models.replace("proxy.example", "other.example")
    );
}

#[test]
fn a_package_is_put_back_as_it_was_written_and_in_its_place() {
    let pi = pi();
    let demo = "{\n      \"source\": \"npm:demo@1\",\n      \"extensions\": []\n    }";
    let list = |items: &str| format!("{{\n  \"packages\": [\n    {items}\n  ]\n}}\n");
    let settings = list(&format!("\"npm:a\",\n    {demo},\n    \"npm:b\""));
    pi.put("settings.json", &settings);
    let before = pi.files.entries_of("npm:demo@2", &pi.folder).unwrap();
    assert_eq!(before.len(), 1, "told by its name, never its version");

    // Pi has taken it out and added it again as a text at the end.
    pi.put(
        "settings.json",
        &list("\"npm:a\",\n    \"npm:b\",\n    \"npm:demo@1\""),
    );
    pi.files.put_back(&before).unwrap();
    assert_eq!(pi.text("settings.json"), settings);

    // The last of a list, on one line, and with no list left.
    pi.put(
        "settings.json",
        r#"{ "packages": ["npm:a", "npm:last@1"] }"#,
    );
    let last = pi.files.entries_of("npm:last", &pi.folder).unwrap();
    pi.put("settings.json", r#"{ "packages": ["npm:a"] }"#);
    pi.files.put_back(&last).unwrap();
    assert_eq!(pi.files.read().unwrap().packages, ["npm:a", "npm:last@1"]);
    pi.put("settings.json", "");
    pi.files.put_back(&last).unwrap();
    assert_eq!(pi.files.read().unwrap().packages, ["npm:last@1"]);
}

fn told_key_of(key: &str) -> PiKey {
    let text = serde_json::to_string(key).unwrap();
    told_key(Some(
        Document::parse(&text, Dialect::Strict).unwrap().root(),
    ))
}
