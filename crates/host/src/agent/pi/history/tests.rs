use std::ffi::OsString;

use serde_json::json;

use super::*;
use crate::testkit::{FakePi, TestDirs, pictures::png};

const ID: &str = "0b1d2e3f-0000-4000-8000-000000000001";
const OTHER: &str = "0b1d2e3f-0000-4000-8000-000000000002";

/// The entries of one conversation, each after the one before it.
struct Entries {
    lines: Vec<String>,
    last: Option<String>,
}

impl Entries {
    fn of(id: &str, folder: &str) -> Self {
        let header = json!({ "type": "session", "version": 3, "id": id,
                             "timestamp": "2026-12-26T10:00:00.000Z", "cwd": folder });
        Self {
            lines: vec![header.to_string()],
            last: None,
        }
    }

    /// Adds an entry named `id`, recorded that many seconds after the start.
    fn add(&mut self, id: &str, mut entry: Value) -> &mut Self {
        entry["id"] = json!(id);
        entry["parentId"] = json!(self.last);
        entry["timestamp"] = json!(format!("2026-12-26T10:00:{:02}.000Z", self.lines.len()));
        self.lines.push(entry.to_string());
        self.last = Some(id.to_owned());
        self
    }

    fn message(&mut self, id: &str, role: &str, content: Value) -> &mut Self {
        self.add(
            id,
            json!({ "type": "message", "message": { "role": role, "content": content } }),
        )
    }

    fn write(&self, file: &Path) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, self.lines.join("\n") + "\n").unwrap();
    }
}

fn named(id: &str) -> String {
    format!("2026-12-26T10-00-00-000Z_{id}.jsonl")
}

fn sessions(fake: &FakePi) -> Sessions {
    Sessions::new(&fake.settings())
}

fn texts(transcript: &Transcript) -> Vec<(&str, ArchiveRole)> {
    let messages = transcript.messages.iter();
    messages.map(|m| (m.text.as_str(), m.role)).collect()
}

#[test]
fn the_last_model_is_the_one_chosen_or_the_one_that_answered_on_the_way_it_took() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let file = fake
        .agent_dir()
        .join("sessions/--C--work--")
        .join(named(ID));
    let answer = |provider: &str, model: &str| {
        json!({ "type": "message", "message": { "role": "assistant", "content": [],
                "provider": provider, "model": model } })
    };
    let last = || sessions(&fake).last_model(ID);
    let is = |provider: &str, model: &str| Some((provider.to_owned(), model.to_owned()));
    assert_eq!(last(), None);
    let mut entries = Entries::of(ID, "/work");
    entries.message("u1", "user", json!("hello")).write(&file);
    assert_eq!(last(), None);
    entries.add("a1", answer("openai", "gpt")).write(&file);
    assert_eq!(last(), is("openai", "gpt"));
    entries
        .add(
            "m1",
            json!({ "type": "model_change", "provider": "local", "modelId": "a/b" }),
        )
        .write(&file);
    assert_eq!(last(), is("local", "a/b"));
    // Back before that, and on another way.
    entries.last = Some("a1".to_owned());
    entries.message("u2", "user", json!("again")).write(&file);
    assert_eq!(last(), is("openai", "gpt"));
}

