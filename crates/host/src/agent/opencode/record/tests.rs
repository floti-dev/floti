use floti_protocol::channels::sessions::ToolState;

use super::*;

/// What a conversation of `lines` shows, and its reader.
fn read(lines: &[Value]) -> (Vec<ConversationBlock>, Reader) {
    let mut reader = Reader::default();
    let mut blocks: Vec<ConversationBlock> = Vec::new();
    for line in lines {
        let mut changes = Vec::new();
        reader.line(LineAt::default(), line.to_string().as_bytes(), &mut changes);
        for change in changes {
            match change {
                BlockChange::New(block) => {
                    assert!(
                        blocks.iter().all(|held| held.id != block.id),
                        "{} twice",
                        block.id
                    );
                    blocks.push(block);
                }
                BlockChange::Changed(block) => {
                    let held = blocks.iter_mut().find(|held| held.id == block.id);
                    *held.expect("a block told before") = block;
                }
                BlockChange::Pictured { .. } => {}
            }
        }
    }
    (blocks, reader)
}

fn event(kind: &str, data: Value) -> Value {
    json!({ "event": format!("session.{kind}"), "id": format!("evt_{kind}"), "at": 20, "data": data })
}

fn message(kind: &str, id: &str, fields: Value) -> Value {
    let mut message = json!({ "id": id, "type": kind, "time": { "created": 10 } });
    for (name, value) in fields.as_object().unwrap() {
        message[name] = value.clone();
    }
    serde_json::from_str(&message_line(message)).unwrap()
}

/// Each block as its id, and its text or its call.
fn shown(blocks: &[ConversationBlock]) -> Vec<(String, String)> {
    let said = |body: &BlockBody| match body {
        BlockBody::User { text } => format!("user {text}"),
        BlockBody::Assistant { text } => format!("agent {text}"),
        BlockBody::Thinking { text } => format!("thinks {text}"),
        BlockBody::Tool {
            name,
            summary,
            state,
            output,
            ..
        } => {
            let output = output.as_ref().map_or("", |output| &output.text);
            format!("{name}({summary}) {state:?} {output}")
        }
    };
    let each = blocks.iter();
    each.map(|block| (block.id.clone(), said(&block.body)))
        .collect()
}

const PATCH: &str = "--- a.txt\n+++ a.txt\n@@ -1,1 +1,1 @@\n-old\n+new\n";

/// One turn, as its events came.
fn turn_as_events() -> Vec<Value> {
    let answer = json!({ "assistantMessageID": "msg_a" });
    let with = |more: Value| {
        let mut data = answer.clone();
        for (name, value) in more.as_object().unwrap() {
            data[name] = value.clone();
        }
        data
    };
    let model = json!({ "providerID": "standin", "id": "fast", "variant": "high" });
    let files = json!([{ "file": "/w/a.txt", "patch": PATCH, "additions": 1, "deletions": 1, "status": "modified" }]);
    vec![
        event(
            "inbox.delivered",
            json!({ "inboxID": "msg_u", "item": { "type": "user", "payload": { "text": "change it" } } }),
        ),
        event("step.started", with(json!({ "model": model }))),
        event(
            "reasoning.ended",
            with(json!({ "ordinal": 0, "text": "hm" })),
        ),
        event(
            "text.ended",
            with(json!({ "ordinal": 0, "text": "On it." })),
        ),
        event(
            "tool.called",
            with(json!({ "id": "call_1", "name": "edit", "input": { "path": "a.txt" } })),
        ),
        event(
            "tool.success",
            with(
                json!({ "id": "call_1", "content": [{ "type": "text", "text": "Edited." }], "metadata": { "files": files } }),
            ),
        ),
        event("text.ended", with(json!({ "ordinal": 1, "text": "Done." }))),
        event(
            "step.ended",
            with(
                json!({ "tokens": { "input": 1000, "output": 20, "reasoning": 4, "cache": { "read": 200, "write": 0 } } }),
            ),
        ),
        event("execution.succeeded", json!({})),
    ]
}

/// The same turn, as OpenCode keeps it.
fn turn_as_messages() -> Vec<Value> {
    let files = json!([{ "file": "/w/a.txt", "patch": PATCH, "additions": 1, "deletions": 1, "status": "modified" }]);
    vec![
        message("user", "msg_u", json!({ "text": "change it" })),
        message(
            "assistant",
            "msg_a",
            json!({
                "model": { "providerID": "standin", "id": "fast" },
                "tokens": { "input": 1000, "output": 20, "reasoning": 4, "cache": { "read": 200, "write": 0 } },
                "content": [
                    { "type": "reasoning", "text": "hm" },
                    { "type": "text", "text": "On it." },
                    { "type": "tool", "id": "call_1", "name": "edit", "time": { "created": 11 },
                      "state": { "status": "completed", "input": { "path": "a.txt" },
                                 "content": [{ "type": "text", "text": "Edited." }], "metadata": { "files": files } } },
                    { "type": "text", "text": "Done." },
                ],
            }),
        ),
    ]
}

