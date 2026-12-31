use std::ffi::OsString;
use std::path::PathBuf;

use serde_json::json;

use super::*;
use crate::agent::local::{CONTEXT_UNKNOWN, Thinking};
use crate::testkit::FakeModelServer;

fn client() -> reqwest::Client {
    crate::local_models::server::client().expect("a client")
}

fn at(kind: Kind, server: &FakeModelServer) -> Usual {
    Usual {
        kind,
        port: server.port(),
    }
}

/// A look after which `before` was known, given `within`.
async fn look_within(
    within: Duration,
    usual: &[Usual],
    own: &[String],
    ours: Option<u16>,
    before: &[ModelServer],
) -> Vec<ModelServer> {
    let sought = Sought { usual, own, ours };
    let mut servers = before.to_vec();
    arrange(&mut servers, &sought);
    let told = |target, said| take(&mut servers, target, said, &sought);
    super::look(&client(), sought.targets(), within, told).await;
    servers
}

async fn look(
    usual: &[Usual],
    own: &[String],
    ours: Option<u16>,
    before: &[ModelServer],
) -> Vec<ModelServer> {
    look_within(WITHIN, usual, own, ours, before).await
}

async fn found(usual: &[Usual]) -> Vec<ModelServer> {
    look(usual, &[], None, &[]).await
}

async fn added(address: &str) -> ModelServer {
    let own = [address.to_owned()];
    let mut servers = look(&[], &own, None, &[]).await;
    assert_eq!(servers.len(), 1);
    servers.remove(0)
}

fn thinking(switch: bool, levels: bool, by_effort: bool) -> Thinking {
    Thinking {
        switch,
        levels,
        by_effort,
    }
}

/// What a session is told of `model`.
fn told(model: &Served) -> (&str, &str, u64, bool, Thinking, bool) {
    let given = &model.given;
    assert_eq!(given.id, model.id);
    (
        &given.id,
        &given.name,
        given.context,
        given.pictures,
        given.thinking,
        given.responses,
    )
}

#[tokio::test]
async fn ollama_is_asked_what_it_has_and_nothing_that_changes_it() {
    let ollama = FakeModelServer::ollama();
    let servers = found(&[at(Kind::Ollama, &ollama)]).await;
    let [server] = &servers[..] else {
        panic!("one server: {servers:?}");
    };
    assert_eq!(
        server.told(),
        LocalModelServer {
            name: "Ollama".into(),
            address: ollama.address(),
            own: false,
            models: 2,
            standing: LocalModelServerStanding::Answers,
        }
    );
    let models: Vec<_> = server.models.iter().map(told).collect();
    assert_eq!(
        models,
        [
            // Its own setting, as it is not loaded.
            (
                "ollama/plain:8b",
                "plain:8b",
                8192,
                false,
                thinking(false, false, true),
                true
            ),
            // What it was loaded with.
            (
                "ollama/writer:latest",
                "writer",
                65536,
                true,
                thinking(true, false, true),
                true
            ),
        ]
    );
    let writer = &server.models[1];
    assert_eq!(
        (
            writer.its_id.as_str(),
            writer.context_max,
            writer.quantization.as_deref(),
            writer.bytes
        ),
        (
            "writer:latest",
            Some(131_072),
            Some("Q4_K_M"),
            5_000_000_000
        )
    );
    assert_eq!(
        ollama.questions(),
        [
            "GET /",
            "GET /api/ps",
            "GET /api/tags",
            "GET /api/version",
            "POST /api/show"
        ]
    );
    // The cloud's is not even asked about, and no key is sent.
    let asked = ollama.asked();
    let about_cloud = |asked: &[u8]| String::from_utf8_lossy(asked).contains("cloud");
    assert!(!asked.iter().any(|asked| about_cloud(&asked.body)));
    assert!(asked.iter().all(|asked| asked.key.is_none()));
}

