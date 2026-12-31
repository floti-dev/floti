use super::*;
use crate::agent::opencode::OpenCodeBackend;
use crate::agent::{AgentBackend, HistorySource};
use crate::testkit::{FakeOpenCode, TestDirs};

struct World {
    dirs: TestDirs,
    fake: FakeOpenCode,
    backend: OpenCodeBackend,
}

impl World {
    /// An OpenCode whose version 2 has run on this computer.
    fn new() -> Self {
        let world = Self::untried();
        world.fake.write("config/opencode/service.json", "{}");
        world
    }

    fn untried() -> Self {
        let dirs = TestDirs::new();
        let fake = FakeOpenCode::install(&dirs);
        let backend = fake.backend();
        backend.use_data_folder(&dirs.data);
        Self {
            dirs,
            fake,
            backend,
        }
    }

    fn history(&self) -> &dyn HistorySource {
        self.backend.history().unwrap()
    }

    /// The titles History has after a look, the latest first.
    fn looked(&self) -> Vec<String> {
        self.history().look();
        self.titles()
    }

    fn titles(&self) -> Vec<String> {
        let found = self.history().conversations().unwrap();
        found.into_iter().map(|each| each.title).collect()
    }

    /// What its server was asked, a line each, since the last time.
    fn asked(&self) -> Vec<String> {
        let asked = self.fake.asked();
        // There is none where nothing was asked.
        let _ = std::fs::remove_file(self.fake.dir().join("fake-asks.log"));
        let of_server = |line: &String| !line.starts_with("--version");
        asked.into_iter().filter(of_server).collect()
    }

    fn said(&self, id: &str) -> Vec<String> {
        let transcript = self.history().transcript(id).unwrap().unwrap();
        let messages = transcript.messages.into_iter();
        messages.map(|message| message.text).collect()
    }
}

fn user(id: &str, text: &str) -> Value {
    json!({ "id": id, "type": "user", "text": text, "time": { "created": 1 } })
}

fn session(id: &str, title: &str, updated: u64, messages: &[Value]) -> Value {
    json!({ "id": id, "title": title, "directory": "/w", "created": 1, "updated": updated, "messages": messages })
}

const SERVED: &str = "serve --stdio --port 0";

#[test]
fn past_conversations_come_from_its_own_server_and_only_what_changed_is_read_again() {
    let world = World::new();
    let call = json!({ "type": "tool", "id": "call_1", "name": "read", "time": { "created": 2 },
                       "state": { "status": "completed", "input": { "path": "a" }, "content": [] } });
    let answer = json!({ "id": "msg_2", "type": "assistant", "time": { "created": 2 },
                         "content": [call, { "type": "text", "text": "It says hello." }] });
    world.fake.keep_session(&session(
        "ses_a",
        "Reading a",
        1_000,
        &[user("msg_1", "read a"), answer],
    ));
    // More than one answer holds.
    let many: Vec<Value> = (0..450)
        .map(|n| user(&format!("msg_{n}"), &format!("line {n}")))
        .collect();
    world
        .fake
        .keep_session(&session("ses_b", "New session", 2_000, &many));
    world
        .fake
        .keep_session(&session("ses_none", "x", 3_000, &[]));
    let mut child = session("ses_child", "a child", 4_000, &[user("msg_1", "go")]);
    child["parentID"] = json!("ses_a");
    world.fake.keep_session(&child);

    assert!(world.titles().is_empty(), "nobody has looked");
    assert_eq!(world.asked(), [""; 0]);
    assert_eq!(world.looked(), ["line 0", "Reading a"]);
    let asked = world.asked();
    assert_eq!(asked[0], SERVED);
    assert_eq!(asked.last().unwrap(), "ended", "the server is gone");
    for line in &asked[1..asked.len() - 1] {
        assert!(line.starts_with("GET /api/session"), "{line}");
        assert!(!line.contains("ses_child"), "{line}");
    }
    let found = world.history().conversations().unwrap();
    assert!(found.iter().all(|each| !each.title_fallback));
    assert_eq!(found[1].folder.as_deref(), Some("/w"));
    assert_eq!(found[1].last_at_ms, Some(1_000));
    assert_eq!(
        world.said("ses_a"),
        ["read a", "[tool: read]", "It says hello."]
    );
    assert_eq!(world.said("ses_b").len(), 450);
    assert!(world.history().transcript("ses_gone").unwrap().is_none());
    assert!(world.history().transcript("../ses_a").unwrap().is_none());

    // Nothing changed, so nothing is started, nor by another host after this.
    assert_eq!(world.looked().len(), 2);
    assert_eq!(world.asked(), [""; 0]);

    world.fake.keep_session(&session(
        "ses_a",
        "Reading a",
        5_000,
        &[user("msg_1", "read b")],
    ));
    world.fake.forget_session("ses_b");
    assert_eq!(world.titles().len(), 2, "nobody has looked again");
    assert_eq!(world.looked(), ["Reading a"]);
    assert_eq!(world.said("ses_a"), ["read b"]);
    let asked = world.asked().join("\n");
    assert!(!asked.contains("ses_none/message"), "{asked}");
    let copies = world.history().transcripts_dir().unwrap();
    assert!(!copies.join("ses_b.jsonl").exists());
}

