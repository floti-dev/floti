use std::fs::File;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;

use serde_json::{Value, json};
use url::Url;

use super::*;
use crate::testkit::{PATIENCE, TestDirs};

const ME: ClientId = ClientId(1);

fn piece(url: &str) -> Piece {
    Piece {
        name: "piece".into(),
        url: Url::parse(url).unwrap(),
        bytes: 1,
        sha256: String::new(),
        program: true,
    }
}

/// What the host has, over a data folder with the folder in it or without.
fn samples(dirs: &TestDirs, has_folder: bool) -> Samples {
    if has_folder {
        std::fs::create_dir(dirs.data.join(SAMPLES_FOLDER)).unwrap();
    }
    Samples::new(
        &dirs.data,
        Some(vec![piece("https://example.com/speech-1.0")]),
        Some(vec![piece("https://example.com/cleanup-2.0")]),
    )
}

/// Half a second, begun at a time the tests know.
fn sample() -> Sample {
    Sample {
        id: 7,
        recording: Recording {
            begun: UNIX_EPOCH + Duration::from_millis(1_793_133_053_462),
            encoding: SoundEncoding::ImaAdpcm,
            sound: [1, 2].repeat(8_000),
        },
        said: "um a xylophone in tracker".into(),
        heard: "a xylophone in Trackr".into(),
        text: "A xylophone in Trackr.".into(),
        improved: Improved {
            asked: true,
            turned_down: Some("changed a number"),
            left_alone: None,
        },
        took: Took {
            speech: Duration::from_millis(300),
            rules: Duration::from_millis(4),
            cleanup: Duration::from_millis(900),
        },
        words: vec![OwnWord {
            word: "Trackr".into(),
            heard: vec!["tracker".into()],
            what: None,
        }],
        names: vec!["Longship".into()],
    }
}