#[test]
fn a_turn_reads_the_same_from_its_events_and_as_opencode_keeps_it() {
    let (live, reader) = read(&turn_as_events());
    let (kept, past) = read(&turn_as_messages());
    let expected = [
        ("msg_u", "user change it"),
        ("msg_a.thought0", "thinks hm"),
        ("msg_a.text0", "agent On it."),
        ("msg_a.call_1", "edit(a.txt) Done Edited."),
        ("msg_a.text1", "agent Done."),
    ]
    .map(|(id, said)| (id.to_owned(), said.to_owned()));
    assert_eq!(shown(&live), expected);
    assert_eq!(shown(&kept), expected);
    for (blocks, reader) in [(&live, &reader), (&kept, &past)] {
        let BlockBody::Tool { edits, .. } = &blocks[3].body else {
            panic!("a call: {:?}", blocks[3]);
        };
        assert_eq!(edits[0].path, "a.txt");
        assert_eq!(edits[0].hunks[0].lines, ["-old", "+new"]);
        let using = reader.using();
        assert_eq!(using.model.as_deref(), Some("standin/fast"));
        assert_eq!(using.context.unwrap().tokens, 1224);
    }

    // A reopened session's file has some of them twice.
    let (both, _) = read(&[turn_as_messages(), turn_as_events()].concat());
    assert_eq!(shown(&both), expected);
}

#[test]
fn a_turn_that_stops_gives_up_its_calls_and_says_a_failure_once() {
    let call = event(
        "tool.called",
        json!({ "assistantMessageID": "msg_a", "id": "call_1", "name": "shell", "input": { "command": "make" } }),
    );
    let (stopped, _) = read(&[
        call.clone(),
        event(
            "step.failed",
            json!({ "assistantMessageID": "msg_a", "error": { "type": "aborted", "message": "Aborted" } }),
        ),
        event("execution.interrupted", json!({})),
    ]);
    assert_eq!(stopped.len(), 1);
    assert!(matches!(
        stopped[0].body,
        BlockBody::Tool {
            state: ToolState::Failed,
            ..
        }
    ));

    let error = json!({ "type": "unknown", "message": "no such model" });
    let (failed, _) = read(&[
        event(
            "step.failed",
            json!({ "assistantMessageID": "msg_a", "error": error }),
        ),
        event("execution.failed", json!({ "error": error })),
    ]);
    assert_eq!(
        shown(&failed),
        [(
            "msg_a.error".to_owned(),
            "Error(no such model) Failed no such model".to_owned()
        )]
    );
}

#[test]
fn what_goes_on_in_the_background_is_there_until_its_end_is_told() {
    let called = |id: &str, name: &str, input: Value, metadata: Value| {
        let of = json!({ "assistantMessageID": "msg_a", "id": id });
        let (mut call, mut came) = (of.clone(), of);
        call["name"] = json!(name);
        call["input"] = input;
        came["metadata"] = metadata;
        [event("tool.called", call), event("tool.success", came)]
    };
    let mut lines = [
        called(
            "call_1",
            "shell",
            json!({ "command": "a > b" }),
            json!({ "shellID": "sh_1", "status": "running" }),
        ),
        called(
            "call_2",
            "subagent",
            json!({ "description": "look around", "prompt": "Look." }),
            json!({ "sessionID": "ses_c", "status": "running" }),
        ),
        called(
            "call_3",
            "shell",
            json!({ "command": "ls" }),
            json!({ "status": "completed" }),
        ),
    ]
    .concat();
    let running = |reader: &Reader| -> Vec<String> {
        let running = reader.background().unwrap().into_iter();
        running.map(|each| each.task.name).collect()
    };
    let (_, reader) = read(&lines);
    assert_eq!(running(&reader), ["a > b", "look around"]);

    let ended = |id: &str, text: &str, metadata: Value| {
        let payload = json!({ "text": text, "description": "a > b", "metadata": metadata });
        event(
            "inbox.delivered",
            json!({ "inboxID": id, "item": { "type": "synthetic", "payload": payload } }),
        )
    };
    lines.push(ended(
        "msg_1",
        "<background-result kind=\"shell\" id=\"job_1\" state=\"completed\" command=\"a > b\">\nIt is over.\n</background-result>",
        json!({ "shellID": "sh_1" }),
    ));
    let (_, reader) = read(&lines);
    assert_eq!(running(&reader), ["look around"]);
    lines.push(ended(
        "msg_2",
        "<background-result kind=\"subagent\" sessionID=\"ses_c\">\nNothing there.\n</background-result>",
        json!({}),
    ));
    let (blocks, reader) = read(&lines);
    assert!(running(&reader).is_empty());
    let told = shown(&blocks);
    assert_eq!(
        told[3].1,
        "Command finished(It is over.) Done It is over.".to_owned()
    );
    assert_eq!(
        told[4].1,
        "Subagent finished(Nothing there.) Done Nothing there."
    );
}

