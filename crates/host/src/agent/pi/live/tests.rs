use std::path::PathBuf;
use std::sync::Arc;

use base64::prelude::{BASE64_STANDARD, Engine as _};
use floti_protocol::channels::sessions::ToolState;
use serde_json::json;

use super::*;
use crate::agent::AgentBackend;
use crate::conversation::{Found, Readings, Tail, page, whole};
use crate::testkit::{FakePi, TestDirs, pictures::png};

const ID: &str = "0b1d2e3f-0000-4000-8000-000000000001";

struct Fixture {
    backend: Arc<dyn AgentBackend>,
    file: PathBuf,
    dirs: TestDirs,
}

impl Fixture {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let fake = FakePi::install(&dirs);
        let folder = fake.agent_dir().join("sessions/--w--");
        std::fs::create_dir_all(&folder).unwrap();
        Self {
            backend: Arc::new(fake.backend()),
            file: folder.join(format!("2026-12-26T10-00-00-000Z_{ID}.jsonl")),
            dirs,
        }
    }

    /// Adds an entry named `id` after `parent`.
    fn add(&self, id: &str, parent: Option<&str>, mut entry: Value) {
        use std::io::Write as _;
        entry["id"] = json!(id);
        entry["parentId"] = json!(parent);
        entry["timestamp"] = json!("2026-12-26T10:00:01.000Z");
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)
            .unwrap();
        if file.metadata().unwrap().len() == 0 {
            let header = json!({ "type": "session", "version": 3, "id": ID, "cwd": "/w" });
            writeln!(file, "{header}").unwrap();
        }
        writeln!(file, "{entry}").unwrap();
    }

    fn message(&self, id: &str, parent: Option<&str>, message: Value) {
        self.add(id, parent, json!({ "type": "message", "message": message }));
    }

    fn says(&self, id: &str, parent: Option<&str>, text: &str) {
        self.message(id, parent, json!({ "role": "user", "content": text }));
    }

    fn tail(&self) -> Tail {
        Readings::default().follow(&self.backend, ID.to_owned())
    }

    fn blocks(&self) -> Vec<ConversationBlock> {
        let mut tail = self.tail();
        tail.read().unwrap();
        tail.latest().blocks
    }
}

fn answer(content: Value) -> Value {
    json!({ "role": "assistant", "content": content, "provider": "openai-codex",
            "model": "gpt-6-luna", "stopReason": "stop",
            "usage": { "input": 1000, "output": 10, "cacheRead": 5, "cacheWrite": 0, "totalTokens": 1015 } })
}

fn call(id: &str, name: &str, arguments: Value) -> Value {
    json!({ "type": "toolCall", "id": id, "name": name, "arguments": arguments })
}

fn result(of: &str, text: &str, more: Value) -> Value {
    let mut result = json!({ "role": "toolResult", "toolCallId": of, "isError": false,
                             "content": [{ "type": "text", "text": text }] });
    for (key, value) in more.as_object().unwrap() {
        result[key] = value.clone();
    }
    result
}

fn ids(blocks: &[ConversationBlock]) -> Vec<&str> {
    let short = |block: &'_ ConversationBlock| block.id.len().min(ID.len() + 1);
    blocks
        .iter()
        .map(|block| &block.id[short(block)..])
        .collect()
}

/// A tool block's name, summary, state and output.
fn tool(block: &ConversationBlock) -> (&str, &str, ToolState, Option<&str>) {
    let BlockBody::Tool {
        name,
        summary,
        state,
        output,
        ..
    } = &block.body
    else {
        panic!("{block:?} is no tool call");
    };
    let output = output.as_ref().map(|output| output.text.as_str());
    (name, summary, *state, output)
}

fn edits(block: &ConversationBlock) -> &[FileEdit] {
    match &block.body {
        BlockBody::Tool { edits, .. } => edits,
        other => panic!("{other:?} is no tool call"),
    }
}

