//! The fake OpenCode does what OpenCode 2.7.0 was seen to do where Floti's
//! plugin depends on it, and the plugin holds against it: a message goes to
//! the model chosen in Floti whatever the screen picked, a turn that was cut
//! off is taken up by no other OpenCode, and the session goes on after it. And,
//! so that no test can reach the real folders, it refuses a start with none of
//! the test's own.

use std::io::{Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use floti_host::agent::opencode::{CONFIG_ENV, plugin};
use floti_host::agent::{
    AgentBackend, Composition, Launch, LaunchFolder, LaunchRequest, ResumeRequest,
};
use floti_host::testkit::client::eventually;
use floti_host::testkit::{FakeOpenCode, TestDirs};
use floti_protocol::channels::sessions::EffortLevel;
use serde_json::{Value, json};

/// A model and an effort chosen in Floti.
fn choice() -> Composition {
    Composition {
        model: Some("standin/fast".into()),
        effort: Some(EffortLevel::new("high")),
        ..Composition::default()
    }
}

/// What the user last used there: another model, and another effort for the
/// one chosen in Floti.
const SAVED: &str = r#"{ "recent": [{ "providerID": "standin", "modelID": "other" }], "variant": { "standin/fast": "low" } }"#;

struct World {
    dirs: TestDirs,
    fake: FakeOpenCode,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let fake = FakeOpenCode::install(&dirs);
        fake.write("state/opencode/model.json", SAVED);
        Self { dirs, fake }
    }

    fn folder(&self) -> LaunchFolder {
        LaunchFolder::create(&self.dirs.folder("floti data")).unwrap()
    }

    fn launched(&self, prompt: Option<&str>, composition: Composition) -> Launch {
        let request = LaunchRequest {
            folder: self.dirs.folder("my app"),
            name: "a session".into(),
            prompt: prompt.map(str::to_owned),
            composition,
        };
        self.fake
            .backend()
            .launch(&request, &self.folder())
            .unwrap()
    }

    fn reopened(&self, id: &str, prompt: Option<&str>) -> Launch {
        let request = ResumeRequest {
            conversation_id: id.to_owned(),
            folder: self.dirs.folder("my app"),
            prompt: prompt.map(str::to_owned),
            composition: choice(),
        };
        self.fake
            .backend()
            .resume(&request, &self.folder())
            .unwrap()
    }

    /// The background service, as any plain `opencode` starts it.
    fn start_service(&self) {
        let settings = self.fake.settings();
        let ran = Command::new(&settings.program)
            .args(["service", "start"])
            .envs(settings.env)
            .output()
            .unwrap();
        assert!(ran.status.success());
    }

    /// Where the session `id` stands in its store.
    fn stored(&self, id: &str) -> Value {
        self.fake.session(id).expect("the session")
    }
}

/// The fake as a session, its screen read as it is shown.
struct Running {
    child: Child,
    input: ChildStdin,
    screen: ChildStdout,
    shown: Vec<u8>,
}

