//! A record of each agent read from its end and from known places, against the
//! same record read from its start; and what is shared, kept and let go.

use std::fs::OpenOptions;
use std::io::Write as _;

use base64::prelude::{BASE64_STANDARD, Engine as _};
use floti_protocol::channels::sessions::BlockBody;
use serde_json::{Value, json};

use super::super::places::changes_from;
use super::*;
use crate::agent::launch_folder::LAUNCHES_DIR;
use crate::agent::{ClaudeCodeBackend, claude_code::ClaudeCodeSettings};
use crate::conversation::{edits_in, page, picture_in};
use crate::platform::process_tree::Native as NativeTree;
use crate::testkit::{FakeAntigravity, FakeCodex, FakeOpenCode, FakePi, TestDirs, pictures};

const ID: &str = "0b9e2f6a-1c1d-4a57-9d2e-5c0f3a7b8d10";

/// Lengths that make a short record a long one.
const TINY: Sizes = Sizes {
    short: 4 * 1024,
    first_try: 2 * 1024,
    spare: 8,
    places_every: 4 * 1024,
};

impl Readings {
    fn tiny() -> Self {
        Self {
            sizes: TINY,
            ..Self::default()
        }
    }
}

struct World {
    backend: Arc<dyn AgentBackend>,
    file: PathBuf,
    /// Turn `n`, as its agent records it.
    turn: fn(usize) -> Vec<Value>,
    _dirs: TestDirs,
}

impl World {
    fn of(
        dirs: TestDirs,
        backend: Arc<dyn AgentBackend>,
        file: PathBuf,
        turn: fn(usize) -> Vec<Value>,
    ) -> Self {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        Self {
            backend,
            file,
            turn,
            _dirs: dirs,
        }
    }

    fn claude_code() -> Self {
        let dirs = TestDirs::new();
        let config_dir = dirs.home.join(".claude");
        let file = config_dir.join("projects/p").join(format!("{ID}.jsonl"));
        let settings = ClaudeCodeSettings {
            search_first: Vec::new(),
            program: "claude".into(),
            leading_args: Vec::new(),
            config_dir,
            pass_config_dir: true,
            sign_in_var: None,
        };
        let backend = Arc::new(ClaudeCodeBackend::new(settings, Arc::new(NativeTree)));
        Self::of(dirs, backend, file, claude_code)
    }

    fn codex() -> Self {
        let dirs = TestDirs::new();
        let fake = FakeCodex::install(&dirs);
        let name = format!("rollout-2026-10-09T08-53-20-{ID}.jsonl");
        let file = fake.home().join("sessions/2026/10/09").join(name);
        let backend = Arc::new(fake.backend());
        Self::of(dirs, backend, file, codex)
    }

    fn antigravity() -> Self {
        let dirs = TestDirs::new();
        let fake = FakeAntigravity::install(&dirs);
        let logs = format!("brain/{ID}/.system_generated/logs/transcript_full.jsonl");
        let file = fake.state_dir().join(logs);
        let backend = Arc::new(fake.backend());
        Self::of(dirs, backend, file, antigravity)
    }

    fn pi() -> Self {
        let dirs = TestDirs::new();
        let fake = FakePi::install(&dirs);
        let name = format!("2026-12-26T10-00-00-000Z_{ID}.jsonl");
        let file = fake.agent_dir().join("sessions/--w--").join(name);
        let backend = Arc::new(fake.backend());
        Self::of(dirs, backend, file, pi)
    }

    fn opencode() -> Self {
        let dirs = TestDirs::new();
        let backend = FakeOpenCode::install(&dirs).backend();
        backend.use_data_folder(&dirs.data);
        let launch = dirs.data.join(LAUNCHES_DIR).join("one/conversations");
        let file = launch.join(format!("{ID}.jsonl"));
        Self::of(dirs, Arc::new(backend), file, opencode)
    }