#[test]
fn an_answer_is_its_thinking_its_words_and_its_calls_with_their_results() {
    let fx = Fixture::new();
    fx.says("u1", None, "change it");
    fx.message(
        "a1",
        Some("u1"),
        answer(json!([
            { "type": "thinking", "thinking": "Hm." },
            { "type": "text", "text": "On it." },
            call("c1", "bash", json!({ "command": "make", "timeout": 5 })),
            call("c2", "edit", json!({ "path": "a.rs", "edits": [{ "oldText": "x", "newText": "y" }] })),
            call("c3", "write", json!({ "path": "b.rs", "content": "one\ntwo\n" })),
        ])),
    );
    let patch = "--- a.rs\n+++ a.rs\n@@ -3,2 +3,2 @@\n keep\n-x\n+y\n";
    // In the order they ended.
    fx.message(
        "r2",
        Some("a1"),
        result("c2", "Edited.", json!({ "details": { "patch": patch } })),
    );
    fx.message(
        "r1",
        Some("r2"),
        result("c1", "no rule", json!({ "isError": true })),
    );
    fx.message("r3", Some("r1"), result("c3", "Wrote.", json!({})));

    let blocks = fx.blocks();
    assert_eq!(ids(&blocks), ["u1", "a1.0", "a1.1", "a1.2", "a1.3", "a1.4"]);
    assert_eq!(blocks[1].body, BlockBody::Thinking { text: "Hm.".into() });
    assert_eq!(
        blocks[2].body,
        BlockBody::Assistant {
            text: "On it.".into()
        }
    );
    assert_eq!(
        tool(&blocks[3]),
        ("bash", "make", ToolState::Failed, Some("no rule"))
    );
    assert_eq!(
        tool(&blocks[4]),
        ("edit", "a.rs", ToolState::Done, Some("Edited."))
    );
    let edit = &edits(&blocks[4])[0];
    assert_eq!((edit.added, edit.removed), (1, 1));
    assert_eq!(edit.hunks[0].old_start, Some(3));
    assert_eq!(edits(&blocks[5])[0].added, 2);

    // An edit whose result gives no diff is told from its call.
    fx.message(
        "a2",
        Some("r3"),
        answer(json!([call(
            "c4",
            "edit",
            json!({ "path": "a.rs",
            "edits": [{ "oldText": "y", "newText": "z" }] })
        )])),
    );
    fx.message("r4", Some("a2"), result("c4", "Edited.", json!({})));
    let blocks = fx.blocks();
    assert_eq!(edits(&blocks[6])[0].hunks[0].lines, ["-y", "+z"]);
}

#[test]
fn a_call_the_conversation_went_on_without_has_failed_and_an_error_is_told() {
    let fx = Fixture::new();
    fx.says("u1", None, "go");
    let mut stopped = answer(json!([call("c1", "bash", json!({ "command": "sleep 9" }))]));
    stopped["stopReason"] = json!("aborted");
    fx.message("a1", Some("u1"), stopped);
    let running = answer(json!([call("c2", "read", json!({ "path": "a" }))]));
    fx.message("a2", Some("a1"), running);
    let states = |blocks: &[ConversationBlock]| -> Vec<ToolState> {
        blocks[1..3].iter().map(|block| tool(block).2).collect()
    };
    let mut tail = fx.tail();
    tail.read().unwrap();
    assert_eq!(
        states(&tail.latest().blocks),
        [ToolState::Failed, ToolState::Running]
    );
    fx.says("u2", Some("a2"), "again");
    let mut failed = answer(json!([]));
    failed["stopReason"] = json!("error");
    failed["errorMessage"] = json!("Rate limited");
    fx.message("a3", Some("u2"), failed);
    tail.read().unwrap();
    let blocks = tail.latest().blocks;
    assert_eq!(states(&blocks), [ToolState::Failed; 2]);
    assert_eq!(
        tool(&blocks[4]),
        (
            "Error",
            "Rate limited",
            ToolState::Failed,
            Some("Rate limited")
        )
    );
}

