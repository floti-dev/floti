//! What `desktop_pi` takes a call for, and what it says. What a change does is
//! `agent/pi/setup`'s own tests' and `tests/it/agents.rs`'s.

use floti_protocol::channels::pi_setup::PiFile;

use super::*;

fn ask(arguments: Value) -> Result<PiAsked, String> {
    let Value::Object(arguments) = arguments else {
        unreachable!()
    };
    asked(arguments)
}

fn setup() -> PiSetup {
    let file = |path: &str| PiFile {
        path: path.to_owned(),
        problem: None,
    };
    PiSetup {
        models_file: file("models.json"),
        settings_file: file("settings.json"),
        servers: vec![PiServer {
            id: "lab".to_owned(),
            name: "Lab".to_owned(),
            base_url: "http://lab/v1".to_owned(),
            api: "openai-responses".to_owned(),
            key: PiKey::Set,
            developer_role: true,
            reasoning_effort: true,
            models: vec![PiServerModel {
                id: "m".to_owned(),
                context_window: Some(8192),
                max_tokens: None,
                reasoning: true,
            }],
        }],
        presets: Vec::new(),
        favorites: Vec::new(),
        tools: Vec::new(),
        extensions: vec![PiSwitch {
            id: "mcp".to_owned(),
            on: true,
        }],
        packages: Vec::new(),
    }
}

#[test]
fn one_thing_is_done_a_call_and_anything_else_is_refused_by_name() {
    assert_eq!(ask(json!({})), Ok(PiAsked::Look));
    assert_eq!(
        ask(json!({ "install": " npm:demo " })),
        Ok(PiAsked::Install("npm:demo".to_owned()))
    );
    assert_eq!(
        ask(json!({ "update": "models" })),
        Ok(PiAsked::RefreshModels)
    );
    for (arguments, says) in [
        (json!({ "install": "a", "remove": "b" }), "one thing a call"),
        (json!({ "install": "" }), "`install` takes a text"),
        (json!({ "update": "pi" }), "packages or models"),
        (json!({ "set": {} }), "favorites, tools or extensions"),
        (json!({ "set": { "theme": "dark" } }), "theme"),
        (json!({ "saveServer": { "apiKey": "x" } }), "apiKey"),
        (json!({ "signIn": "openai" }), "`signIn` is not something"),
    ] {
        let refused = ask(arguments).unwrap_err();
        assert!(refused.contains(says), "{refused}");
    }
}

#[test]
fn what_a_change_of_a_server_leaves_out_stays_as_it_is() {
    let Ok(PiAsked::SaveServer(save)) =
        ask(json!({ "saveServer": { "id": "lab", "name": "The lab" } }))
    else {
        panic!("a server to save")
    };
    let had = setup().servers.remove(0);
    let draft = draft_of(save.clone(), &setup()).unwrap();
    assert_eq!((draft.name.as_str(), &draft.key), ("The lab", &None));
    assert_eq!((draft.api, draft.base_url), (had.api, had.base_url));
    assert_eq!(draft.models, had.models);

    let other = SaveServer {
        id: Some("gone".to_owned()),
        ..save.clone()
    };
    assert!(
        draft_of(other, &setup())
            .unwrap_err()
            .contains("it has lab")
    );
    let new = SaveServer { id: None, ..save };
    assert!(draft_of(new, &setup()).unwrap_err().contains("`baseUrl`"));
}

#[test]
fn a_server_pi_has_is_asked_with_the_key_it_has_and_a_new_one_with_none() {
    let find = |arguments: Value| {
        let Ok(PiAsked::FindModels(find)) = ask(json!({ "findModels": arguments })) else {
            panic!("a server to ask")
        };
        probe_of(find, &setup())
    };
    let known = find(json!({ "id": "lab" })).unwrap();
    assert_eq!(
        (known.base_url.as_str(), known.key),
        ("http://lab/v1", None)
    );
    let new = find(json!({ "baseUrl": "localhost:1" })).unwrap();
    assert_eq!(
        (new.api.as_str(), new.key),
        (DEFAULT_API, Some(String::new()))
    );
    assert!(find(json!({})).is_err());
}

#[test]
fn the_answer_names_each_part_and_a_file_pi_ignores() {
    let mut setup = setup();
    setup.settings_file.problem = Some(floti_protocol::channels::pi_setup::PiFileProblem {
        line: Some(3),
        message: "it is no JSON.".to_owned(),
    });
    let providers = [
        ("anthropic", Some(true)),
        ("openai", Some(false)),
        ("groq", None),
    ]
    .map(|(id, signed_in)| PiProvider {
        id: id.to_owned(),
        name: id.to_owned(),
        signed_in,
        common: true,
    });
    assert_eq!(
        described(&setup, &providers),
        "Pi ignores settings.json: line 3: it is no JSON.\n\
         Signed in: anthropic\n\
         Sign-in unknown: groq\n\
         Local servers: lab at http://lab/v1, key set (m)\n\
         Favorite models: none\n\
         Packages: none\n\
         Built-in extensions on: mcp\n\
         Default tools on: none"
    );
}