pub(crate) fn names_in(dirs: &TestDirs) -> Vec<String> {
    let files = std::fs::read_dir(dirs.data.join(SAMPLES_FOLDER)).unwrap();
    let mut names: Vec<String> = files
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_dictation_leaves_its_sound_and_what_became_of_it() {
    let dirs = TestDirs::new();
    let samples = samples(&dirs, true);
    assert_eq!(samples.write(&sample()), None);
    let name = "20261027T203053.462Z-7";
    let (told, sound) = (format!("{name}.json"), format!("{name}.wav"));
    assert_eq!(names_in(&dirs), [told.clone(), sound.clone()]);
    let folder = dirs.data.join(SAMPLES_FOLDER);
    for file in [&told, &sound] {
        let is_private = private_files::Native.owner_only(&folder.join(file));
        assert!(is_private.unwrap(), "{file}");
    }

    let sound = std::fs::read(folder.join(sound)).unwrap();
    let mut header: Vec<u8> = Vec::new();
    header.extend(b"RIFF\xa4\x3e\x00\x00WAVEfmt \x10\x00\x00\x00");
    // Plain samples, one channel, 16000 a second in 32000 bytes, 16 bits each.
    header.extend(b"\x01\x00\x01\x00\x80\x3e\x00\x00\x00\x7d\x00\x00\x02\x00\x10\x00");
    header.extend(b"data\x80\x3e\x00\x00");
    assert_eq!(sound[..44], header);
    assert_eq!(sound[44..], [1_u8, 2].repeat(8_000));

    let told = std::fs::read(folder.join(told)).unwrap();
    let told: Value = serde_json::from_slice(&told).unwrap();
    let expected = json!({
        "version": 1,
        "begun": "2026-10-27T20:30:53.462Z",
        "seconds": 0.5,
        "encoding": "imaAdpcm",
        "said": "um a xylophone in tracker",
        "heard": "a xylophone in Trackr",
        "text": "A xylophone in Trackr.",
        "improved": { "asked": true, "turnedDown": "changed a number", "leftAlone": null },
        "took": { "speech": 300, "rules": 4, "cleanup": 900 },
        "words": [{ "word": "Trackr", "heard": ["tracker"], "what": null }],
        "names": ["Longship"],
        "versions": {
            "floti": FLOTI_VERSION,
            "speech": ["https://example.com/speech-1.0"],
            "cleanup": ["https://example.com/cleanup-2.0"],
        },
    });
    assert_eq!(told, expected);
}

#[test]
fn without_the_folder_nothing_is_recorded_or_written_and_it_is_not_made() {
    let dirs = TestDirs::new();
    let samples = samples(&dirs, false);
    assert!(samples.recording(SoundEncoding::Pcm16).is_none());
    // As for one whose folder went away while it was said.
    assert_eq!(samples.write(&sample()), None);
    assert!(!dirs.data.join(SAMPLES_FOLDER).exists());

    std::fs::create_dir(dirs.data.join(SAMPLES_FOLDER)).unwrap();
    assert!(samples.recording(SoundEncoding::Pcm16).is_some());
}

#[test]
fn a_dictation_nothing_was_said_in_leaves_nothing() {
    let dirs = TestDirs::new();
    let samples = samples(&dirs, true);
    let mut silent = sample();
    silent.said = " ".into();
    assert_eq!(samples.write(&silent), None);
    let mut soundless = sample();
    soundless.recording.sound.clear();
    assert_eq!(samples.write(&soundless), None);
    assert!(names_in(&dirs).is_empty());
}

#[test]
fn only_what_nobody_threw_away_is_still_wanted() {
    let dirs = TestDirs::new();
    let samples = Arc::new(samples(&dirs, true));
    let is_wanted = |client, id| samples.wanted().contains_key(&(client, id));
    let you = ClientId(2);
    samples.begun(ME, 1);
    samples.cancel(you, 1);
    assert!(is_wanted(ME, 1), "only its own client cancels it");
    let first = samples.finishing(ME, 1).expect("it is to be kept");
    assert!(samples.finishing(ME, 1).is_none(), "it is finished once");

    // The next one throws away what was not finished, and only that.
    samples.begun(you, 2);
    samples.begun(ME, 3);
    samples.begun(ME, 4);
    assert!(is_wanted(ME, 1) && is_wanted(you, 2) && is_wanted(ME, 4));
    assert!(!is_wanted(ME, 3));

    // Whatever ends the finishing, nothing is left of it.
    drop(first);
    assert!(!is_wanted(ME, 1));

    // Thrown away while it is finishing, it is not kept.
    let finishing = samples.finishing(ME, 4).unwrap();
    samples.cancel(ME, 4);
    finishing.keep(sample());
    samples.begun(ME, 5);
    samples.left(ME);
    assert!(samples.finishing(ME, 5).is_none());
    assert!(is_wanted(you, 2));
    assert!(names_in(&dirs).is_empty());
}

#[test]
fn a_file_that_is_there_is_never_replaced() {
    let dirs = TestDirs::new();
    let samples = samples(&dirs, true);
    let name = "20261027T203053.462Z-7.wav";
    let theirs = dirs.data.join(SAMPLES_FOLDER).join(name);
    std::fs::write(&theirs, "theirs").unwrap();
    let line = samples.write(&sample()).expect("it is told");
    assert!(line.contains(name), "{line}");
    assert_eq!(std::fs::read(&theirs).unwrap(), b"theirs");
    assert_eq!(names_in(&dirs), [name], "and no json without its sound");
}

/// What the host has over a disk that waits for the test, with the folder there,
/// and what answers for each file whether it is made.
pub(crate) fn on_a_slow_disk(dirs: &TestDirs) -> (Samples, mpsc::Sender<io::Result<()>>) {
    let mut samples = samples(dirs, true);
    let (answer, answers) = mpsc::channel();
    samples.files = Box::new(Disk(Mutex::new(answers)));
    (samples, answer)
}

/// The sound of [`sample`].
pub(crate) fn recording() -> Recording {
    sample().recording
}

/// A disk that makes a file only once the test lets it, or refuses.
struct Disk(Mutex<mpsc::Receiver<io::Result<()>>>);

impl PrivateFiles for Disk {
    fn create_new(&self, path: &Path) -> io::Result<File> {
        let answer = self.0.lock().unwrap().recv_timeout(PATIENCE);
        answer.expect("the test answers")?;
        private_files::Native.create_new(path)
    }

    fn create_folder(&self, path: &Path) -> io::Result<()> {
        panic!("{} is the user's to make", path.display());
    }

    fn sync_folder(&self, folder: &Path) -> io::Result<()> {
        private_files::Native.sync_folder(folder)
    }

    fn owner_only(&self, path: &Path) -> crate::Result<bool> {
        private_files::Native.owner_only(path)
    }
}

#[test]
fn a_disk_that_refuses_is_one_line_that_says_nothing_of_what_was_said() {
    let dirs = TestDirs::new();
    let (samples, answer) = on_a_slow_disk(&dirs);
    answer.send(Err(io::ErrorKind::StorageFull.into())).unwrap();
    let line = samples.write(&sample()).expect("it is told");
    assert!(line.contains(SAMPLES_FOLDER), "{line}");
    assert!(!line.contains("xylophone"), "{line}");
    assert!(!line.contains('\n'), "{line}");
    assert!(names_in(&dirs).is_empty());
}

#[tokio::test]
async fn nobody_waits_for_the_files() {
    let dirs = TestDirs::new();
    let (samples, answer) = on_a_slow_disk(&dirs);
    // It comes back though the disk has not answered.
    let kept = Arc::new(samples).keep(sample());
    assert!(names_in(&dirs).is_empty());
    answer.send(Ok(())).unwrap();
    answer.send(Ok(())).unwrap();
    kept.await.unwrap();
    assert_eq!(names_in(&dirs).len(), 2);
}

#[test]
fn a_full_folder_gets_no_more_and_that_is_told_once() {
    let dirs = TestDirs::new();
    let mut samples = samples(&dirs, true);
    let holds = Arc::new(AtomicU64::new(MOST));
    let held = Arc::clone(&holds);
    samples.size_of = Box::new(move |_| Ok(held.load(Ordering::SeqCst)));
    let line = samples.write(&sample()).expect("it is told");
    assert!(line.contains("5 GB"), "{line}");
    assert_eq!(samples.write(&sample()), None);
    assert!(names_in(&dirs).is_empty());

    // The user made room.
    holds.store(MOST - 1, Ordering::SeqCst);
    assert_eq!(samples.write(&sample()), None);
    assert_eq!(names_in(&dirs).len(), 2);
    holds.store(MOST, Ordering::SeqCst);
    assert!(samples.write(&sample()).is_some());
}

#[test]
fn how_much_the_folder_holds_is_what_its_files_take() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("some files");
    std::fs::write(folder.join("a"), [0; 10]).unwrap();
    std::fs::write(folder.join("b"), [0; 5]).unwrap();
    assert_eq!(size_of(&folder).unwrap(), 15);
}

#[test]
fn a_recording_prints_only_its_length() {
    assert_eq!(
        format!("{:?}", sample().recording),
        "Recording(16000 bytes)"
    );
}