#[tokio::test]
async fn an_old_ollama_that_says_little_is_taken_with_care() {
    let ollama = FakeModelServer::ollama();
    ollama.answer("GET /api/version", 200, json!({ "version": "0.6.0" }));
    ollama.answer("GET /api/ps", 200, json!({ "models": [] }));
    ollama.answer("POST /api/show writer:latest", 500, json!("it broke"));
    let servers = found(&[at(Kind::Ollama, &ollama)]).await;
    let writer = &servers[0].models[1];
    assert_eq!(
        told(writer),
        (
            "ollama/writer:latest",
            "writer",
            CONTEXT_UNKNOWN,
            false,
            thinking(false, false, true),
            false
        )
    );
}

#[tokio::test]
async fn lm_studio_is_told_by_both_of_its_lists() {
    let studio = FakeModelServer::lm_studio();
    let servers = found(&[at(Kind::LmStudio, &studio)]).await;
    assert_eq!(servers[0].name, "LM Studio");
    let models: Vec<_> = servers[0].models.iter().map(told).collect();
    assert_eq!(
        models,
        [
            (
                "lm-studio/one",
                "One",
                CONTEXT_UNKNOWN,
                false,
                thinking(false, false, true),
                true
            ),
            (
                "lm-studio/maker/seer-7b",
                "Seer 7B",
                16384,
                true,
                thinking(false, true, true),
                true
            ),
        ]
    );
    assert_eq!(servers[0].models[1].bytes, 4_700_000_000);
    assert_eq!(
        studio.questions(),
        [
            "GET /api/v0/models",
            "GET /api/v1/models",
            "GET /lmstudio-greeting"
        ]
    );

    // One older than the second list, which it answers as nothing it knows.
    let unknown = json!({ "error": "Unexpected endpoint or method. (GET /api/v1/models)" });
    studio.answer("GET /api/v1/models", 200, unknown);
    let servers = found(&[at(Kind::LmStudio, &studio)]).await;
    let models: Vec<_> = servers[0].models.iter().map(told).collect();
    assert_eq!(models.len(), 2);
    assert_eq!(
        models[0],
        (
            "lm-studio/maker/seer-7b",
            "maker/seer-7b",
            16384,
            true,
            thinking(false, false, false),
            true
        )
    );
}

#[tokio::test]
async fn llama_cpp_says_what_its_model_holds_and_how_it_thinks() {
    let llama = FakeModelServer::llama_cpp();
    let servers = found(&[at(Kind::LlamaCpp, &llama)]).await;
    assert_eq!(servers[0].name, "llama.cpp");
    let models: Vec<_> = servers[0].models.iter().map(told).collect();
    assert_eq!(
        models,
        [(
            "llama.cpp/models/writer-q4.gguf",
            "writer-q4",
            20480,
            false,
            thinking(true, false, false),
            true
        )]
    );
    assert_eq!(llama.questions(), ["GET /props", "GET /v1/models"]);
}

#[tokio::test]
async fn a_llama_cpp_with_several_models_is_asked_only_about_the_loaded_one() {
    let llama = FakeModelServer::llama_cpp();
    let model = |id: &str, status: &str| {
        json!({
            "id": id, "object": "model", "owned_by": "llamacpp", "status": { "value": status },
            "architecture": { "input_modalities": ["text", "image"], "output_modalities": ["text"] },
            "context_length": 50000,
        })
    };
    let list = json!({ "data": [
        model("org/a b:Q4", "loaded"), model("org/c:Q4", "unloaded"), model("org/d", "incomplete"),
    ] });
    llama.answer("GET /v1/models", 200, list);
    let servers = found(&[at(Kind::LlamaCpp, &llama)]).await;
    let ids: Vec<_> = servers[0].models.iter().map(|model| &model.id).collect();
    assert_eq!(ids, ["llama.cpp/org/a b:Q4", "llama.cpp/org/c:Q4"]);
    let given = &servers[0].models[1].given;
    assert_eq!((given.context, given.pictures), (50000, true));
    assert_eq!(
        llama.questions(),
        [
            "GET /props",
            "GET /props?model=org%2Fa+b%3AQ4&autoload=false",
            "GET /v1/models"
        ]
    );
}