#[test]
fn what_was_said_is_read_and_what_no_one_said_is_not() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let file = fake
        .agent_dir()
        .join("sessions/--C--work-a b--")
        .join(named(ID));
    let mut entries = Entries::of(ID, "/work/a b");
    entries
        .add("m1", json!({ "type": "model_change", "provider": "p", "modelId": "m" }))
        .message("s1", "system", json!("Be brief."))
        .message(
            "u1",
            "user",
            json!([{ "type": "text", "text": "fix the build" },
                   { "type": "image", "mimeType": "image/png",
                     "data": base64::Engine::encode(&base64::prelude::BASE64_STANDARD, png(2, 2)) }]),
        )
        .message(
            "a1",
            "assistant",
            json!([{ "type": "thinking", "thinking": "Hm." },
                   { "type": "text", "text": "Running it." },
                   { "type": "toolCall", "id": "c1", "name": "bash", "arguments": { "command": "make" } },
                   { "type": "toolCall", "id": "c2", "name": "read", "arguments": { "path": "a" } }]),
        )
        .message("r1", "toolResult", json!([{ "type": "text", "text": "secret output" }]))
        .add("k1", json!({ "type": "compaction", "summary": "It was fixed." }))
        .add("x1", json!({ "type": "custom", "customType": "x", "data": {} }))
        .message("a2", "assistant", json!([{ "type": "text", "text": "Fixed." }]));
    entries.lines.insert(3, String::new());
    entries.lines.insert(3, "{ torn".to_owned());
    entries.write(&file);

    let found = sessions(&fake).transcript(ID).unwrap().unwrap();
    use ArchiveRole::{Assistant, User};
    assert_eq!(
        texts(&found),
        [
            ("[Image #1] fix the build", User),
            ("Running it.", Assistant),
            ("[tool: bash]", Assistant),
            ("[tool: read]", Assistant),
            ("Fixed.", Assistant),
        ]
    );
    let names: BTreeSet<&str> = found.messages.iter().map(|m| m.uuid.as_str()).collect();
    assert_eq!(names.len(), 5, "every message has a name of its own");
    let conversation = &found.conversation;
    assert_eq!(conversation.folder.as_deref(), Some("/work/a b"));
    assert_eq!(conversation.title, "fix the build");
    assert_eq!(conversation.first_at_ms, Some(found.messages[0].at));
    assert_eq!(conversation.last_at_ms, Some(found.messages[4].at));
    assert!(conversation.first_at_ms < conversation.last_at_ms);

    let mut told = Vec::new();
    read_telling(ID, &file, &mut |line| told.push(line));
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("1 line(s)") && !told[0].contains(ID));
}

#[test]
fn a_conversation_that_went_back_has_the_way_it_took_and_the_name_it_was_given() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let file = fake.agent_dir().join("sessions/--w--").join(named(ID));
    let mut entries = Entries::of(ID, "/w");
    let prompt = |text: &str| json!(text);
    entries
        .message("u1", "user", prompt("begin"))
        .message("u2", "user", prompt("the first way"))
        .add(
            "n1",
            json!({ "type": "session_info", "name": "Release work" }),
        );
    entries.last = Some("u1".to_owned());
    entries.message("u3", "user", prompt("the other way"));
    entries.write(&file);
    let found = sessions(&fake).transcript(ID).unwrap().unwrap();
    use ArchiveRole::User;
    assert_eq!(texts(&found), [("begin", User), ("the other way", User)]);
    assert_eq!(found.conversation.title, "Release work");
    assert!(!found.conversation.title_fallback);
}

/// `sessions` told that Floti's sessions ran in `folders`, and that their
/// conversations were in `records`.
fn knows(sessions: &Sessions, folders: &[PathBuf], records: &[PathBuf]) {
    let known = Whereabouts {
        folders: folders.to_vec(),
        records: records.to_vec(),
        ran: true,
    };
    sessions.use_whereabouts(Arc::new(move || Ok(known.clone())));
}

#[test]
fn a_conversation_is_not_gone_while_the_projects_are_not_known() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let of_fake = sessions(&fake);
    of_fake.use_whereabouts(Arc::new(|| {
        Err(Error::path(
            "read",
            Path::new("floti.db"),
            std::io::Error::other("it is locked"),
        ))
    }));
    assert!(of_fake.records(ID).is_err());
    assert!(of_fake.conversations().is_err());
    assert!(of_fake.transcript(ID).is_err());
}

