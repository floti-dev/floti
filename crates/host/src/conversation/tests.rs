//! A tail over a transcript a test writes as Claude Code writes one: what it
//! reads as the file grows, is cut, replaced, goes and comes back, and what a
//! page of earlier blocks holds.

use std::fs::OpenOptions;
use std::io::Write as _;

use base64::prelude::{BASE64_STANDARD, Engine as _};
use floti_protocol::channels::sessions::{BlockPicture, EditChange, TodoState};
use serde_json::json;

use super::*;
use crate::agent::edits;
use crate::agent::live::{todo, tool_call, tool_failed, tool_result, with_edits, with_todos};
use crate::agent::{ClaudeCodeBackend, claude_code::ClaudeCodeSettings};
use crate::platform::process_tree::Native as NativeTree;
use crate::testkit::{TestDirs, pictures};

const ID: &str = "0b9e2f6a-1c1d-4a57-9d2e-5c0f3a7b8d10";

struct Fixture {
    backend: Arc<dyn AgentBackend>,
    file: PathBuf,
    _dirs: TestDirs,
}

impl Fixture {
    /// A Claude Code whose project folder is there, with nothing recorded.
    fn new() -> Self {
        let dirs = TestDirs::new();
        let config_dir = dirs.home.join(".claude");
        let folder = config_dir.join("projects").join("C--work-a b");
        std::fs::create_dir_all(&folder).unwrap();
        let settings = ClaudeCodeSettings {
            search_first: Vec::new(),
            program: "claude".into(),
            leading_args: Vec::new(),
            config_dir,
            pass_config_dir: true,
            sign_in_var: None,
        };
        Self {
            _dirs: dirs,
            backend: Arc::new(ClaudeCodeBackend::new(settings, Arc::new(NativeTree))),
            file: folder.join(format!("{ID}.jsonl")),
        }
    }

    fn tail(&self) -> Tail {
        Tail::new(Arc::clone(&self.backend), ID.to_owned())
    }

    fn write(&self, text: &str) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    fn page(&self, before: &str, limit: usize) -> Option<ConversationPage> {
        page(&self.backend, ID, before, limit).unwrap()
    }
}

fn row(kind: &str, uuid: &str, content: serde_json::Value) -> String {
    let row = json!({
        "type": kind, "uuid": uuid, "timestamp": "2026-10-09T08:53:20.000Z",
        "message": { "content": content },
    });
    format!("{row}\n")
}

fn prompt(uuid: &str) -> String {
    row("user", uuid, json!(format!("say {uuid}")))
}

fn call(uuid: &str) -> String {
    row(
        "assistant",
        uuid,
        json!([{ "type": "tool_use", "id": uuid, "name": "Read", "input": { "file_path": uuid } }]),
    )
}

fn result(uuid: &str, of: &str, text: &str) -> String {
    row(
        "user",
        uuid,
        json!([{ "type": "tool_result", "tool_use_id": of, "content": text }]),
    )
}

fn ids(blocks: &[ConversationBlock]) -> Vec<&str> {
    blocks.iter().map(|block| block.id.as_str()).collect()
}

fn state(block: &ConversationBlock) -> ToolState {
    match block.body {
        BlockBody::Tool { state, .. } => state,
        _ => panic!("{block:?} is no tool call"),
    }
}

#[test]
fn a_tail_reads_the_record_once_then_only_what_was_added() {
    let fx = Fixture::new();
    let mut tail = fx.tail();
    fx.write(&(prompt("u1") + &call("a1")));
    assert_eq!(tail.read().unwrap(), Found::Afresh);
    let (blocks, has_earlier) = tail.latest();
    assert_eq!(ids(&blocks), ["u1:0", "a1:0"]);
    assert!(!has_earlier);
    assert_eq!(tail.read().unwrap(), Found::Same);

    // A result for a call read before, and a call answered in one read.
    fx.write(&(result("r1", "a1", "one") + &call("a2") + &result("r2", "a2", "two")));
    let Found::More { new, changed } = tail.read().unwrap() else {
        panic!("the record grew");
    };
    assert_eq!((ids(&new), ids(&changed)), (vec!["a2:0"], vec!["a1:0"]));
    assert_eq!(
        (state(&new[0]), state(&changed[0])),
        (ToolState::Done, ToolState::Done)
    );
    let (blocks, _) = tail.latest();
    assert_eq!(blocks[1], changed[0]);
}