impl Running {
    fn start(launch: &Launch) -> Self {
        let mut child = Command::new(&launch.spec.program)
            .args(&launch.spec.args)
            .current_dir(&launch.spec.cwd)
            .envs(launch.spec.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the fake opencode");
        Self {
            input: child.stdin.take().unwrap(),
            screen: child.stdout.take().unwrap(),
            child,
            shown: Vec::new(),
        }
    }

    /// Reads on until the screen has shown `text`.
    fn until(&mut self, text: &str) -> &mut Self {
        self.shown.clear();
        let mut byte = [0];
        while !self.shown.ends_with(text.as_bytes()) {
            let read = self.screen.read(&mut byte).unwrap();
            let shown = String::from_utf8_lossy(&self.shown);
            assert_eq!(read, 1, "it ended before {text}: {shown}");
            self.shown.push(byte[0]);
        }
        self
    }

    fn enter(&mut self, line: &str) -> &mut Self {
        self.input
            .write_all(format!("{line}\r").as_bytes())
            .unwrap();
        self
    }

    fn end(mut self) {
        self.enter("/exit");
        std::io::copy(&mut self.screen, &mut std::io::sink()).unwrap();
        assert!(self.child.wait().unwrap().success());
    }

    /// Cuts it off as a crash does.
    fn kill(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

/// Each message a turn took in the runs of `fake`: its text, its model and its
/// effort.
fn turns(fake: &FakeOpenCode) -> Vec<(String, String, Option<String>)> {
    let word = |value: &Value| value.as_str().map(str::to_owned);
    fake.logs()
        .iter()
        .flat_map(|log| log["turns"].as_array().cloned().unwrap_or_default())
        .map(|turn| {
            (
                word(&turn["text"]).unwrap(),
                word(&turn["model"]).unwrap_or_default(),
                word(&turn["effort"]),
            )
        })
        .collect()
}

fn turn(text: &str, model: &str, effort: Option<&str>) -> (String, String, Option<String>) {
    (text.into(), model.into(), effort.map(str::to_owned))
}

#[test]
fn it_starts_only_with_folders_of_the_tests_own() {
    let world = World::new();
    let settings = world.fake.settings();
    let starts = |change: &dyn Fn(&mut Command)| {
        let mut command = Command::new(&settings.program);
        command
            .arg("--standalone")
            .envs(settings.env.clone())
            .stdin(Stdio::null());
        change(&mut command);
        command.output().unwrap()
    };
    assert!(starts(&|_| ()).status.success());
    for (name, value) in [
        ("FLOTI_OPENCODE_DIR", ""),
        ("XDG_DATA_HOME", ""),
        ("OPENCODE_DB", world.dirs.home.to_str().unwrap()),
    ] {
        let refused = starts(&|command| {
            command.env(name, value);
        });
        assert!(!refused.status.success(), "{name}");
    }
}

#[test]
fn without_the_plugin_its_screen_goes_to_another_model_than_the_configs() {
    let world = World::new();
    let mut launch = world.launched(Some("hello"), choice());
    for (name, value) in &mut launch.spec.env {
        if name == CONFIG_ENV {
            let mut config: Value = serde_json::from_str(value.to_str().unwrap()).unwrap();
            assert_eq!(config["model"], "standin/fast");
            config["plugins"] = json!([]);
            *value = config.to_string().into();
        }
    }
    let mut session = Running::start(&launch);
    session.until("Noted: hello");
    session.end();
    assert_eq!(turns(&world.fake), [turn("hello", "standin/other", None)]);
}

#[test]
fn the_first_message_goes_to_the_model_and_effort_chosen_and_a_later_choice_of_the_users_stands() {
    let world = World::new();
    let mut session = Running::start(&world.launched(Some("first"), choice()));
    session
        .until("Noted: first")
        .enter("second")
        .until("Noted: second");
    session.end();
    assert_eq!(
        turns(&world.fake),
        [
            turn("first", "standin/fast", Some("high")),
            turn("second", "standin/fast", Some("high")),
        ]
    );
    assert_eq!(world.fake.logs()[0]["automations"], false);
}

#[test]
fn with_no_model_chosen_the_users_own_stands() {
    let world = World::new();
    let mut session = Running::start(&world.launched(Some("first"), Composition::default()));
    session.until("Noted: first");
    session.end();
    assert_eq!(turns(&world.fake), [turn("first", "standin/other", None)]);
}

#[test]
fn a_reopened_session_takes_its_message_from_the_plugin_and_the_next_one_typed_on_the_same_choice()
{
    let world = World::new();
    let launch = world.launched(Some("before"), choice());
    let id = launch.spec.conversation_id.clone().unwrap();
    let mut session = Running::start(&launch);
    session.until("Noted: before");
    session.end();

    let launch = world.reopened(&id, Some("go on"));
    let folder = launch.spec.launch_folder.clone().unwrap();
    let mut session = Running::start(&launch);
    session
        .until("Noted: go on")
        .enter("typed")
        .until("Noted: typed");
    session.end();
    let mut taken = turns(&world.fake);
    taken.sort();
    assert_eq!(
        taken,
        [
            turn("before", "standin/fast", Some("high")),
            turn("go on", "standin/fast", Some("high")),
            turn("typed", "standin/fast", Some("high")),
        ]
    );
    assert!(!folder.join(plugin::FIRST_MESSAGE_FILE).exists());
    let note: Value =
        serde_json::from_slice(&std::fs::read(folder.join(plugin::NOTE_FILE)).unwrap()).unwrap();
    assert_eq!(
        note,
        json!({ "version": 1, "sessionId": id, "problem": null })
    );
}

#[tokio::test]
async fn a_turn_cut_off_is_taken_up_by_no_other_opencode_and_the_session_goes_on_after_it() {
    let world = World::new();
    let launch = world.launched(Some("/busy hold"), choice());
    let id = launch.spec.conversation_id.clone().unwrap();
    let session = Running::start(&launch);
    eventually("the turn to begin", || {
        (world.fake.session(&id)?["claimed"] == true).then_some(())
    })
    .await;
    session.kill();
    world.start_service();
    assert!(world.fake.taken_up().is_empty());
    assert_eq!(
        world.stored(&id)["metadata"]["codemodeAgent"]["closed"],
        true
    );

    let mut session = Running::start(&world.reopened(&id, Some("go on")));
    session.until("Noted: go on");
    session.end();
    assert!(world.stored(&id)["metadata"]["codemodeAgent"]["closed"].is_null());
}

/// The service that starts while the turn runs closes the session under it,
/// and the plugin opens it again.
#[tokio::test]
async fn a_session_closed_while_it_runs_is_opened_again() {
    let world = World::new();
    let launch = world.launched(Some("/busy hold"), choice());
    let id = launch.spec.conversation_id.clone().unwrap();
    let mut session = Running::start(&launch);
    eventually("the turn to begin", || {
        (world.fake.session(&id)?["claimed"] == true).then_some(())
    })
    .await;
    world.start_service();
    eventually("the session to be open", || {
        world.stored(&id)["metadata"]["codemodeAgent"]["closed"]
            .is_null()
            .then_some(())
    })
    .await;
    session
        .enter("/idle")
        .until("Done.")
        .enter("next")
        .until("Noted: next");
    session.end();
    assert!(world.fake.taken_up().is_empty());
}

/// An OpenCode that is not Floti's: its session has no mark.
#[test]
fn a_turn_of_a_session_with_no_mark_is_taken_up() {
    let world = World::new();
    world.fake.write(
        "data/opencode/sessions/ses_users.json",
        r#"{ "id": "ses_users", "claimed": true, "messages": [] }"#,
    );
    world.start_service();
    assert_eq!(world.fake.taken_up(), ["ses_users"]);
}