    fn append(&self, text: &str) {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn write(&self, turns: std::ops::Range<usize>) {
        let lines = turns.flat_map(|n| (self.turn)(n));
        self.append(&lines.map(|line| format!("{line}\n")).collect::<String>());
    }

    fn follow(&self, readings: &Readings) -> Tail {
        readings.follow(&self.backend, ID.to_owned())
    }

    /// A tail that read the record from its start, in one go.
    fn plainly(&self) -> Tail {
        let mut tail = self.follow(&Readings::default());
        tail.read().unwrap();
        tail
    }

    /// Every block, as one read from the record's start leaves it.
    fn every_block(&self) -> Vec<ConversationBlock> {
        let start = Start {
            at: LineAt::default(),
            reader: source(&self.backend).unwrap().reader(ID, &self.file),
        };
        let mut blocks: Vec<ConversationBlock> = Vec::new();
        changes_from(&self.file, start, |change| {
            match change {
                BlockChange::New(block) => blocks.push(block),
                BlockChange::Changed(block) => {
                    let held = blocks.iter_mut().rev().find(|held| held.id == block.id);
                    *held.expect("a block told before") = block;
                }
                BlockChange::Pictured { .. } => {}
            }
            ControlFlow::Continue(())
        })
        .unwrap();
        blocks
    }

    /// Everything `readings` tells of parts of the conversation is what one
    /// read from the record's start tells, in pages of `limit` blocks.
    fn tells_the_same(&self, readings: &Readings, limit: usize) {
        let all = self.every_block();
        let mut at = all.len() - CONVERSATION_BLOCKS;
        let mut pages = 0;
        while at > 0 {
            let first = at.saturating_sub(limit);
            let page = page(readings, &self.backend, ID, &all[at].id, limit).unwrap();
            let page = page.expect("the block is there");
            assert_eq!(page.blocks, all[first..at], "before {}", all[at].id);
            assert_eq!(page.has_earlier, first > 0);
            at = first;
            pages += 1;
        }
        assert!(pages > 3, "{pages} pages");
        assert_eq!(page(readings, &self.backend, ID, "none", 30).unwrap(), None);

        let whole = self.plainly();
        let changes = changes_of(&whole);
        assert!(!changes.is_empty());
        for some in changes.chunks(changes.len() / 3 + 1) {
            let wanted = some.iter().map(|change| change.block.clone()).collect();
            let found = edits_in(readings, &self.backend, ID, &wanted).unwrap();
            assert_eq!(found.len(), wanted.len());
            for block in all.iter().filter(|block| wanted.contains(&block.id)) {
                let BlockBody::Tool { edits, .. } = &block.body else {
                    panic!("only a call changes files");
                };
                assert_eq!(&found[&block.id], edits);
            }
        }
        let pictured = all.iter().filter(|block| !block.pictures.is_empty());
        let ids = pictured.step_by(5).map(|block| block.id.as_str());
        for block in ids.chain(["none"]) {
            let found = picture_in(readings, &self.backend, ID, block, 0).unwrap();
            let bytes = |(file, at): (PathBuf, PictureAt)| {
                crate::conversation::picture::piece(&file, &at, 0, &[]).unwrap()
            };
            let (found, told) = (found.map(bytes), whole.picture(block, 0).map(bytes));
            assert_eq!(found, told, "{block}");
        }
    }
}

/// Text that tells turns apart and takes room.
fn said(n: usize) -> String {
    format!("turn {n} {}", "word ".repeat(n * 7 % 40))
}

fn picture(n: usize) -> String {
    BASE64_STANDARD.encode(pictures::png(1 + n as u32, 2))
}

fn claude_code(n: usize) -> Vec<Value> {
    let row = |kind: &str, id: &str, content: Value| {
        json!({
            "type": kind, "uuid": format!("{id}{n}"), "timestamp": "2026-10-09T08:53:20.000Z",
            "message": { "content": content, "model": "claude-opus-5",
                         "usage": { "input_tokens": 100 + n } },
        })
    };
    let calls = |id: &str, name: &str, input: Value| {
        let called = format!("{id}{n}");
        row(
            "assistant",
            id,
            json!([{ "type": "tool_use", "id": called, "name": name, "input": input }]),
        )
    };
    let answers = |id: &str, of: String, content: Value, result: Value| {
        let mut row = row(
            "user",
            id,
            json!([{ "type": "tool_result", "tool_use_id": of, "content": content }]),
        );
        row["toolUseResult"] = result;
        row
    };
    let patch = json!({ "filePath": format!("f{}.rs", n % 5), "structuredPatch": [
        { "oldStart": 1, "oldLines": 0, "newStart": 1, "newLines": 1, "lines": [format!("+{n}")] },
    ]});
    let mut rows = vec![
        row("user", "u", json!(said(n))),
        row(
            "assistant",
            "t",
            json!([{ "type": "text", "text": said(n) }]),
        ),
        calls("e", "Edit", json!({ "file_path": "f.rs" })),
        // Each is answered only after the next turn's prompt.
        calls("l", "Bash", json!({ "command": "sleep" })),
        answers("er", format!("e{n}"), json!("ok"), patch),
    ];
    match n % 10 {
        0 => {
            rows.push(calls("c", "TaskCreate", json!({ "subject": said(n) })));
            let made = json!({ "task": { "id": n.to_string() } });
            rows.push(answers("cr", format!("c{n}"), json!("ok"), made));
        }
        3 => rows.push(row(
            "user",
            "p",
            json!([{ "type": "image", "source": { "type": "base64", "data": picture(n) } }]),
        )),
        // One that was taken before.
        5 => rows.push(row("user", "u", json!(said(n)))),
        // One whose agent ended meanwhile.
        7 => rows.push(calls("never", "Bash", json!({ "command": "gone" }))),
        _ => {}
    }
    if let Some(last) = n.checked_sub(1) {
        let late = answers("lr", format!("l{last}"), json!(said(last)), Value::Null);
        rows.insert(1, late);
    }
    rows
}

fn codex(n: usize) -> Vec<Value> {
    let line = |kind: &str, payload: Value| json!({ "timestamp": "2026-10-09T08:53:20.000Z", "type": kind, "payload": payload });
    let item = |payload: Value| line("response_item", payload);
    let event = |payload: Value| line("event_msg", payload);
    let mut lines = Vec::new();
    if n == 0 {
        lines.push(line("session_meta", json!({ "model_provider": "openai" })));
    }
    lines.extend([
        line("turn_context", json!({ "model": format!("gpt-{n}") })),
        item(json!({ "type": "message", "role": "user",
                     "content": [{ "type": "input_text", "text": said(n) }] })),
        event(json!({ "type": "user_message", "message": said(n) })),
        // Given to the agent and shown to nobody.
        item(json!({ "type": "message", "role": "user",
                     "content": [{ "type": "input_text", "text": "a note" }] })),
        item(json!({ "type": "message", "role": "assistant",
                     "content": [{ "type": "output_text", "text": said(n) }] })),
        item(json!({ "type": "custom_tool_call", "name": "apply_patch",
                     "call_id": format!("p{n}"), "input": "*** Begin Patch" })),
        item(json!({ "type": "custom_tool_call_output", "call_id": format!("p{n}"),
                     "output": "Exit code: 0" })),
        event(json!({ "type": "patch_apply_end", "call_id": format!("p{n}"), "success": true,
                      "changes": { format!("f{}.rs", n % 5): { "type": "add", "content": said(n) } } })),
    ]);
    if n % 10 == 3 {
        let address = format!("data:image/png;base64,{}", picture(n));
        lines.push(item(
            json!({ "type": "image_generation_call", "result": address }),
        ));
    }
    lines
}

fn antigravity(n: usize) -> Vec<Value> {
    let step = |kind: &str, more: Value| {
        let mut step = json!({
            "type": kind, "status": "DONE", "created_at": "2026-10-09T08:53:20.000Z", "content": "",
        });
        for (name, value) in more.as_object().unwrap() {
            step[name] = value.clone();
        }
        step
    };
    let file = format!("f{}.rs", n % 5);
    vec![
        step("USER_INPUT", json!({ "content": said(n) })),
        step(
            "PLANNER_RESPONSE",
            json!({
                "content": said(n), "thinking": "Hm.", "model": "gemini", "input_tokens": 100 + n,
                "tool_calls": [
                    { "name": "write_file", "args": { "Path": file, "Content": said(n) } },
                    { "name": "run_command", "args": { "CommandLine": "ls" } },
                ],
            }),
        ),
        step("GENERIC", json!({ "content": "written" })),
        step("GENERIC", json!({ "content": said(n) })),
    ]
}

fn pi(n: usize) -> Vec<Value> {
    let entry = |id: &str, after: String, message: Value| {
        json!({
            "type": "message", "id": format!("{id}{n}"), "parentId": after,
            "timestamp": "2026-12-26T10:00:01.000Z", "message": message,
        })
    };
    let patch = format!("@@ -1,1 +1,1 @@\n-old\n+{n}\n");
    let mut prompt = vec![json!({ "type": "text", "text": said(n) })];
    if n % 10 == 3 {
        prompt.push(json!({ "type": "image", "mimeType": "image/png", "data": picture(n) }));
    }
    let mut lines = Vec::new();
    let mut first = format!("r{}", n.wrapping_sub(1));
    if n == 0 {
        lines.push(json!({ "type": "session", "version": 3, "id": ID, "cwd": "/w" }));
        "start".clone_into(&mut first);
    }
    if n % 7 == 4 {
        // Said, and then gone back from.
        let aside = json!({ "role": "user", "content": "never mind" });
        lines.push(entry("aside", first.clone(), aside));
    }
    lines.extend([
        entry("u", first, json!({ "role": "user", "content": prompt })),
        entry(
            "a",
            format!("u{n}"),
            json!({
                "role": "assistant", "provider": "openai", "model": "gpt", "stopReason": "toolUse",
                "usage": { "totalTokens": 100 + n },
                "content": [
                    { "type": "text", "text": said(n) },
                    { "type": "toolCall", "id": format!("c{n}"), "name": "edit",
                      "arguments": { "path": format!("f{}.rs", n % 5) } },
                ],
            }),
        ),
        entry(
            "r",
            format!("a{n}"),
            json!({
                "role": "toolResult", "toolCallId": format!("c{n}"),
                "content": [{ "type": "text", "text": "ok" }], "details": { "patch": patch },
            }),
        ),
    ]);
    lines
}

fn opencode(n: usize) -> Vec<Value> {
    let event = |kind: &str, data: Value| json!({ "event": format!("session.{kind}"), "id": format!("evt_{kind}{n}"), "at": 20 + n, "data": data });
    let answer = format!("msg_a{n}");
    let patch = format!("--- a.txt\n+++ a.txt\n@@ -1,1 +1,1 @@\n-old\n+{n}\n");
    let files = json!([{ "file": "/w/a.txt", "patch": patch, "additions": 1, "deletions": 1, "status": "modified" }]);
    vec![
        event(
            "inbox.delivered",
            json!({ "inboxID": format!("msg_u{n}"), "item": { "type": "user", "payload": { "text": said(n) } } }),
        ),
        event(
            "text.ended",
            json!({ "assistantMessageID": answer, "ordinal": 0, "text": said(n) }),
        ),
        event(
            "tool.called",
            json!({ "assistantMessageID": answer, "id": "call", "name": "edit", "input": { "path": "a.txt" } }),
        ),
        event(
            "tool.success",
            json!({ "assistantMessageID": answer, "id": "call", "metadata": { "files": files },
                    "content": [{ "type": "text", "text": "Edited." }] }),
        ),
    ]
}

fn changes_of(tail: &Tail) -> Vec<Change> {
    let changes = tail.changes(None).expect("it was read whole");
    changes.expect("nothing is held").1
}

/// What a tail that was read whole says.
fn all_of(tail: &Tail) -> (Latest, Vec<Change>, Option<Vec<Background>>, ModelUse) {
    assert!(tail.is_whole());
    (
        tail.latest(),
        changes_of(tail),
        tail.background().expect("it was read whole"),
        tail.using(),
    )
}

/// The latest blocks without their to-do lists, which the end of a record may
/// not say.
fn latest_of(tail: &Tail) -> Vec<ConversationBlock> {
    let Latest {
        mut blocks,
        has_earlier,
        ..
    } = tail.latest();
    assert!(has_earlier);
    for block in &mut blocks {
        if let BlockBody::Tool { todos, .. } = &mut block.body {
            todos.clear();
        }
    }
    blocks
}

/// A record of `world` that grows is told from its end, and whole after that,
/// as a read from its start tells it at each length.
fn reads_the_same(world: &World, from_its_end: bool) {
    world.write(0..200);
    let readings = Readings::tiny();
    world.tells_the_same(&readings, 100);
    let mut tail = world.follow(&readings);
    assert_eq!(tail.read_latest().unwrap(), Found::Afresh);
    for turns in [200..203, 203..290] {
        world.write(turns);
        tail.read_latest().unwrap();
        assert_eq!(tail.is_whole(), !from_its_end);
        assert_eq!(latest_of(&tail), latest_of(&world.plainly()));
        assert_eq!(tail.using(), world.plainly().using());
        assert_eq!(tail.latest().before.is_none(), from_its_end);
    }
    world.tells_the_same(&readings, 100);

    // A conversation that went back is read again.
    let goes_back = world.backend.id().as_str() == "pi";
    tail.read().unwrap();
    assert_eq!(all_of(&tail), all_of(&world.plainly()));
    world.tells_the_same(&readings, 30);
    for turns in [290..291, 291..350] {
        world.write(turns);
        let found = tail.read_latest().unwrap();
        if goes_back && found == Found::Afresh {
            tail.read().unwrap();
        } else {
            assert!(matches!(found, Found::More { .. }), "read on: {found:?}");
        }
        assert_eq!(all_of(&tail), all_of(&world.plainly()));
    }
    world.tells_the_same(&readings, 30);
}

#[test]
fn a_claude_code_record_reads_the_same_from_wherever_it_is_read() {
    reads_the_same(&World::claude_code(), true);
}

#[test]
fn a_codex_record_reads_the_same_from_wherever_it_is_read() {
    reads_the_same(&World::codex(), true);
}

#[test]
fn an_antigravity_record_reads_the_same_from_wherever_it_is_read() {
    reads_the_same(&World::antigravity(), true);
}

#[test]
fn a_pi_record_reads_the_same_from_wherever_it_is_read() {
    reads_the_same(&World::pi(), true);
}

/// Floti keeps it short itself, so it is read from its start.
#[test]
fn an_opencode_record_reads_the_same_from_wherever_it_is_read() {
    reads_the_same(&World::opencode(), false);
}

#[tokio::test]
async fn the_rest_is_read_beside_the_end_and_told_as_a_start_over() {
    let world = World::claude_code();
    world.write(0..120);
    let readings = Readings::tiny();
    let mut tail = world.follow(&readings);
    tail.read_latest().unwrap();
    assert!(!tail.is_whole());
    assert_eq!(tail.latest().before, None);
    assert!(tail.stamp().is_some());
    assert_eq!(tail.changes(None), None, "not what its end says alone");
    assert_eq!(tail.background(), None, "nor what runs by that");
    let wake = Arc::new(Notify::new());
    tail.read_the_rest(&wake);
    let read = tokio::time::timeout(crate::testkit::PATIENCE, wake.notified());
    read.await.expect("the rest is read");
    assert!(tail.is_whole());
    assert_eq!(tail.read_latest().unwrap(), Found::Afresh);
    assert_eq!(all_of(&tail), all_of(&world.plainly()));
    assert_eq!(tail.changes(tail.stamp().as_ref()), Some(None));
    assert_eq!(tail.background(), Some(Some(Vec::new())));
    assert_eq!(tail.read_latest().unwrap(), Found::Same);
}

#[test]
fn a_record_is_read_once_for_all_and_each_is_told_what_is_new_to_it() {
    let world = World::claude_code();
    world.write(0..3);
    let readings = Readings::default();
    let (mut one, mut two) = (world.follow(&readings), world.follow(&readings));
    let mut looks = readings.look_in(&world.backend, ID.to_owned());
    assert!(Arc::ptr_eq(&one.reading, &two.reading) && Arc::ptr_eq(&one.reading, &looks.reading));
    assert_eq!(one.read().unwrap(), Found::Afresh);
    world.write(3..4);
    assert_eq!(looks.read().unwrap(), Found::Same);
    let Found::More { new, changed } = one.read().unwrap() else {
        panic!("it grew");
    };
    assert_eq!(
        (new[0].id.as_str(), changed[0].id.as_str()),
        ("u3:0", "l2:0")
    );
    assert_eq!(one.read().unwrap(), Found::Same);
    assert_eq!(two.read().unwrap(), Found::Afresh);

    // What shows more than was told starts over, so that no block is twice.
    world.write(4..5);
    one.read().unwrap();
    assert_eq!(two.latest().blocks.last(), one.latest().blocks.last());
    assert_eq!(two.read().unwrap(), Found::Afresh);
    assert_eq!(two.read().unwrap(), Found::Same);
}

#[test]
fn what_a_client_followed_is_kept_a_while_and_what_is_kept_is_bounded() {
    let world = World::claude_code();
    world.write(0..3);
    let readings = Readings::default();
    let start = Instant::now();
    let kept = |id: &str| readings.held(world.backend.id(), id).is_some();

    let mut tail = world.follow(&readings);
    tail.read().unwrap();
    readings.sweep(start + 2 * KEPT_FOR);
    assert!(kept(ID), "it is followed");
    drop(tail);
    readings.sweep(start);
    readings.sweep(start + KEPT_FOR / 2);
    assert!(kept(ID));
    // One that comes back finds it read.
    let mut again = world.follow(&readings);
    assert!(again.stamp().is_some());
    again.read().unwrap();
    drop(again);
    readings.sweep(start + KEPT_FOR);
    assert!(kept(ID), "counted from when the last one left");
    readings.sweep(start + 2 * KEPT_FOR);
    assert!(!kept(ID));

    drop(readings.look_in(&world.backend, ID.to_owned()));
    readings.sweep(start);
    assert!(!kept(ID), "no client followed it");

    for n in 0..=MOST_KEPT as u32 {
        drop(readings.follow(&world.backend, n.to_string()));
        readings.sweep(start + Duration::from_secs(n.into()));
    }
    assert!(!kept("0"), "the one left first");
    assert!(kept("1") && kept(&MOST_KEPT.to_string()));
}

#[test]
fn a_client_that_opens_a_kept_conversation_finds_a_newer_copy_at_once() {
    let world = World::claude_code();
    world.write(0..2);
    let readings = Readings::default();
    let mut tail = world.follow(&readings);
    tail.read().unwrap();
    drop(tail);

    // Its project was copied, and the agent goes on there.
    let folder = world.file.parent().unwrap().with_file_name("q");
    std::fs::create_dir_all(&folder).unwrap();
    let copy = folder.join(world.file.file_name().unwrap());
    let older = std::fs::read_to_string(&world.file).unwrap();
    let newer: String = claude_code(2)
        .iter()
        .map(|row| format!("{row}\n"))
        .collect();
    std::fs::write(&copy, older + &newer).unwrap();

    let mut tail = world.follow(&readings);
    assert_eq!(tail.read_latest().unwrap(), Found::Afresh);
    assert_eq!(tail.stamp().unwrap().file, copy);
}

/// Each place has a copy of a call that is still open there.
#[test]
fn a_reading_takes_what_its_places_hold_and_is_not_kept_where_that_is_too_much() {
    const PLACES: usize = 70;
    const LARGE: usize = 1024 * 1024;
    let large = "x".repeat(LARGE);
    let filler = "y".repeat(8 * 1024);
    let claude = |kind: &str, n: usize, content: Value| {
        json!({ "type": kind, "uuid": format!("u{n}"), "timestamp": "2026-10-09T08:53:20.000Z",
                "message": { "content": content } })
    };
    let pi = |n: usize, kind: &str, name: &str, value: Value| {
        json!({ "type": kind, "id": format!("e{n}"), "parentId": format!("e{}", n.wrapping_sub(1)),
                "timestamp": "2026-12-26T10:00:01.000Z", "display": true, "customType": "x",
                name: value })
    };
    let open = |kind: &str, n: usize, data: Value| json!({ "event": format!("session.{kind}"), "id": format!("evt_{n}"), "at": 20, "data": data });
    type Line<'a> = Box<dyn Fn(usize) -> Value + 'a>;
    let worlds: [(World, Value, Line<'_>); 3] = [
        (
            World::claude_code(),
            claude(
                "assistant",
                0,
                json!([{ "type": "tool_use", "id": "t", "name": "TodoWrite", "input": { "todos": large } }]),
            ),
            Box::new(|n| claude("user", n, json!(filler))),
        ),
        (
            World::pi(),
            pi(
                0,
                "message",
                "message",
                json!({ "role": "assistant", "content": [
                    { "type": "toolCall", "id": "c", "name": "write", "arguments": { "content": large } },
                ]}),
            ),
            Box::new(|n| pi(n, "custom_message", "content", json!(filler))),
        ),
        (
            World::opencode(),
            open(
                "tool.called",
                0,
                json!({ "assistantMessageID": "m", "id": "c", "name": "write", "input": { "content": large } }),
            ),
            Box::new(|n| {
                open(
                    "text.ended",
                    n,
                    json!({ "assistantMessageID": "m", "ordinal": n, "text": filler }),
                )
            }),
        ),
    ];
    for (world, call, line) in worlds {
        let id = world.backend.id().as_str().to_owned();
        let lines = std::iter::once(call).chain((1..=PLACES).map(line));
        world.append(&lines.map(|line| format!("{line}\n")).collect::<String>());
        let readings = Readings::tiny();
        let mut tail = world.follow(&readings);
        tail.read().unwrap();
        let bytes = tail.reading.with(Place::bytes).unwrap();
        assert!(bytes > PLACES * LARGE, "{id}: {bytes}");
        drop(tail);
        readings.sweep(Instant::now());
        assert!(readings.held(world.backend.id(), ID).is_none(), "{id}");
    }
}
