use serde_json::json;

use super::*;
use crate::testkit::TestDirs;

const ID: &str = "0b1d2e3f-0000-4000-8000-000000000001";
const OTHER: &str = "0b1d2e3f-0000-4000-8000-000000000002";

/// One step as agy 1.6.0 writes it in `transcript_full.jsonl`.
fn step(index: u64, kind: &str, status: &str, at: &str, content: &str) -> Value {
    let source = match kind {
        "USER_INPUT" => "USER_EXPLICIT",
        "PLANNER_RESPONSE" => "MODEL",
        _ => "SYSTEM",
    };
    json!({ "step_index": index, "source": source, "type": kind, "status": status,
            "created_at": at, "content": content })
}

fn answer(index: u64, at: &str, content: &str, calls: Value) -> Value {
    let mut step = step(index, "PLANNER_RESPONSE", "DONE", at, content);
    step["model"] = json!("gemini-fake-low");
    step["input_tokens"] = json!(10);
    step["cache_read_tokens"] = json!(0);
    step["output_tokens"] = json!(4);
    step["tool_calls"] = calls;
    step
}

fn lines(steps: &[Value]) -> String {
    steps.iter().map(|step| format!("{step}\n")).collect()
}

/// A conversation's transcript under a state root, written whole.
fn write(state: &Path, id: &str, text: &str) -> PathBuf {
    let file = transcript_file(state, id);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    file
}

fn texts(messages: &[ArchiveMessage]) -> Vec<(&str, ArchiveRole)> {
    messages.iter().map(|m| (m.text.as_str(), m.role)).collect()
}

#[test]
fn a_prompt_an_answer_and_each_tool_call_are_read_and_a_tools_output_is_not() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    write(
        &state,
        ID,
        &lines(&[
            step(
                0,
                "USER_INPUT",
                "DONE",
                "2026-12-17T10:00:00.000Z",
                "fix the build",
            ),
            answer(
                1,
                "2026-12-17T10:00:02.500Z",
                "Running it.",
                json!([
                    { "name": "run_command",
                      "args": { "CommandLine": "cargo build", "WaitMsBeforeAsync": 5000 } },
                    { "name": "call_mcp_tool",
                      "args": { "ServerName": "floti-agents", "ToolName": "agents_list",
                                "Arguments": {} } }
                ]),
            ),
            step(
                2,
                "GENERIC",
                "DONE",
                "2026-12-17T10:00:03.000Z",
                "Finished `cargo build`",
            ),
            step(
                3,
                "SYSTEM_MESSAGE",
                "DONE",
                "2026-12-17T10:00:03.100Z",
                "context note",
            ),
            answer(4, "2026-12-17T10:00:04.000Z", "Fixed.", json!([])),
        ]),
    );

    let found = transcript(&state, ID).unwrap().expect("its transcript");
    assert_eq!(
        texts(&found.messages),
        [
            ("fix the build", ArchiveRole::User),
            ("Running it.", ArchiveRole::Assistant),
            ("[tool: run_command]", ArchiveRole::Assistant),
            ("[tool: floti-agents/agents_list]", ArchiveRole::Assistant),
            ("Fixed.", ArchiveRole::Assistant),
        ]
    );
    let names: Vec<&str> = found.messages.iter().map(|m| m.uuid.as_str()).collect();
    let mut unique = names.clone();
    unique.dedup();
    assert_eq!(names, unique, "every message has a name of its own");
    assert_eq!(found.conversation.title, "fix the build");
    assert_eq!(found.conversation.folder, None, "agy records no folder");
    assert_eq!(found.conversation.first_at_ms, Some(1_797_501_600_000));
    assert_eq!(found.conversation.last_at_ms, Some(1_797_501_604_000));
}