#[tokio::test]
async fn only_the_server_expected_at_a_port_is_found_there_and_another_is_asked_no_more() {
    let studio = FakeModelServer::lm_studio();
    let ollama = FakeModelServer::ollama();
    let other = FakeModelServer::other();
    let ports = [
        at(Kind::Ollama, &studio),
        at(Kind::LmStudio, &ollama),
        at(Kind::LlamaCpp, &other),
    ];
    assert_eq!(found(&ports).await, []);
    assert_eq!(studio.questions(), ["GET /"]);
    assert_eq!(ollama.questions(), ["GET /lmstudio-greeting"]);
    assert_eq!(other.questions(), ["GET /v1/models"]);
}

#[tokio::test]
async fn flotis_own_llama_cpp_is_not_one_of_the_users() {
    let ours = FakeModelServer::llama_cpp();
    let usual = [at(Kind::LlamaCpp, &ours)];
    let port = Some(ours.port());
    let own = [ours.address()];
    assert_eq!(look(&usual, &[], port, &[]).await, []);
    // An address the user typed is there to be removed.
    let added = look(&usual, &own, port, &[]).await;
    assert_eq!(added[0].standing, LocalModelServerStanding::Silent);
    assert_eq!(ours.questions(), [""; 0]);
}

#[tokio::test]
async fn an_added_server_may_be_any_that_speaks_openais() {
    let other = FakeModelServer::other();
    let server = added(&format!("{}/v1", other.address())).await;
    let place = format!("127.0.0.1:{}", other.port());
    assert_eq!((&server.name, server.own), (&place, true));
    let model = &server.models[0];
    assert_eq!(model.id, format!("{place}/org/model"));
    assert_eq!(model.root, other.address());
    assert_eq!((model.given.context, model.given.responses), (40960, true));

    // One of the known kinds is told as at its usual port, by its place.
    let ollama = FakeModelServer::ollama();
    let server = added(&ollama.address()).await;
    assert_eq!(server.name, "Ollama");
    let place = format!("127.0.0.1:{}", ollama.port());
    assert_eq!(server.models[1].id, format!("{place}/writer:latest"));
}

#[tokio::test]
async fn a_usual_server_that_was_added_too_is_there_once_with_the_same_ids() {
    let ollama = FakeModelServer::ollama();
    let usual = [at(Kind::Ollama, &ollama)];
    let own = [format!("http://localhost:{}", ollama.port())];
    let servers = look(&usual, &own, None, &[]).await;
    assert_eq!(servers.len(), 1);
    assert!(servers[0].own);
    assert_eq!(servers[0].models[1].id, "ollama/writer:latest");
}

#[tokio::test]
async fn two_of_one_kind_say_which_is_which() {
    let (one, two) = (FakeModelServer::ollama(), FakeModelServer::ollama());
    let usual = [at(Kind::Ollama, &one)];
    let servers = look(&usual, &[two.address()], None, &[]).await;
    let names: Vec<_> = servers.iter().map(|server| server.name.as_str()).collect();
    let second = format!("Ollama 127.0.0.1:{}", two.port());
    assert_eq!(names, ["Ollama", &second]);
}

#[tokio::test]
async fn an_added_server_that_is_quit_or_wants_a_key_says_so() {
    let mut studio = FakeModelServer::lm_studio();
    let own = [studio.address()];
    let before = look(&[], &own, None, &[]).await;
    let id = before[0].models[0].id.clone();
    let refused = json!({ "error": { "message": "An API token is required" } });
    studio.answer("GET /api/v0/models", 401, refused.clone());
    studio.answer("GET /api/v1/models", 401, refused);
    let keyed = look(&[], &own, None, &before).await;
    assert_eq!(
        (keyed[0].standing, keyed[0].models.len()),
        (LocalModelServerStanding::WantsKey, 0)
    );
    assert_eq!(
        why_gone(&keyed, &id),
        "LM Studio wants a key, so Floti can't use it."
    );

    studio.quit();
    let gone = look(&[], &own, None, &keyed).await;
    assert_eq!(
        (gone[0].name.as_str(), gone[0].standing),
        ("LM Studio", LocalModelServerStanding::Silent)
    );
    assert_eq!(why_gone(&gone, &id), "LM Studio does not answer.");
}

