//! Pi's setup end to end (`piSetup:*`): the real host over its real socket,
//! the fake Pi with a folder of the test's own, and a server on loopback. The
//! edges of an edit, of Pi's rules and of a probe are `agent/pi/setup`'s own
//! tests.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::platform::socket::Endpoint;
use floti_host::server::HostConfig;
use floti_host::testkit::{FakePi, RunningHost, TestClient, TestDirs};
use floti_protocol::EventChannel as _;
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::pi_setup::{
    PiKey, PiProbeRequest, PiProvider, PiRun, PiRunRequest, PiServerDraft, PiSettingsPatch,
    PiSetupChange, PiSetupChanged, PiSetupGet, PiSetupProbe, PiSetupProviders, PiSetupRun,
    PiSetupSaveServer, PiSetupUndo, PiSwitch, PiUndo,
};
use floti_protocol::channels::sessions::PtermStreamOpen;

fn config(dirs: &TestDirs, endpoint: &Endpoint, pi: &FakePi) -> HostConfig {
    HostConfig {
        run: Default::default(),
        folders: dirs.folders(),
        endpoint: endpoint.clone(),
        backends: vec![Arc::new(pi.backend()) as Arc<dyn AgentBackend>],
        inherited_env: std::env::vars_os().collect(),
    }
}

fn run(run: PiRun) -> PiRunRequest {
    PiRunRequest {
        run,
        cols: 80,
        rows: 24,
    }
}