#[test]
fn what_an_extension_and_pi_put_in_the_conversation_are_rows_of_their_own() {
    let fx = Fixture::new();
    fx.says("u1", None, "go");
    let entries = [
        json!({ "type": "message", "message": { "role": "bashExecution", "command": "git status",
                "output": "clean", "exitCode": 0, "cancelled": false } }),
        json!({ "type": "compaction", "summary": "We went.", "firstKeptEntryId": "u1" }),
        json!({ "type": "branch_summary", "summary": "It failed.", "fromId": "u1" }),
        json!({ "type": "custom_message", "customType": "ci", "content": "Green.", "display": true }),
        json!({ "type": "custom_message", "customType": "ci", "content": "Quiet.", "display": false }),
        json!({ "type": "custom", "customType": "ci", "data": { "n": 1 } }),
        json!({ "type": "a_type_to_come", "text": "What?" }),
    ];
    let mut parent = "u1".to_owned();
    for (n, entry) in entries.into_iter().enumerate() {
        let id = format!("e{n}");
        fx.add(&id, Some(&parent), entry);
        parent = id;
    }
    fx.says("u2", Some(&parent), "on");
    let blocks = fx.blocks();
    assert_eq!(ids(&blocks), ["u1", "e0", "e1", "e2", "e3", "u2"]);
    let done = ToolState::Done;
    assert_eq!(
        tool(&blocks[1]),
        ("bash", "git status", done, Some("clean"))
    );
    assert_eq!(
        tool(&blocks[2]),
        ("Compacted", "We went.", done, Some("We went."))
    );
    assert_eq!(tool(&blocks[4]), ("ci", "Green.", done, Some("Green.")));
}

#[test]
fn a_conversation_that_goes_back_is_read_again_on_the_way_it_took() {
    let fx = Fixture::new();
    fx.says("u1", None, "begin");
    fx.says("u2", Some("u1"), "the first way");
    let mut tail = fx.tail();
    assert!(matches!(tail.read(), Ok(Found::Afresh)));
    fx.says("u3", Some("u2"), "and on");
    assert!(matches!(tail.read(), Ok(Found::More { .. })));
    fx.says("u4", Some("u1"), "the other way");
    assert!(matches!(tail.read(), Ok(Found::Afresh)));
    assert_eq!(ids(&tail.latest().blocks), ["u1", "u4"]);
    fx.says("u5", Some("u4"), "on from it");
    assert!(matches!(tail.read(), Ok(Found::More { .. })));
    assert_eq!(ids(&tail.latest().blocks), ["u1", "u4", "u5"]);

    // Read from its start, it is the same.
    let all = whole(&fx.backend, ID, &|_| String::new()).unwrap().unwrap();
    assert_eq!(all.blocks.len(), 3);
    let before = page(
        &Readings::default(),
        &fx.backend,
        ID,
        &format!("{ID}:u5"),
        10,
    )
    .unwrap();
    assert_eq!(ids(&before.unwrap().blocks), ["u1", "u4"]);
}