/// The result of the call `of`: a picture of `bytes`, called a `kind`.
fn seen(uuid: &str, of: &str, kind: &str, bytes: &[u8]) -> String {
    let data = BASE64_STANDARD.encode(bytes);
    row(
        "user",
        uuid,
        json!([{ "type": "tool_result", "tool_use_id": of, "content": [
            { "type": kind, "source": { "type": "base64", "data": data } },
        ]}]),
    )
}

#[test]
fn a_picture_is_read_from_the_line_it_was_found_in_however_the_record_grew() {
    let fx = Fixture::new();
    let mut tail = fx.tail();
    let read = |tail: &Tail, block: &str| {
        let (record, at) = tail.picture(block, 0)?;
        Some(picture::piece(&record, &at, 0, &[]).map(|piece| piece.body.0))
    };
    let (one, two) = (pictures::png(1, 1), pictures::png(2, 2));
    fx.write(&(prompt("ué") + &call("a1") + &seen("r1", "a1", "image", &one) + &call("a2")));
    tail.read().unwrap();
    assert_eq!(read(&tail, "a1:0"), Some(Ok(one.clone())));
    assert_eq!(read(&tail, "a2:0"), None, "not read yet");
    assert_eq!(read(&tail, "ué:0"), None);

    fx.write(&seen("r2", "a2", "image", &two));
    let Found::More { changed, .. } = tail.read().unwrap() else {
        panic!("the record grew");
    };
    assert_eq!(changed[0].pictures.len(), 1);
    assert_eq!(read(&tail, "a2:0"), Some(Ok(two)));
    // Every block's stay known, past the latest ones a client is given.
    let later: String = (0..=CONVERSATION_BLOCKS)
        .map(|n| prompt(&format!("p{n}")))
        .collect();
    fx.write(&later);
    tail.read().unwrap();
    assert!(!ids(&tail.latest().0).contains(&"a1:0"));
    assert_eq!(read(&tail, "a1:0"), Some(Ok(one)));
    assert_eq!(tail.picture("a1:0", 1), None);

    // Rewritten since: what is at that line now is no picture.
    std::fs::write(&fx.file, prompt("u9").repeat(9)).unwrap();
    assert!(read(&tail, "a1:0").unwrap().is_err());
}

#[test]
fn a_line_still_being_written_is_read_once_it_ends() {
    let fx = Fixture::new();
    let mut tail = fx.tail();
    let half = row("user", "u2", json!("café"));
    // Cut inside the two bytes of the é.
    let cut = half.find('é').unwrap() + 1;
    fx.write(&prompt("u1"));
    let mut file = OpenOptions::new().append(true).open(&fx.file).unwrap();
    file.write_all(&half.as_bytes()[..cut]).unwrap();
    assert_eq!(tail.read().unwrap(), Found::Afresh);
    assert_eq!(ids(&tail.latest().0), ["u1:0"]);
    file.write_all(&half.as_bytes()[cut..half.len() - 1])
        .unwrap();
    assert_eq!(tail.read().unwrap(), Found::Same);
    file.write_all(b"\n").unwrap();
    let Found::More { new, .. } = tail.read().unwrap() else {
        panic!("the line ended");
    };
    assert_eq!(
        new[0].body,
        BlockBody::User {
            text: "café".into()
        }
    );
}

#[test]
fn a_record_that_shrank_or_was_replaced_is_read_from_its_start() {
    let fx = Fixture::new();
    let mut tail = fx.tail();
    fx.write(&(prompt("u1") + &prompt("u2")));
    tail.read().unwrap();
    std::fs::write(&fx.file, prompt("u3")).unwrap();
    assert_eq!(tail.read().unwrap(), Found::Afresh);
    assert_eq!(ids(&tail.latest().0), ["u3:0"]);
    // Longer than it was, and not what it was.
    std::fs::write(&fx.file, prompt("u4") + &prompt("u5") + &prompt("u6")).unwrap();
    assert_eq!(tail.read().unwrap(), Found::Afresh);
    assert_eq!(ids(&tail.latest().0), ["u4:0", "u5:0", "u6:0"]);
}