fn state(providers: &[PiProvider], id: &str) -> Option<bool> {
    let found = providers.iter().find(|provider| provider.id == id);
    found.expect("a provider of Pi's").signed_in
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_is_asked_for_its_models_saved_with_them_and_taken_back() {
    let dirs = TestDirs::new();
    let pi = FakePi::install(&dirs);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(config(&dirs, &endpoint, &pi));
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_quietly(1, PiSetupChanged::NAME).await;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut asked = Vec::new();
        let mut byte = [0];
        while !asked.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            asked.push(byte[0]);
        }
        let body = r#"{"data":[{"id":"demo","max_model_len":32768}]}"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let probed = client
        .request::<PiSetupProbe>(&PiProbeRequest {
            id: None,
            base_url,
            api: "openai-completions".into(),
            key: Some(String::new()),
        })
        .await
        .unwrap();
    served.join().unwrap();
    assert_eq!(probed.models[0].context_window, Some(32768));

    let wrote = client
        .request::<PiSetupSaveServer>(&PiServerDraft {
            id: None,
            name: "Lab".into(),
            base_url: probed.base_url.clone(),
            api: "openai-completions".into(),
            key: Some("$LAB_KEY".into()),
            developer_role: false,
            reasoning_effort: false,
            models: probed.models,
        })
        .await
        .unwrap();
    client.event_on::<()>(1, "the change", |()| true).await;
    assert_eq!(wrote.setup.servers[0].id, "lab");
    let named = PiKey::Variable {
        name: "LAB_KEY".into(),
    };
    assert_eq!(wrote.setup.servers[0].key, named);

    let undo = PiUndo {
        undo: wrote.undo.unwrap(),
    };
    let setup = client.request::<PiSetupUndo>(&undo).await.unwrap();
    assert_eq!(setup.servers, []);
    assert!(client.request::<PiSetupUndo>(&undo).await.is_err());

    let wrote = client
        .request::<PiSetupChange>(&PiSettingsPatch {
            extensions: Some(vec![PiSwitch {
                id: "codemode".into(),
                on: false,
            }]),
            ..PiSettingsPatch::default()
        })
        .await
        .unwrap();
    let codemode = wrote
        .setup
        .extensions
        .iter()
        .find(|one| one.id == "codemode");
    assert!(!codemode.unwrap().on);
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_runs_in_a_terminal_and_the_provider_is_signed_in_once_it_ends() {
    let dirs = TestDirs::new();
    let pi = FakePi::install(&dirs);
    pi.sign_in_to(&["ollama"]);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(config(&dirs, &endpoint, &pi));
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_quietly(1, PiSetupChanged::NAME).await;

    let providers = client.request::<PiSetupProviders>(&()).await.unwrap();
    assert_eq!(state(&providers, "anthropic"), Some(false));
    assert_eq!(state(&providers, "groq"), Some(false));

    let sign_in = run(PiRun::SignIn {
        provider: "anthropic".into(),
    });
    let ran = client.request::<PiSetupRun>(&sign_in).await.unwrap();
    let open = PtermStreamOpen {
        id: ran.terminal.expect("a terminal").id,
        watch: false,
        follow: None,
    };
    let open = floti_protocol::channel::to_payload(&open).unwrap();
    client.open_on(11, "pterm:data", open).await;
    client
        .read_stream_until(11, |bytes| {
            String::from_utf8_lossy(bytes).contains("Paste the code")
        })
        .await;
    client.type_into(11, b"1234\r").await;
    client
        .event_on::<()>(1, "the sign-in's end", |()| true)
        .await;

    let providers = client.request::<PiSetupProviders>(&()).await.unwrap();
    assert_eq!(state(&providers, "anthropic"), Some(true));
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn llama_cpp_is_set_up_at_pis_own_question_for_its_address() {
    let dirs = TestDirs::new();
    let pi = FakePi::install(&dirs);
    pi.sign_in_to(&["ollama"]);
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(config(&dirs, &endpoint, &pi));
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    client.subscribe_quietly(1, PiSetupChanged::NAME).await;

    let providers = client.request::<PiSetupProviders>(&()).await.unwrap();
    assert_eq!(state(&providers, "llama.cpp"), Some(false));

    let set_up = run(PiRun::SignIn {
        provider: "llama.cpp".into(),
    });
    let ran = client.request::<PiSetupRun>(&set_up).await.unwrap();
    let open = PtermStreamOpen {
        id: ran.terminal.expect("a terminal").id,
        watch: false,
        follow: None,
    };
    let open = floti_protocol::channel::to_payload(&open).unwrap();
    client.open_on(11, "pterm:data", open).await;
    for (question, answer) in [
        ("llama.cpp server URL", &b"http://127.0.0.1:9931\r"[..]),
        ("API key (optional)", b"\r"),
    ] {
        client
            .read_stream_until(11, |bytes| {
                String::from_utf8_lossy(bytes).contains(question)
            })
            .await;
        client.type_into(11, answer).await;
    }
    // Pi closes by itself.
    client
        .event_on::<()>(1, "the end of the set up", |()| true)
        .await;

    let providers = client.request::<PiSetupProviders>(&()).await.unwrap();
    assert_eq!(state(&providers, "llama.cpp"), Some(true));
    host.stop(HostStopReason::Stop).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_package_is_taken_out_and_put_back_and_a_failure_says_what_pi_said() {
    let dirs = TestDirs::new();
    let pi = FakePi::install(&dirs);
    pi.write(
        "settings.json",
        r#"{ "packages": [{ "source": "npm:demo@1", "extensions": [] }, "npm:other"] }"#,
    );
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(config(&dirs, &endpoint, &pi));
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;

    let remove = run(PiRun::Remove {
        source: "npm:demo@1".into(),
    });
    let ran = client.request::<PiSetupRun>(&remove).await.unwrap();
    assert_eq!(ran.terminal, None);
    let setup = client.request::<PiSetupGet>(&()).await.unwrap();
    assert_eq!(setup.packages, ["npm:other"]);
    let refused = client.request::<PiSetupRun>(&remove).await.unwrap_err();
    assert!(
        refused.message.contains("No matching package"),
        "{refused:?}"
    );

    let undo = PiUndo {
        undo: ran.undo.unwrap(),
    };
    let setup = client.request::<PiSetupUndo>(&undo).await.unwrap();
    assert_eq!(setup.packages, ["npm:demo@1", "npm:other"]);
    let settings: serde_json::Value = serde_json::from_str(&pi.read("settings.json")).unwrap();
    assert_eq!(settings["packages"][0]["extensions"], serde_json::json!([]));

    let refresh = run(PiRun::RefreshModels);
    client.request::<PiSetupRun>(&refresh).await.unwrap();
    assert!(pi.asked().contains(&"update --models".to_owned()));
    host.stop(HostStopReason::Stop).await;
}