#[test]
fn a_picture_a_message_names_is_the_file_until_pi_has_read_it_and_then_the_records_copy() {
    let fx = Fixture::new();
    let file = fx.dirs.root().join("a picture.png");
    let other = fx.dirs.root().join("another.png");
    fx.says(
        "u1",
        None,
        &format!("{}\n{}\nlook", file.display(), other.display()),
    );
    let block = |id: &str| format!("{ID}:{id}");
    let mut tail = fx.tail();
    tail.read().unwrap();
    let named = |tail: &Tail, index| tail.picture(&block("u1"), index).unwrap().1;
    assert_eq!(named(&tail, 0), PictureAt::File(file.clone()));
    fx.message(
        "a1",
        Some("u1"),
        answer(json!([call("c1", "read", json!({ "path": file }))])),
    );
    let image = json!({ "type": "image", "mimeType": "image/png",
                        "data": BASE64_STANDARD.encode(png(8, 6)) });
    fx.message(
        "r1",
        Some("a1"),
        json!({ "role": "toolResult", "toolCallId": "c1", "isError": false,
                "content": [{ "type": "text", "text": "Read image file" }, image] }),
    );
    let Found::More { changed, .. } = tail.read().unwrap() else {
        panic!("nothing more");
    };
    assert_eq!(changed[0].id, block("u1"));
    // One that follows the conversation and one that opens it now see the same.
    let mut opened = fx.tail();
    opened.read().unwrap();
    for tail in [&tail, &opened] {
        let blocks = tail.latest().blocks;
        assert_eq!(
            blocks[0].body,
            BlockBody::User {
                text: "look".into()
            }
        );
        let widths: Vec<_> = blocks[0].pictures.iter().map(|p| p.width).collect();
        assert_eq!(widths, [Some(8), None]);
        assert_eq!(blocks[1].pictures[0].width, Some(8));
        let (_, recorded) = tail.picture(&block("a1.0"), 0).unwrap();
        let PictureAt::Recorded { pointer, .. } = &recorded else {
            panic!("{recorded:?} is not in the record");
        };
        assert_eq!(pointer, "/message/content/1/data");
        assert_eq!(named(tail, 0), recorded);
        assert_eq!(named(tail, 1), PictureAt::File(other.clone()));
    }
}

#[test]
fn the_context_is_as_pi_says_while_it_runs_and_as_its_last_answer_said_after() {
    let fx = Fixture::new();
    let using = |tokens: Option<u64>, window| ModelUse {
        model: Some("openai-codex/gpt-6-luna".to_owned()),
        context: tokens.map(|tokens| ContextUse { tokens, window }),
    };
    fx.says("u1", None, "go");
    let said = answer(json!([{ "type": "text", "text": "Done." }]));
    fx.message("a1", Some("u1"), said.clone());
    // One that was stopped counts nothing.
    let mut stopped = said;
    stopped["stopReason"] = json!("aborted");
    stopped["usage"]["totalTokens"] = json!(5);
    fx.message("a2", Some("a1"), stopped);
    let mut tail = fx.tail();
    tail.read().unwrap();
    let ended = LaunchedWith::default();
    assert_eq!(tail.counted(&ended), using(Some(1015), None));
    assert_eq!(tail.counted_stamp(&ended), None);

    let folder = fx.dirs.folder("a launch");
    let running = LaunchedWith {
        folder: Some(folder.clone()),
        ..LaunchedWith::default()
    };
    let note = |tokens: Value| {
        let note = json!({ "version": 1, "sessionId": ID, "contextTokens": tokens,
                           "contextWindow": 272_000, "commands": [] });
        std::fs::write(note::file_in(&folder), note.to_string()).unwrap();
    };
    // Not as long as `null`: two writes in one tick of the clock still differ.
    note(json!(20_000));
    let before = tail.counted_stamp(&running);
    assert_eq!(tail.counted(&running), using(Some(20_000), Some(272_000)));
    note(Value::Null);
    assert_ne!(tail.counted_stamp(&running), before, "it is counted again");
    assert_eq!(tail.counted(&running), using(None, None));

    fx.add(
        "k1",
        Some("a2"),
        json!({ "type": "compaction", "summary": "Short." }),
    );
    fx.add(
        "m1",
        Some("k1"),
        json!({ "type": "model_change", "provider": "ollama", "modelId": "demo:7b" }),
    );
    tail.read().unwrap();
    let now = tail.counted(&ended);
    assert_eq!(now.model.as_deref(), Some("ollama/demo:7b"));
    assert_eq!(now.context, None);
}