#[tokio::test]
async fn why_a_model_is_not_there_names_its_server() {
    let ollama = FakeModelServer::ollama();
    let servers = found(&[at(Kind::Ollama, &ollama)]).await;
    assert_eq!(
        why_gone(&servers, "ollama/gone:7b"),
        "Ollama has no model gone:7b that Floti can use."
    );
    assert_eq!(
        why_gone(&servers, "lm-studio/one"),
        "LM Studio does not answer."
    );
    assert_eq!(
        why_gone(&servers, "10.0.0.9:80/one"),
        "There is no server 10.0.0.9:80 in Floti's settings."
    );
}

#[test]
fn a_look_can_be_given_other_ports_than_the_usual_ones() {
    let env = |given: &str| {
        let vars = [(OsString::from(PORTS_VAR), OsString::from(given))];
        UserEnv {
            home: None,
            vars: vars.into(),
        }
    };
    let one = |kind, port| Usual { kind, port };
    assert_eq!(
        from_env(&env("ollama=11500, llama.cpp=8099,another=1")),
        [one(Kind::Ollama, 11500), one(Kind::LlamaCpp, 8099)]
    );
    assert_eq!(from_env(&env("none")), []);
    assert_eq!(
        from_env(&UserEnv::default()),
        [
            one(Kind::Ollama, 11434),
            one(Kind::LmStudio, 1234),
            one(Kind::LlamaCpp, 8080)
        ]
    );
}

#[tokio::test]
async fn a_file_of_lm_studios_is_its_servers_model_only_for_certain() {
    let file = |id: &str, path: &str, source: Source| Model {
        id: id.into(),
        name: "One".into(),
        source,
        path: PathBuf::from(path),
        files: Vec::new(),
        bytes: 1,
        architecture: None,
        size_label: None,
        quantization: Some("Q4_K_M"),
        context_length: None,
        layers: None,
        experts: false,
        chat_template: true,
        thinking: Thinking::default(),
        projector: None,
    };
    let same = file("same", "/m/Somebody/One-GGUF/one-q4.gguf", Source::LmStudio);
    let files = [
        same.clone(),
        file("another", "/m/else/One-GGUF/one.gguf", Source::LmStudio),
        file("theirs", "/m/Somebody/One-GGUF/two.gguf", Source::Folder),
    ];
    let studio = FakeModelServer::lm_studio();
    let servers = found(&[at(Kind::LmStudio, &studio)]).await;
    assert_eq!(twins(&files, &servers), HashSet::from(["same".to_owned()]));
    assert_eq!(twins(&files, &[]), HashSet::new());
    // Which of two it is cannot be told.
    let copy = Model {
        id: "copy".into(),
        ..same.clone()
    };
    assert_eq!(twins(&[same, copy], &servers), HashSet::new());
}

/// The servers at `own` once each said it is a `kind` that has the models
/// beside it.
fn having(kind: Option<Kind>, own: &[(&str, &[&str])]) -> Vec<ModelServer> {
    let addresses: Vec<String> = own.iter().map(|(address, _)| (*address).into()).collect();
    let usual = usual();
    let sought = Sought {
        usual: &usual,
        own: &addresses,
        ours: None,
    };
    let mut servers = Vec::new();
    arrange(&mut servers, &sought);
    for target in sought.targets() {
        let has = own.iter().find(|(address, _)| *address == target.address);
        let Some((_, has)) = has else { continue };
        let models = has.iter().map(|&id| answers::Told::new(id.into()));
        let said = Said::Models(kind, models.collect());
        take(&mut servers, target, said, &sought);
    }
    servers
}