#[test]
fn a_record_that_goes_is_none_and_one_that_cannot_be_read_is_an_error() {
    let fx = Fixture::new();
    let mut tail = fx.tail();
    fx.write(&prompt("u1"));
    tail.read().unwrap();
    std::fs::remove_file(&fx.file).unwrap();
    assert_eq!(tail.read().unwrap(), Found::NoRecord);
    // The folder of the records is a file: it cannot be listed.
    let projects = fx.file.ancestors().nth(2).unwrap();
    std::fs::remove_dir_all(projects).unwrap();
    std::fs::write(projects, "").unwrap();
    tail.look_again();
    let why = without_path(&tail.read().unwrap_err());
    assert!(!why.contains("projects") && !why.contains(ID), "{why}");
    std::fs::remove_file(projects).unwrap();
    std::fs::create_dir_all(fx.file.parent().unwrap()).unwrap();
    fx.write(&prompt("u2"));
    assert_eq!(tail.read().unwrap(), Found::Afresh);
}

#[test]
fn a_tail_moves_to_the_copy_its_agent_writes_to() {
    let fx = Fixture::new();
    fx.write(&prompt("u1"));
    let other = fx.file.parent().unwrap().with_file_name("C--work-copy");
    std::fs::create_dir_all(&other).unwrap();
    let other = other.join(fx.file.file_name().unwrap());
    std::fs::copy(&fx.file, &other).unwrap();
    let mut tail = fx.tail();
    assert_eq!(tail.read().unwrap(), Found::Afresh);
    assert_eq!(tail.read().unwrap(), Found::Same, "two alike");
    let Some(Watched::Record(reading)) = tail.watched() else {
        panic!("it reads one of them");
    };
    let written = if reading == other { &fx.file } else { &other };
    OpenOptions::new()
        .append(true)
        .open(written)
        .unwrap()
        .write_all(prompt("u2").as_bytes())
        .unwrap();
    assert_eq!(tail.read().unwrap(), Found::Afresh);
    assert_eq!(ids(&tail.latest().0), ["u1:0", "u2:0"]);
    assert_eq!(tail.watched(), Some(Watched::Record(written.clone())));
    assert_eq!(tail.read().unwrap(), Found::Same);
}

#[test]
fn a_missing_record_is_searched_for_when_asked_and_now_and_then() {
    let fx = Fixture::new();
    let start = Instant::now();
    let mut asked = fx.tail();
    let mut waited = fx.tail();
    for tail in [&mut asked, &mut waited] {
        assert_eq!(tail.read_at(start).unwrap(), Found::NoRecord);
        assert!(matches!(tail.watched(), Some(Watched::Under { .. })));
    }
    fx.write(&prompt("u1"));
    let early = start + SEARCH_EVERY / 2;
    assert_eq!(waited.read_at(early).unwrap(), Found::NoRecord);
    asked.look_again();
    assert_eq!(asked.read_at(early).unwrap(), Found::Afresh);
    assert_eq!(waited.read_at(start + SEARCH_EVERY).unwrap(), Found::Afresh);
}

#[test]
fn a_long_conversation_keeps_its_latest_blocks_and_pages_hold_the_rest() {
    let fx = Fixture::new();
    let text: String = (0..450).map(|n| prompt(&format!("u{n}"))).collect();
    fx.write(&text);
    let mut tail = fx.tail();
    tail.read().unwrap();
    let (blocks, has_earlier) = tail.latest();
    assert_eq!(blocks.len(), CONVERSATION_BLOCKS);
    assert_eq!(blocks[0].id, "u250:0");
    assert!(has_earlier);

    let earlier = fx.page("u250:0", 1000).unwrap();
    assert_eq!(earlier.blocks.len(), CONVERSATION_BLOCKS);
    assert_eq!(earlier.blocks[0].id, "u50:0");
    assert!(earlier.has_earlier);
    let first = fx.page("u50:0", 50).unwrap();
    assert_eq!(ids(&first.blocks)[..2], ["u0:0", "u1:0"]);
    assert_eq!(first.blocks.len(), 50);
    assert!(!first.has_earlier);
    assert_eq!(fx.page("u0:0", 5).unwrap().blocks, []);
    assert_eq!(fx.page("not here", 5), None);
}

/// The result of the call `of`: `path` changed, by `added` lines.
fn edit(uuid: &str, of: &str, path: &str, added: usize) -> String {
    let lines = vec!["+line"; added];
    let row = json!({
        "type": "user", "uuid": uuid, "timestamp": "2026-10-09T08:53:20.000Z",
        "message": { "content": [{ "type": "tool_result", "tool_use_id": of, "content": "ok" }] },
        "toolUseResult": { "filePath": path, "structuredPatch": [
            { "oldStart": 1, "oldLines": 0, "newStart": 1, "newLines": added, "lines": lines },
        ]},
    });
    format!("{row}\n")
}

fn prompts(name: &str, count: usize) -> String {
    (0..count).map(|n| prompt(&format!("{name}{n}"))).collect()
}

