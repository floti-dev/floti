use super::*;
use crate::agent::opencode::{OpenCodeBackend, OpenCodeSettings};
use crate::agent::{AgentBackend, HistorySource};
use crate::platform::links::FolderLinks as _;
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

    /// Another host's backend on the same folders, its settings changed.
    fn backend_with(&self, change: impl FnOnce(&mut OpenCodeSettings)) -> OpenCodeBackend {
        let mut settings = self.fake.settings();
        change(&mut settings);
        let backend = OpenCodeBackend::new(settings);
        backend.use_data_folder(&self.dirs.data);
        backend
    }

    fn fresh(&self) -> OpenCodeBackend {
        self.backend_with(|_| {})
    }

    fn copy(&self, id: &str) -> PathBuf {
        file_of(&self.history().transcripts_dir().unwrap(), id)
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
fn what_was_undone_is_in_the_copy_and_no_part_of_the_conversation() {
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
    let copy = std::fs::read_to_string(world.copy("ses_a")).unwrap();
    let last: Value = serde_json::from_str(copy.lines().last().unwrap()).unwrap();
    assert_eq!(last["undone"]["message"]["text"], "goes");
}

#[test]
fn a_title_is_made_of_the_first_prompt_that_stands_wherever_it_is() {
    let world = World::new();
    let notice = |n: usize| json!({ "id": format!("msg_n{n}"), "type": "synthetic", "text": "x", "time": { "created": 1 } });
    let mut messages: Vec<Value> = (0..250).map(notice).collect();
    messages.push(user("msg_1", "asked late"));
    world
        .fake
        .keep_session(&session("ses_a", "New session", 2_000, &messages));
    let mut undone = session("ses_b", "New session", 1_000, &[user("msg_1", "gone")]);
    undone["revert"] = json!({ "messageID": "msg_1" });
    world.fake.keep_session(&undone);
    assert_eq!(
        world.looked(),
        ["asked late"],
        "nothing stands in the other"
    );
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
fn a_look_that_cannot_finish_removes_nothing_and_leaves_each_copy_whole() {
    let world = World::new();
    let many: Vec<Value> = (0..250)
        .map(|n| user(&format!("msg_{n}"), &format!("line {n}")))
        .collect();
    world
        .fake
        .keep_session(&session("ses_a", "a", 1_000, &many));
    for id in ["ses_b", "ses_c"] {
        let one = session(id, id, 500, &[user("msg_1", "hello")]);
        world.fake.keep_session(&one);
    }
    assert_eq!(world.looked().len(), 3);

    // Each has a copy, and one is gone from OpenCode, which no look can tell.
    world
        .fake
        .keep_session(&session("ses_a", "a again", 2_000, &many));
    world.fake.forget_session("ses_c");
    for (fault, is_error) in [("loops", true), ("cursor", true), ("row", false)] {
        world.fake.write("serve-fault", fault);
        world.history().look();
        assert_eq!(
            world.history().conversations().is_err(),
            is_error,
            "{fault}"
        );
        assert!(world.copy("ses_c").exists(), "{fault}");
        assert_eq!(world.said("ses_a").len(), 250, "{fault}");
        assert_eq!(world.titles()[0], "a", "{fault}");
    }
    let quick = world.backend_with(|settings| settings.look_within = Duration::from_secs(1));
    world.fake.write("serve-fault", "silent");
    quick.history().unwrap().look();
    assert!(quick.history().unwrap().conversations().is_err());
    // A path no OS can look at.
    let blind = world.backend_with(|settings| settings.database = Some("a\0b".into()));
    blind.history().unwrap().look();
    assert!(blind.history().unwrap().conversations().is_err());
    assert!(world.copy("ses_c").exists());

    std::fs::remove_file(world.fake.dir().join("serve-fault")).unwrap();
    assert_eq!(world.looked(), ["a again", "ses_b"]);
    assert!(!world.copy("ses_c").exists());
}

#[test]
fn a_conversation_whose_next_page_fails_keeps_the_copy_it_had() {
    let world = World::new();
    let one = |title, updated, count| {
        let lines: Vec<Value> = (0..count)
            .map(|n| user(&format!("msg_{n}"), &format!("line {n}")))
            .collect();
        session("ses_a", title, updated, &lines)
    };
    world.fake.keep_session(&one("a", 1_000, 5));
    assert_eq!(world.looked(), ["a"]);
    world.fake.keep_session(&one("more", 2_000, 450));
    world.fake.write("serve-fault", "page");
    assert_eq!(world.looked(), ["a"]);
    assert_eq!(world.said("ses_a").len(), 5);
    std::fs::remove_file(world.fake.dir().join("serve-fault")).unwrap();
    assert_eq!(world.looked(), ["more"], "it was not taken as read");
    assert_eq!(world.said("ses_a").len(), 450);
}

#[test]
fn a_conversation_is_held_by_what_opencode_says_of_it_now() {
    let world = World::new();
    let holds = |id| world.history().holds(id);
    assert!(!holds("ses_a").unwrap());
    world
        .fake
        .keep_session(&session("ses_a", "a", 1_000, &[user("msg_1", "hello")]));
    assert!(holds("ses_a").unwrap());
    assert_eq!(world.said("ses_a"), ["hello"], "its copy came with it");
    assert!(!holds("ses_b").unwrap());

    // It has gone, though a copy is there and nothing says that anything changed.
    assert_eq!(world.looked(), ["a"]);
    let file = world.fake.dir().join("data/opencode/sessions/ses_a.json");
    let gone = file.with_extension("gone");
    std::fs::rename(&file, &gone).unwrap();
    assert!(!holds("ses_a").unwrap());
    std::fs::rename(&gone, &file).unwrap();
    world.fake.write("serve-fault", "other");
    assert!(holds("ses_a").is_err(), "that is another one's");

    // Where it cannot be asked, the launch finds out.
    world.fake.write("serve-fault", "silent");
    let quick = world.backend_with(|settings| settings.look_within = Duration::from_secs(1));
    assert!(quick.history().unwrap().holds("ses_a").unwrap());
    world.fake.report_version("1.14.20");
    assert!(world.fresh().history().unwrap().holds("ses_a").unwrap());
}

/// A launch that is over, with the lines of its session's file and that
/// session's name.
fn ended(world: &World, id: &str, lines: &[Value]) -> PathBuf {
    let launch = world.dirs.data.join(LAUNCHES_DIR).join("launch-1-a");
    let live = launch.join(LIVE_DIR);
    std::fs::create_dir_all(&live).unwrap();
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(live.join(format!("{id}.jsonl")), text).unwrap();
    let status = json!({ "version": 1, "state": "idle", "conversationId": id, "atMs": 1 });
    std::fs::write(launch.join("status.json"), status.to_string()).unwrap();
    launch
}

fn header(id: &str) -> Value {
    json!({ "session": { "id": id, "directory": "/w", "created": 1, "updated": 1 } })
}

fn sent(text: &str, at: u64) -> Value {
    json!({ "event": "session.inbox.delivered", "at": at,
            "data": { "inboxID": format!("msg_{at}"), "item": { "type": "user", "payload": { "text": text } } } })
}

#[test]
fn the_file_of_a_session_that_ended_is_its_copy_until_opencode_is_asked() {
    let world = World::new();
    let launch = ended(&world, "ses_a", &[header("ses_a"), sent("live", 3_000)]);
    world.backend.launch_over(&launch);
    assert_eq!(world.titles(), ["live"]);
    assert_eq!(world.said("ses_a"), ["live"]);
    let copy = std::fs::metadata(world.copy("ses_a")).unwrap();
    assert_eq!(
        copy.modified().unwrap(),
        UNIX_EPOCH + Duration::from_secs(3)
    );

    world
        .fake
        .keep_session(&session("ses_a", "a", 3_500, &[user("msg_1", "whole")]));
    assert_eq!(world.looked(), ["a"]);
    // The look came first, so what the file has is in the copy.
    world.backend.launch_over(&launch);
    assert_eq!(world.said("ses_a"), ["whole"]);

    // One that goes on past it is taken, and OpenCode is asked again.
    let on = ended(&world, "ses_a", &[header("ses_a"), sent("on", 9_000)]);
    world.backend.launch_over(&on);
    assert_eq!(world.said("ses_a"), ["on"]);
    assert_eq!(world.titles(), ["a"]);
    assert_eq!(world.said("ses_a"), ["whole"]);
}

#[test]
fn a_file_that_is_not_the_whole_conversation_is_no_copy() {
    let world = World::new();
    let more = sent("more", 9_000);
    let trimmed = json!({ "earlier": 5 });
    for lines in [
        vec![more.clone()],
        vec![trimmed.clone(), more.clone()],
        vec![header("ses_a"), trimmed, more.clone()],
        vec![header("ses_b"), more.clone()],
        vec![header("ses_a")],
    ] {
        let launch = ended(&world, "ses_a", &lines);
        world.backend.launch_over(&launch);
        assert!(!world.copy("ses_a").exists(), "{lines:?}");
    }
    // Another's than the one it was in last.
    let launch = ended(&world, "ses_a", &[header("ses_a"), more]);
    std::fs::rename(
        launch.join(LIVE_DIR).join("ses_a.jsonl"),
        launch.join(LIVE_DIR).join("ses_b.jsonl"),
    )
    .unwrap();
    world.backend.launch_over(&launch);
    assert!(!world.copy("ses_a").exists() && !world.copy("ses_b").exists());
}

#[test]
fn a_link_in_a_launch_folder_is_not_followed_to_a_conversation() {
    let world = World::new();
    let launch = ended(&world, "ses_a", &[header("ses_a"), sent("mine", 9_000)]);
    let elsewhere = world.dirs.root().join("repository");
    std::fs::rename(launch.join(LIVE_DIR), &elsewhere).unwrap();
    links::Native
        .link_folder(&elsewhere, &launch.join(LIVE_DIR))
        .unwrap();
    world.backend.launch_over(&launch);
    assert!(!world.copy("ses_a").exists());
    crate::agent::launch_folder::remove_launch_folder(&launch).unwrap();
    assert!(elsewhere.join("ses_a.jsonl").exists());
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
        .join(LIVE_DIR);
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