#[test]
fn conversations_are_found_wherever_pi_was_told_to_keep_them() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let write = |file: PathBuf, id: &str, said: &str| {
        let mut entries = Entries::of(id, "/w");
        entries.message("u1", "user", json!(said));
        entries.write(&file);
    };
    let ids = |sessions: &Sessions| -> Vec<String> {
        let mut found: Vec<String> = sessions
            .conversations()
            .unwrap()
            .into_iter()
            .map(|one| one.id)
            .collect();
        found.sort();
        found
    };
    let default = fake.agent_dir().join("sessions");
    let of_fake = sessions(&fake);
    assert!(ids(&of_fake).is_empty(), "no folder yet");
    assert_eq!(of_fake.root(), default);

    write(default.join("--w--").join(named(ID)), ID, "one");
    // Not where Pi keeps a session's file.
    write(default.join("subagents").join(named(OTHER)), OTHER, "deep");
    assert_eq!(ids(&of_fake), [ID]);

    // `sessionDir`, from `~`, with a file a person named.
    fake.write("settings.json", "{ \"sessionDir\": \"~/kept\", } // mine");
    let kept = dirs.home.join("kept");
    assert_eq!(of_fake.root(), kept);
    write(kept.join("release.jsonl"), OTHER, "two");
    std::fs::write(
        kept.join("notes.jsonl"),
        "{\"type\":\"note\",\"id\":\"n\"}\n",
    )
    .unwrap();
    assert_eq!(ids(&of_fake), [ID, OTHER]);
    assert_eq!(
        of_fake.records(&OTHER.to_uppercase()).unwrap(),
        [kept.join("release.jsonl")]
    );

    // A project's own, once Floti knows the project.
    let project = dirs.folder("a project");
    std::fs::create_dir_all(project.join(".pi")).unwrap();
    std::fs::write(
        project.join(".pi/settings.json"),
        r#"{ "sessionDir": "talks" }"#,
    )
    .unwrap();
    write(project.join("talks").join(named("third")), "third", "three");
    assert_eq!(ids(&of_fake).len(), 2);
    knows(&of_fake, std::slice::from_ref(&project), &[]);
    assert_eq!(ids(&of_fake), [ID, OTHER, "third"]);

    // A relative path of the user's is one in each project without its own.
    let plain = dirs.folder("plain");
    fake.write("settings.json", r#"{ "sessionDir": "mine" }"#);
    write(plain.join("mine").join(named("fourth")), "fourth", "four");
    write(project.join("mine").join(named("fifth")), "fifth", "five");
    let relative = sessions(&fake);
    knows(&relative, &[project.clone(), plain], &[]);
    assert_eq!(ids(&relative), [ID, "fourth", "third"]);

    // Where one was last found, whatever the settings say now.
    let moved = sessions(&fake);
    knows(&moved, &[], &[kept.join("release.jsonl")]);
    assert_eq!(ids(&moved), [ID, OTHER]);

    // The variable comes before every setting.
    let mut settings = fake.settings();
    let given = dirs.folder("given");
    settings
        .env
        .push((OsString::from(PI_SESSION_DIR), given.clone().into()));
    let told = Sessions::new(&settings);
    knows(&told, &[project], &[]);
    assert_eq!(told.root(), given);
    assert_eq!(ids(&told), [ID]);
}

#[test]
fn a_conversation_kept_twice_is_the_one_written_last_and_is_read_again_as_it_grows() {
    let dirs = TestDirs::new();
    let fake = FakePi::install(&dirs);
    let default = fake.agent_dir().join("sessions");
    let [old, new] = ["--a--", "--b--"].map(|folder| default.join(folder).join(named(ID)));
    let mut entries = Entries::of(ID, "/w");
    entries.message("u1", "user", json!("begin"));
    entries.write(&old);
    entries.write(&new);
    let past = SystemTime::now() - std::time::Duration::from_secs(60);
    let opened = std::fs::File::options().write(true).open(&old).unwrap();
    opened.set_modified(past).unwrap();
    let sessions = sessions(&fake);
    let found = sessions.conversations().unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].file, new);
    assert_eq!(sessions.record(ID).unwrap(), Some(new.clone()));

    entries.message("u2", "user", json!("go on"));
    entries.write(&new);
    let grown = sessions.conversations().unwrap();
    assert!(grown[0].last_at_ms > found[0].last_at_ms);
    assert!(sessions.transcript(OTHER).unwrap().is_none());
}