#[test]
fn what_the_plugin_notes_runs_before_its_call_is_told_and_not_again_after_its_end() {
    let of = json!({ "assistantMessageID": "msg_a", "id": "call_1" });
    let metadata = json!({ "shellID": "sh_1", "status": "running" });
    let (mut call, mut came) = (of.clone(), of);
    call["name"] = json!("shell");
    call["input"] = json!({ "command": "a > b" });
    came["metadata"] = metadata.clone();
    let noted = json!({ "name": "shell", "input": { "command": "a > b" }, "metadata": metadata });
    let ended = json!({
        "text": "<background-result kind=\"shell\" id=\"job_1\">\nIt is over.\n</background-result>",
        "metadata": { "shellID": "sh_1" },
    });
    let lines = [
        json!({ "background": noted, "at": 20 }),
        event("tool.called", call),
        event("synthetic", ended),
        event("tool.success", came),
    ];
    let running = |lines: &[Value]| -> Vec<String> {
        let (_, reader) = read(lines);
        let running = reader.background().unwrap().into_iter();
        running.map(|each| each.task.name).collect()
    };
    assert_eq!(running(&lines[..1]), ["a > b"]);
    assert_eq!(running(&lines[..2]), ["a > b"]);
    assert!(running(&lines).is_empty());
    let told_in_order = [lines[0].clone(), lines[1].clone(), lines[3].clone()];
    assert_eq!(running(&told_in_order), ["a > b"], "once");
}

#[test]
fn a_summary_a_command_of_the_users_and_what_came_before_are_rows() {
    let shell = json!({ "id": "sh_1", "command": "ls", "status": "running" });
    let mut over = shell.clone();
    over["status"] = json!("exited");
    over["exit"] = json!(1);
    let lines = [
        json!({ "earlier": 5 }),
        event("shell.started", json!({ "shell": shell })),
        event(
            "shell.ended",
            json!({ "shell": over, "output": { "output": "none" } }),
        ),
        message(
            "shell",
            "msg_s",
            json!({ "shellID": "sh_1", "command": "ls", "status": "exited", "exit": 0 }),
        ),
        event("compaction.ended", json!({ "text": "All of it." })),
        json!({ "undone": message("user", "msg_u", json!({ "text": "not this" })) }),
        json!({ "session": { "id": "ses_1" } }),
        json!("not a line"),
    ];
    let (blocks, reader) = read(&lines);
    let names: Vec<String> = shown(&blocks).into_iter().map(|(_, said)| said).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names[0].starts_with("Earlier messages("));
    assert_eq!(names[1], "shell(ls) Done ");
    assert_eq!(names[2], "Compacted(All of it.) Done All of it.");
    assert_eq!(blocks[2].id, "msg_compaction.ended");
    assert_eq!(reader.using().context, None);
}

#[test]
fn a_picture_is_where_its_file_is_and_its_bytes_are_in_no_line() {
    let path = std::env::temp_dir().join("a picture.png");
    let uri = url::Url::from_file_path(&path).unwrap().to_string();
    let file = |uri: &str, tag: &str| {
        json!({ "name": "a picture.png", "mime": "image/png", "data": "AAAA",
                "source": { "type": "uri", "uri": uri }, "mention": { "text": tag } })
    };
    let sent = message(
        "user",
        "msg_u",
        json!({
            "text": "[Image 1][Image 2]look",
            "files": [file(&uri, "[Image 1]"), file(&path.to_string_lossy(), "[Image 2]")],
            "native": { "key": "secret" },
        }),
    );
    let line = sent.to_string();
    assert!(!line.contains("AAAA") && !line.contains("secret"), "{line}");
    let (blocks, _) = read(&[sent]);
    assert_eq!(shown(&blocks)[0].1, "user look");
    assert_eq!(blocks[0].pictures.len(), 2);
}