/// Each file `tail` says was changed before its latest blocks, with how many
/// lines were added.
fn changed_before(tail: &Tail) -> Vec<(String, u32)> {
    let edits = tail.before().unwrap().edits;
    assert!(edits.iter().all(|edit| edit.hunks.is_empty()));
    edits
        .into_iter()
        .map(|edit| (edit.path, edit.added))
        .collect()
}

#[test]
fn an_edit_is_counted_once_as_its_block_leaves_the_latest_or_its_result_comes_after() {
    let fx = Fixture::new();
    let mut tail = fx.tail();
    fx.write(
        &(call("a1")
            + &edit("r1", "a1", "one.rs", 2)
            + &call("a2")
            + &edit("r2", "a2", "one.rs", 3)),
    );
    tail.read().unwrap();
    assert_eq!(tail.before(), None, "all of it is here");

    // Followed live: the first leaves, then the second, each counted then.
    fx.write(&(call("a3") + &prompts("p", CONVERSATION_BLOCKS - 2)));
    tail.read().unwrap();
    assert_eq!(changed_before(&tail), [("one.rs".to_owned(), 2)]);
    fx.write(&prompts("q", 2));
    tail.read().unwrap();
    let one = ("one.rs".to_owned(), 5);
    assert_eq!(
        changed_before(&tail),
        std::slice::from_ref(&one),
        "the third has no result"
    );
    fx.write(&edit("r3", "a3", "two.rs", 7));
    tail.read().unwrap();
    let both = [one, ("two.rs".to_owned(), 7)];
    assert_eq!(changed_before(&tail), both);
    fx.write(&prompts("r", 5));
    tail.read().unwrap();
    assert_eq!(changed_before(&tail), both);

    // Read from the start, it comes to the same.
    let mut again = fx.tail();
    again.read().unwrap();
    assert_eq!(changed_before(&again), both);
}

#[test]
fn what_was_let_go_leaves_out_failed_calls_and_keeps_the_last_list_and_each_change_apart() {
    let done = |id: &str| tool_result(tool_call(id.into(), 0, "Edit", ""), false, "");
    let of = |change| {
        let mut edit = edits::of_content("a.rs", EditChange::Changed, "one\n");
        edit.change = change;
        vec![edit]
    };
    let mut window = Window::new(1);
    let list = |text| vec![todo(text, TodoState::Now)];
    window.push(with_todos(done("1"), list("first")));
    window.push(with_todos(done("2"), list("second")));
    window.push(tool_failed(with_edits(done("3"), of(EditChange::Changed))));
    for (id, change) in [
        ("4", EditChange::Added),
        ("5", EditChange::Changed),
        ("6", EditChange::Deleted),
        ("7", EditChange::Changed),
    ] {
        window.push(with_edits(done(id), of(change)));
    }
    window.push(done("8"));
    let changes: Vec<EditChange> = window.before.edits.iter().map(|edit| edit.change).collect();
    assert_eq!(
        changes,
        [EditChange::Added, EditChange::Deleted, EditChange::Changed]
    );
    assert_eq!(window.before.todos, list("second"));
}

#[test]
fn a_pages_calls_carry_results_recorded_after_the_block_it_ends_at() {
    let fx = Fixture::new();
    fx.write(&(call("a1") + &prompt("u1") + &result("r1", "a1", "late")));
    let page = fx.page("u1:0", 5).unwrap();
    assert_eq!(ids(&page.blocks), ["a1:0"]);
    assert_eq!(state(&page.blocks[0]), ToolState::Done);
}

#[test]
fn blocks_that_would_not_fit_a_message_are_fewer_or_split() {
    let big = |n: usize| ConversationBlock {
        id: n.to_string(),
        at: 0,
        body: BlockBody::User {
            text: "x".repeat(MESSAGE_BYTES / 4),
        },
        pictures: Vec::new(),
    };
    let mut window = Window::new(CONVERSATION_BLOCKS);
    (0..5).for_each(|n| window.push(big(n)));
    let kept: Vec<&str> = window
        .blocks
        .iter()
        .map(|block| block.id.as_str())
        .collect();
    assert_eq!(kept, ["2", "3", "4"]);
    assert!(window.has_earlier);

    let runs = in_messages((0..5).map(big).collect());
    let runs: Vec<Vec<&str>> = runs.iter().map(|run| ids(run)).collect();
    assert_eq!(runs, [vec!["0", "1", "2"], vec!["3", "4"]]);
    let snapshot = floti_protocol::Message::Event(floti_protocol::message::Event {
        subscription: 1,
        seq: 1,
        payload: floti_protocol::channel::to_payload(&window.blocks).unwrap(),
    });
    assert!(floti_protocol::encode_frame(&snapshot).is_ok());
}

