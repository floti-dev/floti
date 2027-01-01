//! Passes over records that grow: they end with what one read from the start
//! gives.

use std::io::Write as _;

use serde_json::{Value, json};

use super::*;
use crate::testkit::{FakeAntigravity, FakePi};

/// The bytes a record gains between two passes: less than a line, so a pass
/// meets lines half written and every pair of lines apart.
const STEP: usize = 61;

fn pass_keeping(
    store: &Mutex<Store>,
    readings: &Readings,
    source: &dyn HistorySource,
    backend: &BackendId,
) {
    index_history(|| store.lock().unwrap(), readings, source, backend, &|| {
        true
    })
    .expect("a pass");
}

fn rows(store: &Store, query: &str) -> Vec<String> {
    let conn = store.connection();
    let mut statement = conn.prepare(query).unwrap();
    let columns = statement.column_count();
    statement
        .query_map([], |row| {
            let values: Vec<String> = (0..columns)
                .map(|column| Ok(format!("{:?}", row.get_ref(column)?)))
                .collect::<rusqlite::Result<_>>()?;
            Ok(values.join(" | "))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// Everything a pass writes about the conversations, and what a search finds.
fn held(store: &Mutex<Store>) -> Vec<Vec<String>> {
    let store = store.lock().unwrap();
    let mut held: Vec<Vec<String>> = [
        "SELECT session_id, backend, project, prompt_count, first_at, last_at, first_prompt,
                title_prompt, transcript_file, transcript_bytes
         FROM history_sessions ORDER BY session_id",
        "SELECT session_id, project, at, text FROM history_prompts ORDER BY session_id, seq",
        // The order a conversation is shown in.
        "SELECT uuid, session_id, role, at, body, compressed, raw_bytes, stored_bytes
         FROM transcript_messages ORDER BY session_id, at, id",
        "SELECT session_id, source_file, state, first_at, last_at, message_count, raw_bytes,
                stored_bytes
         FROM transcript_sessions ORDER BY session_id",
    ]
    .iter()
    .map(|query| rows(&store, query))
    .collect();
    let found = archive::search_archive(store.connection(), "needle", 10).unwrap();
    held.push(found.into_iter().map(|hit| format!("{hit:?}")).collect());
    let sessions: Vec<String> = store
        .connection()
        .prepare("SELECT session_id FROM transcript_sessions ORDER BY session_id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let replies = sessions
        .iter()
        .map(|id| format!("{:?}", archive::last_reply(store.connection(), id).unwrap()));
    held.push(replies.collect());
    held
}

/// Writes `text` to `file` a step at a time with a pass after each, and holds
/// that against one pass over the whole file.
fn grows_as_it_reads(source: &dyn HistorySource, backend: &str, file: &Path, text: &str) {
    let world = Claude::new();
    let backend = BackendId::new(backend);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "").unwrap();
    let grown = Mutex::new(world.open_store());
    let readings = Readings::default();
    let mut out = std::fs::OpenOptions::new().append(true).open(file).unwrap();
    for piece in text.as_bytes().chunks(STEP) {
        out.write_all(piece).unwrap();
        pass_keeping(&grown, &readings, source, &backend);
    }
    let grown = held(&grown);

    let other = Claude::new();
    let whole = Mutex::new(other.open_store());
    pass_keeping(&whole, &Readings::default(), source, &backend);
    let whole = held(&whole);
    assert!(!whole[2].is_empty(), "messages were archived");
    assert!(!whole[4].is_empty(), "and one is found");
    for (grown, whole) in grown.iter().zip(&whole) {
        assert_eq!(grown, whole);
    }
}

fn lines(values: &[Value]) -> String {
    values.iter().map(|value| format!("{value}\n")).collect()
}

/// Claude Code's rows, one of them twice as a fork's copy is.
fn claude_text(cwd: &Path) -> String {
    let row = |n: u64, kind: &str, text: &str| transcript_row(kind, &uuid(n), cwd, T0 + n, text);
    [
        row(1, "user", "find the needle in the haystack"),
        row(2, "thinking", "Where would a needle be?"),
        row(3, "assistant", "Found it."),
        row(1, "user", "find the needle in the haystack"),
        "{ torn\n".to_owned(),
        row(4, "user", "/usage"),
        row(5, "assistant", "Nothing \u{2026} else."),
    ]
    .concat()
}

fn codex_text(cwd: &Path) -> String {
    let line = |n: u64, kind: &str, payload: Value| json!({ "timestamp": iso(T0 + n * 1000), "type": kind, "payload": payload });
    let given = |n: u64, text: &str| {
        line(
            n,
            "response_item",
            json!({ "type": "message", "role": "user",
                    "content": [{ "type": "input_text", "text": text }] }),
        )
    };
    let shown = |n: u64, text: &str| {
        line(
            n,
            "event_msg",
            json!({ "type": "user_message", "message": text }),
        )
    };
    let answer = |n: u64, text: &str| {
        line(
            n,
            "response_item",
            json!({ "type": "message", "role": "assistant",
                    "content": [{ "type": "output_text", "text": text }] }),
        )
    };
    lines(&[
        line(0, "session_meta", json!({ "id": CODEX_ONE, "cwd": cwd })),
        given(1, "find the needle"),
        shown(1, "find the needle"),
        answer(2, "Found it."),
        given(3, "and the thread"),
        shown(3, "and the thread"),
        answer(4, "Both."),
    ])
}

const PI_ONE: &str = "44444444-4444-4444-8444-444444444444";

/// A Pi session that goes back to its first answer and on another way.
fn pi_text(cwd: &Path) -> String {
    let entry = |n: u64, id: &str, parent: Option<&str>, role: &str, text: &str| {
        json!({ "type": "message", "id": id, "parentId": parent, "timestamp": iso(T0 + n * 1000),
                "message": { "role": role, "content": [{ "type": "text", "text": text }] } })
    };
    lines(&[
        json!({ "type": "session", "version": 3, "id": PI_ONE, "timestamp": iso(T0), "cwd": cwd }),
        entry(1, "u1", None, "user", "find the needle"),
        entry(2, "a1", Some("u1"), "assistant", "Found a needle."),
        entry(3, "u2", Some("a1"), "user", "the wrong way"),
        entry(4, "a2", Some("u2"), "assistant", "Wrong indeed."),
        entry(5, "u3", Some("a1"), "user", "the right way"),
        entry(6, "a3", Some("u3"), "assistant", "Right."),
    ])
}

fn agy_text() -> String {
    let step = |n: u64, kind: &str, content: &str| {
        json!({ "step_index": n, "type": kind, "status": "DONE",
                "created_at": iso(T0 + n * 1000), "content": content,
                "tool_calls": [{ "name": "view_file", "args": {} }] })
    };
    lines(&[
        step(0, "USER_INPUT", "find the needle"),
        step(1, "PLANNER_RESPONSE", "Looking."),
        step(2, "GENERIC", "a tool's output"),
        step(3, "USER_INPUT", "is it there"),
        step(4, "PLANNER_RESPONSE", "It is."),
    ])
}

fn claude_file(world: &Claude) -> PathBuf {
    world
        .config
        .join("projects")
        .join("-repos-alpha")
        .join(format!("{ONE}.jsonl"))
}

fn codex_file(world: &Claude) -> PathBuf {
    codex_day(world, "07").join(format!("rollout-2026-12-07T16-11-59-{CODEX_ONE}.jsonl"))
}

fn pi_file(pi: &FakePi) -> PathBuf {
    pi.agent_dir()
        .join("sessions/--alpha--")
        .join(format!("2026-01-02T03-04-05-678Z_{PI_ONE}.jsonl"))
}

#[test]
fn claude_code_grown_a_little_at_a_time_holds_what_one_read_holds() {
    let world = Claude::new();
    let cwd = world.project("alpha");
    let backend = world.backend();
    // For the archive, with the prompt record the list is built from.
    world.prompt(ONE, &cwd, T0, "find the needle in the haystack");
    let file = claude_file(&world);
    grows_as_it_reads(
        backend.history().unwrap(),
        "claude-code",
        &file,
        &claude_text(&cwd),
    );
    // And with its prompts taken from the transcript.
    grows_as_it_reads(
        &Unrecorded(&backend),
        "claude-code",
        &file,
        &claude_text(&cwd),
    );
}

#[test]
fn codex_grown_a_little_at_a_time_holds_what_one_read_holds() {
    let world = Claude::new();
    let cwd = world.project("alpha");
    let backend = codex(&world);
    grows_as_it_reads(
        backend.history().unwrap(),
        "codex",
        &codex_file(&world),
        &codex_text(&cwd),
    );
}

#[test]
fn pi_grown_a_little_at_a_time_through_another_way_holds_what_one_read_holds() {
    let world = Claude::new();
    let cwd = world.project("alpha");
    let pi = FakePi::install(&world.dirs);
    let backend = pi.backend();
    grows_as_it_reads(
        backend.history().unwrap(),
        "pi",
        &pi_file(&pi),
        &pi_text(&cwd),
    );
}

#[test]
fn antigravity_grown_a_little_at_a_time_holds_what_one_read_holds() {
    let world = Claude::new();
    let agy = FakeAntigravity::install(&world.dirs);
    let backend = agy.backend();
    let file = crate::agent::antigravity::history::transcript_file(agy.state_dir(), AGY_ONE);
    grows_as_it_reads(
        backend.history().unwrap(),
        "antigravity",
        &file,
        &agy_text(),
    );
}

fn read_on(source: &dyn HistorySource, id: &str, file: &Path, held: Option<Reading>) -> ReadOn {
    let listed = Listed {
        id: id.to_owned(),
        file: file.to_path_buf(),
        folder: None,
    };
    source
        .read_on(&listed, held)
        .unwrap()
        .expect("a record that can be read")
}

/// The bytes a reading goes on by, which each read takes twice: to know the
/// record again, and for the next.
const MARK: u64 = 256;

/// After a first read of `text`, a read takes the marks and what was added,
/// and nothing before them: what is there no longer matters.
fn reads_only_what_was_added(source: &dyn HistorySource, id: &str, file: &Path, text: &str) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let last = text.trim_end().rfind('\n').unwrap() + 1;
    let (before, added) = text.split_at(last);
    assert!(before.len() as u64 > MARK * 2, "something lies before");
    std::fs::write(file, before).unwrap();
    let first = read_on(source, id, file, None);
    assert_eq!(first.read, before.len() as u64 + MARK);

    // The start of the file is spoilt where no mark reaches.
    let mut spoilt = before.as_bytes().to_vec();
    let kept = spoilt.len() - MARK as usize;
    spoilt[..kept].fill(b'x');
    spoilt.extend_from_slice(added.as_bytes());
    std::fs::write(file, spoilt).unwrap();

    let next = read_on(source, id, file, first.reading);
    assert!(next.added);
    assert_eq!(next.read, MARK * 2 + added.len() as u64);
    assert!(!next.messages.is_empty());
}

#[test]
fn a_read_of_a_record_that_grew_takes_only_what_was_added() {
    let world = Claude::new();
    let cwd = world.project("alpha");

    let claude = world.backend();
    reads_only_what_was_added(
        claude.history().unwrap(),
        ONE,
        &claude_file(&world),
        &claude_text(&cwd),
    );
    let codex = codex(&world);
    reads_only_what_was_added(
        codex.history().unwrap(),
        CODEX_ONE,
        &codex_file(&world),
        &codex_text(&cwd),
    );
    let pi = FakePi::install(&world.dirs);
    let backend = pi.backend();
    // Its last entry goes on from the one before it.
    let text = pi_text(&cwd);
    reads_only_what_was_added(backend.history().unwrap(), PI_ONE, &pi_file(&pi), &text);
    let agy = FakeAntigravity::install(&world.dirs);
    let backend = agy.backend();
    let file = crate::agent::antigravity::history::transcript_file(agy.state_dir(), AGY_ONE);
    reads_only_what_was_added(backend.history().unwrap(), AGY_ONE, &file, &agy_text());
}

#[test]
fn a_record_that_is_not_the_one_read_with_more_after_it_is_read_from_its_start() {
    let world = Claude::new();
    let cwd = world.project("alpha");
    let backend = world.backend();
    let source = backend.history().unwrap();
    let file = claude_file(&world);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let row = |n: u64, text: &str| transcript_row("user", &uuid(n), &cwd, T0 + n, text);
    let texts = |read: &ReadOn| -> Vec<String> {
        read.messages
            .iter()
            .map(|message| message.text.clone())
            .collect()
    };
    let read = |held| read_on(source, ONE, &file, held);

    std::fs::write(&file, row(1, "one") + &row(2, "two")).unwrap();
    let first = read(None);

    // Shrunk.
    std::fs::write(&file, row(1, "one")).unwrap();
    let shrunk = read(first.reading);
    assert!(!shrunk.added);
    assert_eq!(texts(&shrunk), ["one"]);

    // Replaced by a longer one.
    let other = row(3, "three") + &row(4, "four");
    std::fs::write(&file, &other).unwrap();
    let replaced = read(shrunk.reading);
    assert!(!replaced.added);
    assert_eq!(texts(&replaced), ["three", "four"]);

    // A line still being written is the next read's, once.
    let fifth = row(5, "five \u{2026}");
    let cut = fifth.find('\u{2026}').unwrap() + 1;
    let mut written = other.into_bytes();
    written.extend_from_slice(&fifth.as_bytes()[..cut]);
    std::fs::write(&file, &written).unwrap();
    let half = read(replaced.reading);
    assert!(half.added);
    assert!(half.messages.is_empty());
    written.extend_from_slice(&fifth.as_bytes()[cut..]);
    std::fs::write(&file, &written).unwrap();
    let ended = read(half.reading);
    assert!(ended.added);
    assert_eq!(texts(&ended), ["five \u{2026}"]);
}

#[test]
fn a_pass_stopped_before_its_messages_are_archived_leaves_the_next_to_read_the_whole() {
    let world = Claude::new();
    let cwd = world.project("alpha");
    let backend = world.backend();
    let source = Unrecorded(&backend);
    let id = BackendId::claude_code();
    let row = |n: u64, text: &str| transcript_row("user", &uuid(n), &cwd, T0 + n, text);
    let file = claude_file(&world);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let store = Mutex::new(world.open_store());
    let readings = Readings::default();
    std::fs::write(&file, row(1, "one")).unwrap();
    pass_keeping(&store, &readings, &source, &id);

    std::fs::write(&file, row(1, "one") + &row(2, "two")).unwrap();
    // Asked once before the transcript is read and once before it is archived.
    let asked = AtomicUsize::new(0);
    let keep_going = || asked.fetch_add(1, Ordering::SeqCst) == 0;
    index_history(
        || store.lock().unwrap(),
        &readings,
        &source,
        &id,
        &keep_going,
    )
    .unwrap();

    pass_keeping(&store, &readings, &source, &id);
    assert_eq!(prompts_of(&store, ONE), ["one", "two"]);
    let session = session_of(&store, ONE).unwrap();
    assert_eq!(session.archived_messages, Some(2));
}

/// The texts the archive holds of conversation `id`, in display order.
fn archived(store: &Mutex<Store>, id: &str) -> Vec<String> {
    let store = store.lock().unwrap();
    archive::read_conversation(store.connection(), id)
        .unwrap()
        .expect("archived")
        .messages
        .into_iter()
        .map(|message| message.text)
        .collect()
}

#[test]
fn a_prompt_codex_takes_back_leaves_what_only_the_archive_holds() {
    let world = Claude::new();
    let backend = codex(&world);
    let source = backend.history().unwrap();
    let id = BackendId::new("codex");
    let file = codex_file(&world);
    let line = |n: u64, kind: &str, payload: Value| json!({ "timestamp": iso(T0 + n * 1000), "type": kind, "payload": payload });
    let meta = line(0, "session_meta", json!({ "id": CODEX_ONE, "cwd": "/w" }));
    let message = |n: u64, role: &str, text: &str| {
        line(
            n,
            "response_item",
            json!({ "type": "message", "role": role,
                    "content": [{ "type": "input_text", "text": text }] }),
        )
    };
    let shown = |n: u64, text: &str| {
        let payload = json!({ "type": "user_message", "message": text });
        line(n, "event_msg", payload)
    };
    let long = "Found it. ".repeat(200);
    let store = Mutex::new(world.open_store());
    let readings = Readings::default();
    let whole = [
        meta.clone(),
        shown(1, "find it"),
        message(2, "assistant", &long),
    ];
    std::fs::write(&file, lines(&whole)).unwrap();
    pass_keeping(&store, &readings, source, &id);

    // A shorter copy, without the reply, and its prompt not yet shown.
    let mut copy = vec![meta];
    copy.extend((0..4).map(|n| line(n, "turn_context", json!({}))));
    copy.push(message(5, "user", "once more"));
    std::fs::write(&file, lines(&copy)).unwrap();
    pass_keeping(&store, &readings, source, &id);
    copy.push(shown(5, "once more"));
    std::fs::write(&file, lines(&copy)).unwrap();
    pass_keeping(&store, &readings, source, &id);

    assert_eq!(
        archived(&store, CODEX_ONE),
        ["find it", long.trim(), "once more"]
    );
    assert_eq!(prompts_of(&store, CODEX_ONE), ["once more"]);
}

#[test]
fn a_pi_conversation_gone_back_to_before_any_message_drops_the_turns_it_left() {
    let world = Claude::new();
    let pi = FakePi::install(&world.dirs);
    let backend = pi.backend();
    let source = backend.history().unwrap();
    let id = BackendId::new("pi");
    let file = pi_file(&pi);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let entry = |n: u64, entry_id: &str, parent: Option<&str>, role: &str, text: &str| {
        json!({ "type": "message", "id": entry_id, "parentId": parent,
                "timestamp": iso(T0 + n * 1000),
                "message": { "role": role, "content": [{ "type": "text", "text": text }] } })
    };
    let other = |entry_id: &str, parent: Option<&str>| {
        json!({ "type": "model_change", "id": entry_id, "parentId": parent,
                "timestamp": iso(T0), "provider": "p", "modelId": "m" })
    };
    let mut entries = vec![
        json!({ "type": "session", "version": 3, "id": PI_ONE, "timestamp": iso(T0), "cwd": "/w" }),
        entry(1, "u1", None, "user", "the old way"),
        entry(2, "a1", Some("u1"), "assistant", "Old."),
    ];
    let store = Mutex::new(world.open_store());
    let readings = Readings::default();
    let grow = |entries: &[Value]| {
        std::fs::write(&file, lines(entries)).unwrap();
        pass_keeping(&store, &readings, source, &id);
    };
    grow(&entries);

    entries.push(other("m1", None));
    grow(&entries);
    entries.push(other("m2", Some("m1")));
    grow(&entries);
    entries.push(entry(3, "u2", Some("m2"), "user", "the new way"));
    grow(&entries);

    assert_eq!(archived(&store, PI_ONE), ["the new way"]);
    assert_eq!(prompts_of(&store, PI_ONE), ["the new way"]);
}