/// The id of each model, and where a request that names it goes.
fn ids(servers: &[ModelServer]) -> HashMap<String, String> {
    let models: Vec<_> = servers.iter().flat_map(|server| &server.models).collect();
    let ids: HashMap<String, String> = models
        .iter()
        .map(|model| (model.id.clone(), format!("{} {}", model.root, model.its_id)))
        .collect();
    assert_eq!(ids.len(), models.len(), "each id once: {models:?}");
    ids
}

#[test]
fn no_two_addresses_give_one_id() {
    let own: &[(&str, &[&str])] = &[
        ("http://box", &["m", "team/m"]),
        ("https://box", &["m"]),
        ("http://box:443", &["m"]),
        ("https://box:80", &["m"]),
        ("http://box/team", &["m"]),
        ("http://box/team/a", &["m"]),
        ("http://box/team~a", &["m"]),
        ("http://box/team=7Ea", &["m"]),
        ("http://box/team%2Fa", &["m"]),
        ("http://box//team", &["m"]),
        ("http://https:443", &["m"]),
        ("http://ollama", &["m"]),
        ("http://127.0.0.1:11434", &["m"]),
        ("http://localhost:11434", &["m"]),
        ("https://localhost:11434", &["m"]),
        ("http://[::1]:11434", &["m"]),
    ];
    let ids = ids(&having(None, own));
    for (id, goes) in [
        ("box:80/m", "http://box m"),
        ("box:80/team/m", "http://box team/m"),
        ("box:80~team/m", "http://box/team m"),
        ("https:box:443/m", "https://box m"),
    ] {
        assert_eq!(ids.get(id).map(String::as_str), Some(goes), "{ids:?}");
    }
    assert!(ids.keys().all(|id| !id.starts_with("ollama/")), "{ids:?}");

    // As Ollama's, one has its word, and none beside it.
    let theirs = self::ids(&having(Some(Kind::Ollama), own));
    assert_eq!(theirs["ollama/m"], "http://127.0.0.1:11434 m");
    assert_eq!(theirs.len(), ids.len());

    // They are the same whatever is beside them.
    let turned: Vec<_> = own.iter().rev().copied().collect();
    assert_eq!(self::ids(&having(None, &turned)), ids);
}

#[test]
fn one_server_is_there_once_however_its_address_is_written() {
    let own: &[(&str, &[&str])] = &[
        ("http://box/v1/", &["m"]),
        ("http://BOX:80", &["m"]),
        ("http://box", &["m"]),
    ];
    let servers = having(None, own);
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].models[0].id, "box:80/m");
}

#[test]
fn two_that_differ_in_their_scheme_have_two_names() {
    let servers = having(None, &[("http://box", &[]), ("https://box", &[])]);
    let names: Vec<_> = servers.iter().map(|server| server.name.as_str()).collect();
    assert_eq!(names, ["http://box", "https://box"]);
}

#[tokio::test]
async fn a_server_that_stalls_over_its_models_is_given_up_in_one_time_for_all() {
    let llama = FakeModelServer::llama_cpp();
    let models: Vec<_> = (0..100)
        .map(|at| json!({ "id": format!("m{at}"), "status": { "value": "loaded" } }))
        .collect();
    llama.answer("GET /v1/models", 200, json!({ "data": models }));
    llama.stall("GET /props?");
    let usual = [at(Kind::LlamaCpp, &llama)];
    let within = Duration::from_secs(1);
    let servers = look_within(within, &usual, &[], None, &[]).await;
    // Told of by the list alone.
    assert_eq!(servers[0].models.len(), 100);
    assert_eq!(servers[0].models[0].given.context, CONTEXT_UNKNOWN);

    // Those that were asked are given up, and none was after them.
    let held = || {
        let asked = llama.asked();
        let held = asked.iter().filter(|one| one.what.contains("/props?"));
        held.count()
    };
    let deadline = std::time::Instant::now() + crate::testkit::PATIENCE;
    while held() == 0 || llama.given_up() < held() {
        assert!(std::time::Instant::now() < deadline, "it is asked still");
        tokio::task::yield_now().await;
    }
    assert!(held() <= 8, "{} were asked", held());
}