#[test]
fn an_interrupted_turn_keeps_what_was_said_before_it_stopped() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    write(
        &state,
        ID,
        &lines(&[
            step(
                0,
                "USER_INPUT",
                "DONE",
                "2026-12-17T10:00:00Z",
                "write a poem",
            ),
            step(
                1,
                "PLANNER_RESPONSE",
                "CANCELED",
                "2026-12-17T10:00:01Z",
                "Roses are",
            ),
        ]),
    );
    let found = transcript(&state, ID).unwrap().unwrap();
    assert_eq!(
        texts(&found.messages),
        [
            ("write a poem", ArchiveRole::User),
            ("Roses are", ArchiveRole::Assistant)
        ]
    );
}

#[test]
fn a_tail_still_being_written_is_read_once_it_ends_and_a_resume_grows_the_same_conversation() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    let first = lines(&[step(
        0,
        "USER_INPUT",
        "DONE",
        "2026-12-17T10:00:00Z",
        "fix it",
    )]);
    let whole = format!(
        "{}\n",
        answer(
            1,
            "2026-12-17T10:00:01Z",
            "Fixed \u{2026} mostly.",
            json!([])
        )
    );
    // Cut inside the ellipsis's three bytes, as a write caught partway.
    let cut = whole.find('\u{2026}').unwrap() + 2;
    let mut written = first.into_bytes();
    written.extend_from_slice(&whole.as_bytes()[..cut]);
    let file = transcript_file(&state, ID);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, &written).unwrap();

    let listed = conversations(&state).unwrap();
    assert_eq!(listed.len(), 1);
    let found = transcript(&state, ID).unwrap().unwrap();
    assert_eq!(texts(&found.messages), [("fix it", ArchiveRole::User)]);

    written.extend_from_slice(&whole.as_bytes()[cut..]);
    // A resume appends its turns to the same file.
    written.extend_from_slice(
        lines(&[
            step(2, "USER_INPUT", "DONE", "2026-12-18T09:00:00Z", "carry on"),
            answer(3, "2026-12-18T09:00:01Z", "Done.", json!([])),
        ])
        .as_bytes(),
    );
    std::fs::write(&file, &written).unwrap();
    let listed = conversations(&state).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, ID);
    assert_eq!(listed[0].title, "fix it");
    assert_eq!(listed[0].last_at_ms, parse_instant("2026-12-18T09:00:01Z"));
    let found = transcript(&state, ID).unwrap().unwrap();
    assert_eq!(found.messages.len(), 4);
    assert_eq!(found.messages[1].text, "Fixed \u{2026} mostly.");
}

#[test]
fn a_corrupt_record_is_skipped_and_the_rest_of_the_conversation_and_the_others_are_read() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    let mut text = lines(&[step(
        0,
        "USER_INPUT",
        "DONE",
        "2026-12-17T10:00:00Z",
        "first",
    )]);
    text.push_str("{\"step_index\": 1, \"type\": \"PLANNER_RE\n");
    text.push_str("[1, 2]\n");
    text.push_str("\u{0}\u{0}\u{0}\n");
    text.push_str(&lines(&[
        // No time: nobody's turn to place.
        json!({ "type": "USER_INPUT", "content": "untimed" }),
        answer(
            2,
            "2026-12-17T10:00:05Z",
            "Still here.",
            json!("not a list"),
        ),
    ]));
    write(&state, ID, &text);
    write(
        &state,
        OTHER,
        &lines(&[step(
            0,
            "USER_INPUT",
            "DONE",
            "2026-12-17T11:00:00Z",
            "second",
        )]),
    );

    let listed = conversations(&state).unwrap();
    let ids: Vec<&str> = listed.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, [OTHER, ID], "most recent first");
    let found = transcript(&state, ID).unwrap().unwrap();
    assert_eq!(
        texts(&found.messages),
        [
            ("first", ArchiveRole::User),
            ("Still here.", ArchiveRole::Assistant)
        ]
    );
}

