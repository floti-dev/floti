//! A client on 4.17 still reads what a host on 4.18 sends: protocol 4.18
//! adds a tool call's file edits and to-do list, the prompt a session waits
//! on and the request that answers it, and changes nothing else.

use floti_protocol::channel::{from_payload, to_payload};
use floti_protocol::channels::sessions::{
    BlockBody, ConversationBlock, ConversationEvent, DiffHunk, EditChange, FileEdit, PromptAction,
    PromptAnswer, SessionActivity, SessionActivityState, SessionPrompt, TodoItem, TodoState,
    ToolState,
};
use floti_protocol::record::{Change, Part, differences, records, records_dir};
use floti_protocol::version::negotiate;
use floti_protocol::{PROTOCOL_VERSION, ProtocolVersion};
use serde::Deserialize;
use serde_json::{Value, json};

const V4_17: ProtocolVersion = ProtocolVersion::new(4, 17);
const V4_18: ProtocolVersion = ProtocolVersion::new(4, 18);

/// A tool block and a session's activity as 4.17 declared them.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum BlockBodyV417 {
    Tool {
        name: String,
        summary: String,
        state: ToolState,
        output: Option<Value>,
    },
}

#[derive(Debug, PartialEq, Deserialize)]
struct BlockV417 {
    id: String,
    at: u64,
    #[serde(flatten)]
    body: BlockBodyV417,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
enum EventV417 {
    Update { block: BlockV417 },
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivityV417 {
    id: u64,
    activity: Option<SessionActivity>,
    waiting_for: Option<String>,
    message: Option<String>,
    conversation_id: Option<String>,
}

fn record_text(version: ProtocolVersion) -> String {
    records(&records_dir())
        .unwrap()
        .into_iter()
        .find_map(|(found, text)| (found == version).then_some(text))
        .unwrap_or_else(|| panic!("there is no record of {version}"))
}

fn edit() -> FileEdit {
    FileEdit {
        path: "src/old.rs".into(),
        change: EditChange::Moved,
        moved_to: Some("src/new.rs".into()),
        added: 1,
        removed: 0,
        hunks: vec![DiffHunk {
            old_start: Some(3),
            new_start: Some(3),
            lines: vec![" one".into(), "+two".into()],
        }],
        truncated: false,
    }
}

fn update(edits: Vec<FileEdit>, todos: Vec<TodoItem>) -> ConversationEvent {
    ConversationEvent::Update {
        block: ConversationBlock {
            id: "a:1".into(),
            at: 7,
            body: BlockBody::Tool {
                name: "Edit".into(),
                summary: "src/old.rs".into(),
                state: ToolState::Done,
                output: None,
                edits,
                todos,
                artifact: None,
            },
            pictures: Vec::new(),
        },
    }
}

#[test]
fn protocol_4_18_adds_edits_todos_and_prompts_and_changes_nothing_else() {
    assert!(PROTOCOL_VERSION >= V4_18);
    let differences = differences(&record_text(V4_17), &record_text(V4_18)).unwrap();
    // The two that gained an optional field.
    let changed: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.change != Change::Added)
        .map(|difference| difference.name.as_str())
        .collect();
    assert_eq!(changed, ["ConversationBlock", "SessionActivityState"]);
    let channels: Vec<&str> = differences
        .iter()
        .filter(|difference| difference.part == Part::Channel)
        .map(|difference| difference.name.as_str())
        .collect();
    assert_eq!(channels, ["session:answerPrompt"]);
}

#[test]
fn a_4_17_client_is_welcomed() {
    assert_eq!(negotiate(V4_18, V4_17), Ok(V4_17));
}

#[test]
fn a_4_17_client_reads_a_tool_block_with_edits_and_todos() {
    let todos = vec![TodoItem {
        text: "Write it".into(),
        state: TodoState::Now,
    }];
    let event = update(vec![edit()], todos);
    let payload = to_payload(&event).unwrap();
    assert_eq!(from_payload::<ConversationEvent>(&payload).unwrap(), event);
    let block = &from_payload::<Value>(&payload).unwrap()["block"];
    assert_eq!(
        block["edits"],
        json!([{
            "path": "src/old.rs", "change": "moved", "movedTo": "src/new.rs",
            "added": 1, "removed": 0, "truncated": false,
            "hunks": [{ "oldStart": 3, "newStart": 3, "lines": [" one", "+two"] }],
        }])
    );
    assert_eq!(
        block["todos"],
        json!([{ "text": "Write it", "state": "now" }])
    );
    let EventV417::Update { block } = from_payload(&payload).unwrap();
    assert_eq!(
        block,
        BlockV417 {
            id: "a:1".into(),
            at: 7,
            body: BlockBodyV417::Tool {
                name: "Edit".into(),
                summary: "src/old.rs".into(),
                state: ToolState::Done,
                output: None,
            },
        }
    );
}

#[test]
fn a_tool_block_with_neither_is_what_4_17_sent() {
    let event = update(Vec::new(), Vec::new());
    let payload = to_payload(&event).unwrap();
    assert_eq!(
        from_payload::<Value>(&payload).unwrap()["block"],
        json!({
            "id": "a:1", "at": 7, "kind": "tool", "name": "Edit",
            "summary": "src/old.rs", "state": "done", "output": null,
        })
    );
    assert_eq!(from_payload::<ConversationEvent>(&payload).unwrap(), event);
}

#[test]
fn a_4_17_client_reads_a_session_that_waits_on_a_prompt() {
    let mut state = SessionActivityState {
        id: 12,
        activity: Some(SessionActivity::Waiting),
        waiting_for: Some("permission prompt".into()),
        message: None,
        progress: None,
        doing: None,
        conversation_id: None,
        prompt: Some(SessionPrompt {
            id: "12-3".into(),
            action: PromptAction::Run,
            tool: "Bash".into(),
            text: "cargo test".into(),
            description: None,
            edits: None,
            answers: vec![PromptAnswer::AllowOnce, PromptAnswer::Deny],
        }),
    };
    let payload = to_payload(&state).unwrap();
    assert_eq!(
        from_payload::<Value>(&payload).unwrap()["prompt"],
        json!({
            "id": "12-3", "action": "run", "tool": "Bash", "text": "cargo test",
            "answers": ["allowOnce", "deny"],
        })
    );
    let read: ActivityV417 = from_payload(&payload).unwrap();
    assert_eq!(read.waiting_for.as_deref(), Some("permission prompt"));

    state.prompt = None;
    let payload = to_payload(&state).unwrap();
    let sent: Value = from_payload(&payload).unwrap();
    assert!(sent.get("prompt").is_none());
}