#[test]
fn what_was_undone_is_no_part_of_a_past_conversation() {
    let world = World::new();
    let mut undone = session(
        "ses_a",
        "a",
        1_000,
        &[user("msg_1", "stays"), user("msg_2", "goes")],
    );
    undone["revert"] = json!({ "messageID": "msg_2" });
    world.fake.keep_session(&undone);
    assert_eq!(world.looked(), ["a"]);
    assert_eq!(world.said("ses_a"), ["stays"]);
}

#[test]
fn a_server_that_answers_in_another_shape_is_not_an_empty_history() {
    let world = World::new();
    let one = |updated| session("ses_a", "a", updated, &[user("msg_1", "hello")]);
    world.fake.keep_session(&one(1_000));
    assert_eq!(world.looked(), ["a"]);
    world.fake.write("serve-strange", "");
    world.fake.keep_session(&one(2_000));
    world.history().look();
    let err = world.history().conversations().unwrap_err().to_string();
    assert!(err.contains("a way Floti does not know"), "{err}");
    assert_eq!(world.titles(), ["a"], "what was read before stays");
}

#[test]
fn a_conversation_is_held_as_long_as_opencode_has_it() {
    let world = World::new();
    assert!(!world.history().holds("ses_a").unwrap());
    world
        .fake
        .keep_session(&session("ses_a", "a", 1_000, &[user("msg_1", "hello")]));
    assert!(world.history().holds("ses_a").unwrap());
    assert_eq!(world.said("ses_a"), ["hello"], "its copy came with it");
    assert!(!world.history().holds("ses_b").unwrap());
    world.fake.forget_session("ses_a");
    assert!(!world.history().holds("ses_a").unwrap());
}

#[test]
fn opencode_is_not_started_for_who_has_not_used_its_version_two() {
    let with_version_1 = World::new();
    with_version_1.fake.report_version("1.14.20");
    for world in [World::untried(), with_version_1] {
        world
            .fake
            .keep_session(&session("ses_a", "a", 1_000, &[user("msg_1", "hello")]));
        assert!(world.looked().is_empty());
        assert_eq!(world.asked(), [""; 0]);
    }
}

#[test]
fn a_conversation_is_in_the_file_of_its_session_and_in_its_copy() {
    let world = World::new();
    let live = world
        .dirs
        .data
        .join(LAUNCHES_DIR)
        .join("launch-1-a")
        .join(KEPT_DIR)
        .join(place());
    std::fs::create_dir_all(&live).unwrap();
    let records = |id: &str| world.backend.live_conversations().unwrap().records(id);
    assert!(records("ses_a").unwrap().is_empty());
    std::fs::write(live.join("ses_a.jsonl"), "").unwrap();
    assert_eq!(records("ses_a").unwrap(), [live.join("ses_a.jsonl")]);
    let copies = world.history().transcripts_dir().unwrap();
    std::fs::create_dir_all(&copies).unwrap();
    std::fs::write(copies.join("ses_a.jsonl"), "").unwrap();
    assert_eq!(records("ses_a").unwrap().len(), 2);
    assert!(records("../ses_a").unwrap().is_empty());
}