#[test]
fn what_the_log_is_told_of_an_unreadable_record_names_no_conversation() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    let file = write(&state, ID, "[1, 2]\n");
    let mut told = Vec::new();
    assert!(read_telling(ID, &file, &mut |line| told.push(line)).is_some());
    std::fs::remove_file(&file).unwrap();
    assert_eq!(read_telling(ID, &file, &mut |line| told.push(line)), None);
    let [partly, unread] = &told[..] else {
        panic!("a line for each: {told:?}");
    };
    assert_eq!(
        partly,
        "floti host: 1 line(s) of an Antigravity conversation were skipped: not a step agy writes"
    );
    assert!(
        unread.starts_with(
            "floti host: an Antigravity conversation was skipped: could not read the agent's records: "
        ),
        "{unread}"
    );
    assert!(
        !unread.contains(ID) && !unread.contains("brain"),
        "{unread}"
    );
}

#[test]
fn only_conversations_with_a_transcript_under_an_id_named_folder_are_listed() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    assert_eq!(
        conversations(&state).unwrap(),
        [],
        "no brain folder is nothing there"
    );
    write(
        &state,
        ID,
        &lines(&[step(
            0,
            "USER_INPUT",
            "DONE",
            "2026-12-17T10:00:00Z",
            "kept",
        )]),
    );
    // A folder agy made with no transcript yet, and one that is no id.
    std::fs::create_dir_all(state.join("brain").join(OTHER)).unwrap();
    let stray = state
        .join("brain")
        .join("tempmediaStorage")
        .join(".system_generated")
        .join("logs");
    std::fs::create_dir_all(&stray).unwrap();
    std::fs::write(stray.join("transcript_full.jsonl"), "").unwrap();

    let ids: Vec<String> = conversations(&state)
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, [ID]);
    assert_eq!(transcript(&state, OTHER).unwrap(), None);
    assert_eq!(transcript(&state, "../../elsewhere").unwrap(), None);
}

#[test]
fn agy_holds_a_conversation_by_its_transcript_or_its_own_store_whatever_the_case_of_its_id() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    assert!(!holds(&state, ID).unwrap());
    write(&state, ID, "");
    assert!(holds(&state, &ID.to_uppercase()).unwrap());
    let store = conversation_store(&state, OTHER);
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, b"SQLite format 3\0").unwrap();
    assert!(holds(&state, OTHER).unwrap());
    assert!(!holds(&state, "not-an-id").unwrap());
}

/// Every file under `root` with its size and modification time.
fn tree(root: &Path) -> BTreeMap<PathBuf, (u64, Option<SystemTime>)> {
    let mut found = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let meta = entry.metadata().unwrap();
            if meta.is_dir() {
                folders.push(entry.path());
            } else {
                found.insert(entry.path(), (meta.len(), meta.modified().ok()));
            }
        }
    }
    found
}

#[test]
fn reading_leaves_the_state_root_as_it_was_and_creates_no_sqlite_journal() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    write(
        &state,
        ID,
        &lines(&[step(
            0,
            "USER_INPUT",
            "DONE",
            "2026-12-17T10:00:00Z",
            "kept",
        )]),
    );
    let store = conversation_store(&state, ID);
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, b"SQLite format 3\0").unwrap();
    let before = tree(&state);

    conversations(&state).unwrap();
    transcript(&state, ID).unwrap().unwrap();
    assert!(holds(&state, ID).unwrap());

    assert_eq!(tree(&state), before);
}

#[test]
fn an_id_is_a_uuid() {
    assert!(is_conversation_id(ID));
    assert!(is_conversation_id(&ID.to_uppercase()));
    for not in [
        "",
        "x",
        "0b1d2e3f-0000-4000-8000",
        "0b1d2e3f00004000800000000000000001",
    ] {
        assert!(!is_conversation_id(not), "{not}");
    }
}

/// A folder as agy names it in its metadata: a `file:` URI.
fn uri(folder: &Path) -> String {
    url::Url::from_file_path(folder).unwrap().to_string()
}