#[test]
fn blocks_with_edits_to_dos_and_pictures_are_split_so_each_message_is_under_its_limit() {
    // As many lines as a block carries, which is where their encoding
    // weighs the most against their text, and as many files and to-dos.
    let lines = vec![edits::of_content(
        "a.rs",
        EditChange::Added,
        &"\n".repeat(64 * 1024),
    )];
    let files = vec![edits::of_content("b.rs", EditChange::Added, "x"); 400];
    let list = vec![todo("t", TodoState::Now); 400];
    let picture = BlockPicture {
        media_type: "image/jpeg".to_owned(),
        bytes: Some(u64::from(u32::MAX)),
        width: Some(u32::MAX),
        height: Some(u32::MAX),
    };
    let blocks: Vec<ConversationBlock> = (0..600)
        .map(|n| {
            let call = tool_call(n.to_string(), 1, "Edit", "a.rs");
            match n % 3 {
                0 => with_edits(call, lines.clone()),
                1 => with_edits(call, files.clone()),
                _ if n % 2 == 0 => with_todos(call, list.clone()),
                _ => ConversationBlock {
                    pictures: vec![picture.clone(); 400],
                    ..call
                },
            }
        })
        .collect();
    let runs = in_messages(blocks.clone());
    assert!(runs.len() > 1);
    for run in &runs {
        let mut encoded = Vec::new();
        ciborium::into_writer(run, &mut encoded).unwrap();
        assert!(encoded.len() <= MESSAGE_BYTES, "{} bytes", encoded.len());
    }
    assert_eq!(runs.concat(), blocks);
}

/// Run only on request, through `pnpm test:speed` (docs/TESTING.md).
mod speed {
    use super::*;

    /// What a picture costs a tail is the look at its first bytes. The same
    /// record with parts no reader takes for pictures is the measure, so the
    /// budget holds on any machine.
    #[test]
    #[ignore = "a speed budget: runs only on request, through `pnpm test:speed`"]
    fn a_record_full_of_pictures_is_read_as_fast_as_one_without() {
        let mut whole = pictures::jpeg(1600, 900, 2_000);
        whole.resize(300 * 1024, 0x5a);
        let best = |bytes: &[u8]| {
            let fx = Fixture::new();
            for n in 0..200 {
                let of = format!("a{n}");
                fx.write(&(call(&of) + &seen(&format!("r{n}"), &of, "image", bytes)));
            }
            let read = || {
                let mut tail = fx.tail();
                let from = Instant::now();
                tail.read().unwrap();
                let took = from.elapsed();
                (took, tail.latest().0[0].pictures.len())
            };
            (0..8).map(|_| read()).min().unwrap()
        };
        let (with, found) = best(&whole);
        assert_eq!(found, 1);
        // The first byte is what makes it a picture.
        whole[0] = 0;
        let (without, found) = best(&whole);
        assert_eq!(found, 0);
        println!("200 pictures of 300 KB: {with:?}, and {without:?} as anything else");
        assert!(with < without.mul_f64(1.25), "{with:?} against {without:?}");
    }
}

#[test]
fn the_whole_conversation_is_read_with_each_call_as_its_result_left_it() {
    let fx = Fixture::new();
    let keep = |block: &ConversationBlock| match &block.body {
        BlockBody::Tool { state, .. } => format!("{state:?}"),
        BlockBody::User { text } => text.clone(),
        other => panic!("{other:?}"),
    };
    assert!(whole(&fx.backend, ID, &keep).unwrap().is_none());
    // More blocks than a client's window holds.
    let many: String = (0..CONVERSATION_BLOCKS + 5)
        .map(|n| prompt(&format!("u{n}")))
        .collect();
    fx.write(&(call("a1") + &many + &result("r1", "a1", "one")));
    let read = whole(&fx.backend, ID, &keep).unwrap().unwrap();
    assert_eq!(read.file, fx.file);
    assert_eq!(read.blocks.len(), CONVERSATION_BLOCKS + 6);
    assert_eq!(read.blocks[0], ("a1:0".to_owned(), "Done".to_owned()));
    assert_eq!(read.blocks[1], ("u0:0".to_owned(), "say u0".to_owned()));
}
