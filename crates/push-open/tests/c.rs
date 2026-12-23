//! The C function, called as an iPhone's extension calls it, and by two
//! processes at once, as the app and its extension are.

use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use floti_protocol::Bytes;
use floti_protocol::backend::BackendId;
use floti_protocol::noise::KeyPair;
use floti_protocol::push::{PUSH_VERSION, PushKind, PushMessage};
use floti_push_open::floti_push_open;
use serde_json::{Value, json};

unsafe extern "C" fn answered(context: *mut c_void, answer: *const u8, len: usize) {
    // SAFETY: `ask` gives its own vector, and the function its answer.
    let (answers, answer) = unsafe {
        (
            &mut *context.cast::<Vec<Value>>(),
            std::slice::from_raw_parts(answer, len),
        )
    };
    answers.push(serde_json::from_slice(answer).unwrap());
}

/// Everything the function answers.
fn ask(asked: &[u8]) -> Vec<Value> {
    let mut answers = Vec::<Value>::new();
    let context = (&raw mut answers).cast::<c_void>();
    // SAFETY: `asked` and `answers` outlive the call.
    unsafe { floti_push_open(asked.as_ptr(), asked.len(), context, Some(answered)) };
    answers
}

/// What is asked to open the message `id` of session `session`.
fn asked(studio: &KeyPair, messages: &KeyPair, marks: &Path, session: u64, id: u8) -> Vec<u8> {
    let message = PushMessage {
        v: PUSH_VERSION,
        id: Bytes([vec![id; 8], session.to_le_bytes().to_vec()].concat()),
        at_ms: id.into(),
        session,
        name: "checkout".to_owned(),
        agent: BackendId::claude_code(),
        folder: "shop".to_owned(),
        kind: PushKind::Finished,
        text: Some("All green".to_owned()),
        cut: false,
        prompt: None,
    };
    let sealed = message.seal(studio, &messages.public()).unwrap();
    let asked = json!({
        "sealed": URL_SAFE_NO_PAD.encode(sealed),
        "keys": {
            "messageKey": messages.private().expose_secret(),
            "hosts": [{ "id": "studio", "name": "Studio", "flotiHostKey": studio.public().to_hex() }],
        },
        "marks": marks,
    });
    serde_json::to_vec(&asked).unwrap()
}

#[test]
fn a_message_opens_and_a_repeated_or_old_one_gives_the_newest_silently() {
    let [studio, messages] = [(); 2].map(|()| KeyPair::generate().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let marks = folder.path().join("told.json");
    let of = |id| asked(&studio, &messages, &marks, 7, id);
    let told = |alert: bool, at_ms: u64| {
        json!({
            "is": "post",
            "alert": alert,
            "note": {
                "host": "studio", "computer": "Studio", "session": 7, "atMs": at_ms,
                "name": "checkout", "agent": "claude-code", "folder": "shop",
                "kind": "finished", "text": "All green", "cut": false, "prompt": null,
            },
        })
    };
    let newest = of(5);
    assert_eq!(ask(&newest), [told(true, 5)]);
    assert_eq!(ask(&newest), [told(false, 5)]);
    assert_eq!(ask(&of(4)), [told(false, 5)]);

    let stranger = KeyPair::generate().unwrap();
    let unknown = asked(&stranger, &messages, &marks, 7, 9);
    let mut unknown: Value = serde_json::from_slice(&unknown).unwrap();
    unknown["keys"]["hosts"][0]["flotiHostKey"] = json!(studio.public().to_hex());
    assert_eq!(
        ask(&serde_json::to_vec(&unknown).unwrap()),
        [json!(null); 0]
    );
    assert_eq!(ask(b"no json"), [json!(null); 0]);
}

/// In a process this test started: the file with what it is to ask.
const ASKS: &str = "FLOTI_PUSH_OPEN_TEST_ASKS";
const EACH: u64 = 60;

#[test]
fn two_processes_at_once_lose_no_mark() {
    if let Some(asks) = std::env::var_os(ASKS) {
        return open_all(Path::new(&asks));
    }
    let [studio, messages] = [(); 2].map(|()| KeyPair::generate().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let marks = folder.path().join("told.json");
    let asks: Vec<Vec<Vec<u8>>> = [0, EACH]
        .map(|from| {
            let sessions = from..from + EACH;
            sessions
                .map(|session| asked(&studio, &messages, &marks, session, 1))
                .collect()
        })
        .into();

    let mut processes: Vec<_> = (0..)
        .zip(&asks)
        .map(|(number, asks): (u8, _)| {
            let file = folder.path().join(format!("asks-{number}"));
            std::fs::write(&file, asks.join(&b'\n')).unwrap();
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "two_processes_at_once_lose_no_mark",
                    "--exact",
                    "--nocapture",
                ])
                .env(ASKS, file)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut outputs = Vec::new();
    for process in &mut processes {
        let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap().contains("ready")));
        outputs.push(lines);
    }
    for process in &mut processes {
        process.stdin.take().unwrap().write_all(b"go\n").unwrap();
    }
    for (mut process, output) in processes.into_iter().zip(outputs) {
        output.for_each(drop);
        assert!(process.wait().unwrap().success());
    }

    // One whose mark was lost would be new.
    let alerts = asks.iter().flatten().map(|asked| {
        let answers = ask(asked);
        answers[0]["alert"].as_bool()
    });
    let alerts: Vec<_> = alerts.collect();
    assert_eq!(
        alerts,
        vec![Some(false); 2 * usize::try_from(EACH).unwrap()]
    );
}

/// Asks what is in `file`, once it is told to go. It ends with the process that
/// started it, whose end closes what it waits on.
fn open_all(file: &Path) {
    let asks = std::fs::read(file).unwrap();
    println!("ready");
    let mut go = String::new();
    std::io::stdin().read_line(&mut go).unwrap();
    assert_eq!(go, "go\n");
    for asked in asks.split(|byte| *byte == b'\n') {
        assert_eq!(ask(asked)[0]["alert"], true);
    }
}