/// agy's metadata naming each conversation with the folders it was given,
/// the one it started in first.
fn write_metadata(state: &Path, conversations: &[(&str, &[&Path])]) {
    let all: serde_json::Map<String, Value> = conversations
        .iter()
        .map(|(id, folders)| {
            let uris: Vec<String> = folders.iter().map(|folder| uri(folder)).collect();
            (
                (*id).to_owned(),
                json!({ "summary": { "ID": id, "WorkspaceURIs": uris,
                                     "UpdatedAt": "2026-12-17T10:00:00Z", "NumSteps": 2 },
                        "is_internal": false, "last_modified_time": "2026-12-17T10:00:00Z" }),
            )
        })
        .collect();
    let file = metadata_file(state);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, json!({ "conversations": all }).to_string()).unwrap();
}

fn prompt_only(state: &Path, id: &str) {
    write(
        state,
        id,
        &lines(&[step(
            0,
            "USER_INPUT",
            "DONE",
            "2026-12-17T10:00:00Z",
            "fix it",
        )]),
    );
}

#[test]
fn the_folder_is_the_first_workspace_agy_names_and_never_an_add_dir_folder() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    let started_in = dirs.folder("my project");
    // Floti's launch folder sorts first, and still is not where it ran.
    let launch = dirs.folder("a launch");
    prompt_only(&state, ID);
    prompt_only(&state, OTHER);
    write_metadata(
        &state,
        &[(&ID.to_uppercase(), &[&started_in, &launch]), (OTHER, &[])],
    );

    let listed = conversations(&state).unwrap();
    let folder_of = |id: &str| {
        listed
            .iter()
            .find(|conversation| conversation.id == id)
            .unwrap()
            .folder
            .clone()
    };
    assert_eq!(folder_of(ID), Some(started_in.display().to_string()));
    assert_eq!(folder_of(OTHER), None, "no workspace named");
    assert_eq!(
        transcript(&state, ID).unwrap().unwrap().conversation.folder,
        Some(started_in.display().to_string())
    );
}

#[test]
fn metadata_caught_mid_rewrite_keeps_the_last_good_read_and_is_read_again_once_whole() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    let alpha = dirs.folder("alpha");
    let beta = dirs.folder("beta");
    prompt_only(&state, ID);
    prompt_only(&state, OTHER);
    let folder_of = |id: &str| transcript(&state, id).unwrap().unwrap().conversation.folder;

    // None yet: no folder, and the pass goes on.
    assert_eq!(folder_of(ID), None);
    write_metadata(&state, &[(ID, &[&alpha])]);
    assert_eq!(folder_of(ID), Some(alpha.display().to_string()));

    // agy is rewriting it: half a document.
    let whole = std::fs::read(metadata_file(&state)).unwrap();
    std::fs::write(metadata_file(&state), &whole[..whole.len() / 2]).unwrap();
    assert_eq!(conversations(&state).unwrap().len(), 2, "the pass goes on");
    assert_eq!(folder_of(ID), Some(alpha.display().to_string()));
    assert_eq!(folder_of(OTHER), None);

    // Whole again, with the other conversation in it.
    write_metadata(&state, &[(ID, &[&alpha]), (OTHER, &[&beta])]);
    assert_eq!(folder_of(OTHER), Some(beta.display().to_string()));
}

#[test]
fn metadata_past_its_cap_or_naming_no_local_folder_gives_no_folder() {
    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    write_metadata(&state, &[(ID, &[&dirs.folder("alpha")])]);
    let file = metadata_file(&state);
    assert!(read_folders(&file, MAX_METADATA + 1).is_err());
    assert_eq!(read_folders(&file, 10).unwrap().len(), 1);
    assert_eq!(native_folder("https://example.com/repo"), None);
    assert_eq!(native_folder("not a uri"), None);
    let spaced = dirs.folder("with spaces in it");
    assert_eq!(
        native_folder(&uri(&spaced)),
        Some(spaced.display().to_string())
    );
}

#[test]
fn a_prompts_pictures_are_told_from_its_words_and_tagged_in_history() {
    let dirs = TestDirs::new();
    let path = |name: &str| dirs.root().join(name).to_string_lossy().into_owned();
    let (one, two) = (path("one.png"), path("some two.jpg"));
    let listed = format!("\nThe user has uploaded 1 image(s):\n- {two}\nYou can embed it.");
    let among = format!("@{one} and @{two}");
    let after = format!("look at\n@{one}");
    let joined = format!("{one}look");
    let cases = [
        (format!("@{one}\n@{two}\nlook\nhere"), "", "look\nhere", 2),
        (format!("@{one}\n"), "", "", 1),
        (format!("@{one}\nlook"), &listed, "look", 2),
        // Mentions among the person's own words, and what is no picture.
        (among.clone(), "", &among, 0),
        (after.clone(), "", &after, 0),
        (joined.clone(), "", &joined, 0),
        ("@notes/a.png\nlook".to_owned(), "", "@notes/a.png\nlook", 0),
        ("@/notes.md\nlook".to_owned(), "", "@/notes.md\nlook", 0),
    ];
    let state = dirs.folder("state");
    let mut steps = Vec::new();
    let mut archived = Vec::new();
    for (request, more, words, pictures) in &cases {
        let content = format!(
            "<USER_REQUEST>\n{request}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nIt is noon.\n\
             {more}\n</ADDITIONAL_METADATA>"
        );
        let read = prompt(&content);
        assert_eq!((read.words, read.pictures.len()), (*words, *pictures));
        archived.push(match pictures {
            0 => (*words).to_owned(),
            1 => "[Image #1]".to_owned(),
            _ => format!("[Image #1] [Image #2] {words}"),
        });
        let at = "2026-12-17T10:00:00Z";
        steps.push(step(0, "USER_INPUT", "DONE", at, &content));
    }
    write(&state, ID, &lines(&steps));
    let found = transcript(&state, ID).unwrap().unwrap();
    let texts: Vec<&str> = found.messages.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, archived);
}

#[test]
fn a_prompt_is_what_the_person_wrote_inside_agys_wrapper() {
    let metadata = "<ADDITIONAL_METADATA>\nIt is noon.\n</ADDITIONAL_METADATA>";
    let settings = "<USER_SETTINGS_CHANGE>\nModel changed.\n</USER_SETTINGS_CHANGE>";
    let wrapped = |text: &str| format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>");
    let theirs = "Why does </USER_REQUEST> end it?\n<b>Say</b> so.";
    let quoted = format!("Read this:\n{}\n{metadata}\nand answer.", wrapped("hi"));
    for (content, said) in [
        (format!("{}\n{metadata}", wrapped("fix it")), "fix it"),
        (
            format!("{}\n{metadata}\n{settings}", wrapped("fix\nit")),
            "fix\nit",
        ),
        (format!("{}\n{settings}", wrapped(theirs)), theirs),
        (format!("{}\n{metadata}", wrapped(&quoted)), &quoted),
        (wrapped("fix it"), "fix it"),
        ("<USER_REQUEST>\nfix it".to_owned(), "fix it"),
        ("fix it".to_owned(), "fix it"),
        (
            format!("Read {}", wrapped("this")),
            &format!("Read {}", wrapped("this")),
        ),
        (format!("{}\n{metadata}", wrapped("")), ""),
    ] {
        assert_eq!(prompt(&content).words, said, "{content}");
    }

    let dirs = TestDirs::new();
    let state = dirs.folder("state");
    let content = format!("{}\n{metadata}\n{settings}", wrapped("plan the release"));
    write(
        &state,
        ID,
        &lines(&[step(
            0,
            "USER_INPUT",
            "DONE",
            "2026-12-17T10:00:00Z",
            &content,
        )]),
    );
    let found = transcript(&state, ID).unwrap().unwrap();
    assert_eq!(
        texts(&found.messages),
        [("plan the release", ArchiveRole::User)]
    );
    assert_eq!(found.conversation.title, "plan the release");
}
