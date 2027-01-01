use std::sync::Mutex;

use url::Url;

use super::*;
use crate::sha256::hex_digest;
use crate::testkit::{TestDirs, link_file, link_folder};

/// A server's answers in the order they are given, each to one ask.
#[derive(Default)]
struct Server {
    answers: Mutex<Vec<Answer>>,
    /// Where each ask wanted to begin.
    asked: Mutex<Vec<u64>>,
}

enum Answer {
    /// This much of the rest of it, then the connection drops.
    Cut(&'static [u8], usize),
    Rest(&'static [u8]),
    /// The rest of it in pieces as small as a network's.
    Pieces(&'static [u8]),
    /// All of it, wherever it was asked to begin.
    Whole(&'static [u8]),
    Silence,
    NotThere,
    /// All but the last byte, and then somebody stops the download.
    Stopped(&'static [u8]),
}

impl Server {
    fn answering(answers: impl IntoIterator<Item = Answer>) -> Self {
        let mut answers: Vec<Answer> = answers.into_iter().collect();
        answers.reverse();
        Self {
            answers: Mutex::new(answers),
            asked: Mutex::default(),
        }
    }

    fn asked(&self) -> Vec<u64> {
        self.asked.lock().unwrap().clone()
    }
}

impl Resume for Server {
    fn get_from(
        &self,
        _url: &Url,
        from: u64,
        _limit: u64,
        stop: &Stop,
        sink: &mut dyn FnMut(u64, &[u8]) -> io::Result<()>,
    ) -> Result<(), FetchError> {
        self.asked.lock().unwrap().push(from);
        let answer = self.answers.lock().unwrap().pop();
        let start = usize::try_from(from).unwrap();
        let cut = || Err(FetchError::Cut("the connection closed".into()));
        match answer.expect("no more is asked than the test says") {
            Answer::Cut(body, most) => {
                sink(from, &body[start..start + most]).map_err(FetchError::Sink)?;
                cut()
            }
            Answer::Rest(body) => {
                // In two pieces, as a network hands a body over.
                let (first, second) = body[start..].split_at((body.len() - start) / 2);
                sink(from, first).map_err(FetchError::Sink)?;
                sink(from + first.len() as u64, second).map_err(FetchError::Sink)
            }
            Answer::Pieces(body) => {
                let mut at = from;
                for piece in body[start..].chunks(PIECE) {
                    sink(at, piece).map_err(FetchError::Sink)?;
                    at += piece.len() as u64;
                }
                Ok(())
            }
            Answer::Whole(body) => sink(0, body).map_err(FetchError::Sink),
            Answer::Silence => cut(),
            Answer::NotThere => Err(FetchError::NotFound),
            Answer::Stopped(body) => {
                sink(from, &body[start..body.len() - 1]).map_err(FetchError::Sink)?;
                stop.ask();
                cut()
            }
        }
    }
}

/// What a network brings at a time.
const PIECE: usize = 16 * 1024;

/// A disk with this much room, which remembers what it let run.
struct Disk(Option<u64>, Mutex<Vec<String>>, Flushes);

/// How long the file was at each flush, and how many flushes work before one is
/// refused, if any is.
#[derive(Default)]
struct Flushes {
    lengths: Mutex<Vec<u64>>,
    good: Option<usize>,
}

impl Downloads for Disk {
    fn free(&self, _folder: &Path) -> Option<u64> {
        self.0
    }

    fn flush(&self, file: &File) -> io::Result<()> {
        let mut lengths = self.2.lengths.lock().unwrap();
        if self.2.good == Some(lengths.len()) {
            return Err(io::Error::other("the disk is full"));
        }
        lengths.push(file.metadata()?.len());
        Ok(())
    }

    fn let_run(&self, path: &Path) -> io::Result<()> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        self.1.lock().unwrap().push(name);
        Ok(())
    }
}

const MODEL: &[u8] = b"a model of sixty letters, more or less, as it was published..";
const ENGINE: &[u8] = b"an engine";

fn piece(name: &str, body: &[u8], program: bool) -> Piece {
    Piece {
        name: name.to_owned(),
        url: Url::parse(&format!("https://example.com/{name}")).unwrap(),
        bytes: body.len() as u64,
        sha256: hex_digest(body),
        program,
    }
}

struct World {
    files: Files,
    disk: Disk,
    came: Vec<u64>,
    /// How many tries that brought nothing it puts up with.
    patience: u32,
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        Self {
            files: Files::new(dirs.root().join("speech files"), "a test"),
            disk: Disk(None, Mutex::default(), Flushes::default()),
            came: Vec::new(),
            patience: 0,
            dirs,
        }
    }

    fn complete(&mut self, server: &Server, pieces: &[Piece]) -> Result<(), Ended> {
        self.came.clear();
        self.files.complete(
            pieces,
            &mut Means {
                network: server,
                disk: &self.disk,
                stop: &Stop::default(),
                again: &mut |tries| tries <= self.patience,
                came: &mut |here| self.came.push(here),
            },
        )
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.files.folder())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

#[test]
fn the_pieces_come_whole_are_put_in_place_and_are_not_asked_for_again() {
    let mut world = World::new();
    let pieces = [piece("engine", ENGINE, true), piece("model", MODEL, false)];
    assert!(!world.files.are_whole(&pieces));
    assert_eq!(world.files.here(&pieces), 0);

    let server = Server::answering([Answer::Rest(ENGINE), Answer::Rest(MODEL)]);
    world.complete(&server, &pieces).unwrap();

    assert!(world.files.are_whole(&pieces));
    let all = (ENGINE.len() + MODEL.len()) as u64;
    assert_eq!(world.files.here(&pieces), all);
    assert_eq!(world.came.last(), Some(&all));
    assert!(world.came.is_sorted(), "{:?}", world.came);
    assert_eq!(world.names(), ["engine", "model", RECORD]);
    let run = world.disk.1.lock().unwrap().clone();
    assert_eq!(run.len(), 1, "only the engine is let run");
    assert!(run[0].starts_with("engine."), "before it has its name");

    world.complete(&Server::default(), &pieces).unwrap();
}

#[test]
fn a_download_that_broke_off_goes_on_where_it_was() {
    let mut world = World::new();
    let pieces = [piece("model", MODEL, false)];
    // At once after a try that brought something, and later once it gave up.
    let server = Server::answering([
        Answer::Cut(MODEL, 10),
        Answer::Cut(MODEL, 5),
        Answer::Silence,
    ]);
    let ended = world.complete(&server, &pieces).unwrap_err();
    assert!(matches!(ended, Ended::Failed(_)));
    assert_eq!(server.asked(), [0, 10, 15]);
    assert_eq!(world.files.here(&pieces), 15);
    assert!(!world.files.are_whole(&pieces));

    world.patience = 1;
    let server = Server::answering([Answer::Silence, Answer::Rest(MODEL)]);
    world.complete(&server, &pieces).unwrap();
    assert_eq!(server.asked(), [15, 15]);
    assert!(world.files.are_whole(&pieces));
}

#[test]
fn a_server_that_cannot_go_on_sends_it_whole_again() {
    let mut world = World::new();
    let pieces = [piece("model", MODEL, false)];
    let server = Server::answering([Answer::Cut(MODEL, 10), Answer::Whole(MODEL)]);
    world.complete(&server, &pieces).unwrap();
    assert_eq!(fs::read(world.files.folder().join("model")).unwrap(), MODEL);
}

#[test]
fn a_file_that_is_not_the_one_meant_is_never_put_in_place() {
    let mut world = World::new();
    let other: &[u8] = &[b'x'; 61];
    assert_eq!(other.len(), MODEL.len());
    let pieces = [piece("model", MODEL, false)];
    let ended = world.complete(&Server::answering([Answer::Rest(other)]), &pieces);
    assert!(matches!(ended, Err(Ended::Failed(_))));
    assert_eq!(
        world.files.here(&pieces),
        0,
        "nothing of it is gone on with"
    );
    let ended = world.complete(&Server::answering([Answer::NotThere]), &pieces);
    assert!(matches!(ended, Err(Ended::Failed(_))));
    assert!(!world.files.folder().join("model").exists());
}

#[test]
fn a_download_that_is_stopped_keeps_what_came() {
    let mut world = World::new();
    let pieces = [piece("model", MODEL, false)];
    let server = Server::answering([Answer::Stopped(MODEL)]);
    assert_eq!(world.complete(&server, &pieces), Err(Ended::Stopped));
    assert_eq!(world.files.here(&pieces), MODEL.len() as u64 - 1);
}

/// A body of some flushes and a bit, no two blocks of it alike.
fn long_body() -> &'static [u8] {
    let words = 0..(FLUSH * 5 / 2 / 4) as u32;
    Vec::leak(words.flat_map(u32::to_le_bytes).collect())
}

#[test]
fn a_long_file_is_put_on_the_disk_as_it_comes() {
    let mut world = World::new();
    let body = long_body();
    let pieces = [piece("model", body, false)];
    let server = Server::answering([Answer::Pieces(body)]);
    world.complete(&server, &pieces).unwrap();

    assert_eq!(fs::read(world.files.folder().join("model")).unwrap(), body);
    assert!(world.came.is_sorted());
    assert_eq!(world.came.last(), Some(&(body.len() as u64)));
    let mut before = 0;
    let most = FLUSH + (CHUNK + PIECE) as u64;
    for length in world.disk.2.lengths.lock().unwrap().iter() {
        assert!((FLUSH..=most).contains(&(length - before)), "{length}");
        before = *length;
    }
    let left = body.len() as u64 - before;
    assert!(left < FLUSH, "{left} bytes wait for the end");
}

#[test]
fn a_disk_that_refuses_in_the_middle_ends_the_download_and_says_why() {
    let mut world = World::new();
    let body = long_body();
    let pieces = [piece("model", body, false)];
    world.disk.2.good = Some(1);
    let server = Server::answering([Answer::Pieces(body)]);
    let ended = world.complete(&server, &pieces);
    let why = "The download could not be saved: the disk is full.";
    assert_eq!(ended, Err(Ended::Failed(why.to_owned())));
    let here = world.files.here(&pieces);
    assert!(world.came.iter().all(|came| *came <= here), "{here}");

    world.disk.2.good = None;
    let server = Server::answering([Answer::Pieces(body)]);
    world.complete(&server, &pieces).unwrap();
    assert_eq!(server.asked(), [here], "it goes on with what is there");
}

#[test]
fn what_waits_for_a_slow_disk_has_a_bound() {
    let (mut queue, blocks) = Queue::new();
    let (told, pieces) = std::sync::mpsc::channel();
    let adding = thread::spawn(move || {
        let mut at = 0;
        while queue.add(at, &[7; PIECE]).is_ok() {
            at += PIECE as u64;
            told.send(at).unwrap();
        }
    });
    // Nothing is written: a block of one piece in each place, and one more that
    // is all but full.
    let room = (QUEUE * PIECE + CHUNK - PIECE) as u64;
    while pieces.recv().unwrap() < room {}
    drop(blocks);
    assert_eq!(pieces.iter().last(), None, "no more is taken in");
    adding.join().unwrap();
}

#[test]
fn nothing_is_asked_for_that_the_disk_has_no_room_for() {
    let mut world = World::new();
    world.disk.0 = Some(ROOM_TO_SPARE);
    let pieces = [piece("model", MODEL, false)];
    let Err(Ended::Failed(why)) = world.complete(&Server::default(), &pieces) else {
        panic!("it has no room");
    };
    assert_eq!(
        why,
        "There is not enough room on this disk: 201 MB are needed, and 200 MB are free."
    );
    world.disk.0 = Some(ROOM_TO_SPARE + MODEL.len() as u64);
    let server = Server::answering([Answer::Rest(MODEL)]);
    world.complete(&server, &pieces).unwrap();
}

#[test]
fn a_newer_piece_takes_the_place_of_the_old_and_the_rest_stays() {
    let mut world = World::new();
    let old = [
        piece("engine", ENGINE, true),
        piece("library", ENGINE, false),
        piece("model", MODEL, false),
    ];
    let server = Server::answering([
        Answer::Rest(ENGINE),
        Answer::Rest(ENGINE),
        Answer::Rest(MODEL),
    ]);
    world.complete(&server, &old).unwrap();

    let newer: &[u8] = b"an engine, newer";
    let new = [piece("engine", newer, true), piece("model", MODEL, false)];
    assert!(!world.files.are_whole(&new));
    let server = Server::answering([Answer::Rest(newer)]);
    world.complete(&server, &new).unwrap();
    assert_eq!(world.names(), ["engine", "model", RECORD]);
    assert_eq!(
        fs::read(world.files.folder().join("engine")).unwrap(),
        newer
    );
}

#[test]
fn what_is_in_place_can_be_used_until_all_that_is_new_has_come() {
    let mut world = World::new();
    let old = [
        piece("engine-1", ENGINE, true),
        piece("model", MODEL, false),
    ];
    let server = Server::answering([Answer::Rest(ENGINE), Answer::Rest(MODEL)]);
    world.complete(&server, &old).unwrap();

    // Of the same name, and another file.
    let newer: &[u8] = b"a newer model";
    let new = [
        piece("engine-2", ENGINE, true),
        piece("model", newer, false),
    ];
    let broken = Server::answering([Answer::Rest(ENGINE), Answer::Cut(newer, 5), Answer::Silence]);
    assert!(world.complete(&broken, &new).is_err());
    assert!(world.files.are_whole(&old));
    assert_eq!(world.files.here(&new), ENGINE.len() as u64 + 5);
    // What is cleared is what neither needs.
    world.files.clear_old(&new);
    assert!(!world.files.are_whole(&old));
    assert_eq!(world.files.here(&new), ENGINE.len() as u64 + 5);

    let server = Server::answering([Answer::Rest(newer)]);
    world.complete(&server, &new).unwrap();
    assert_eq!(server.asked(), [5], "only the rest of it comes");
    assert!(world.files.are_whole(&new));
    assert_eq!(world.names(), ["engine-2", "model", RECORD]);
}

/// A world with the model in place, and that piece.
fn with_model() -> (World, [Piece; 1]) {
    let mut world = World::new();
    let pieces = [piece("model", MODEL, false)];
    let server = Server::answering([Answer::Rest(MODEL)]);
    world.complete(&server, &pieces).unwrap();
    (world, pieces)
}

#[test]
fn a_damaged_file_is_found_and_comes_again() {
    let (mut world, pieces) = with_model();
    let model = world.files.folder().join("model");
    let look = |world: &World| world.files.check(&pieces, &Stop::default()).unwrap();
    look(&world);
    assert!(world.files.are_whole(&pieces), "nothing is wrong with it");

    fs::write(&model, vec![b'x'; MODEL.len()]).unwrap();
    assert!(world.files.are_whole(&pieces), "its length says nothing");
    look(&world);
    assert!(!world.files.are_whole(&pieces));
    let server = Server::answering([Answer::Rest(MODEL)]);
    world.complete(&server, &pieces).unwrap();
    assert_eq!(fs::read(&model).unwrap(), MODEL);
}

#[test]
fn a_folder_kept_elsewhere_is_used_and_only_our_files_in_it_go() {
    let mut world = World::new();
    let elsewhere = world.dirs.folder("another disk");
    link_folder(&elsewhere, world.files.folder());
    fs::write(elsewhere.join("a letter"), "dear").unwrap();
    let old = [
        piece("library", ENGINE, false),
        piece("model", MODEL, false),
    ];
    let server = Server::answering([Answer::Rest(ENGINE), Answer::Cut(MODEL, 9), Answer::Silence]);
    assert!(world.complete(&server, &old).is_err());

    // Neither the old library nor the old model's part is any piece's now.
    let new = [piece("model", ENGINE, false)];
    let server = Server::answering([Answer::Rest(ENGINE)]);
    world.complete(&server, &new).unwrap();
    assert_eq!(world.names(), ["a letter", "model", RECORD]);
    world.files.remove(&new).unwrap();
    assert_eq!(world.names(), ["a letter"]);
}

#[test]
fn a_link_in_the_place_of_a_file_is_unlinked_and_not_written_through() {
    let (mut world, pieces) = with_model();
    let folder = world.files.folder().to_path_buf();
    let theirs = world.dirs.root().join("theirs");
    fs::write(&theirs, MODEL).unwrap();
    let part = world.files.part(&pieces[0]);
    for name in [folder.join("model"), part, folder.join(RECORD_NEW)] {
        let _ = fs::remove_file(&name);
        link_file(&theirs, &name);
    }
    assert!(!world.files.are_whole(&pieces), "a link is not our file");
    let server = Server::answering([Answer::Rest(MODEL)]);
    world.complete(&server, &pieces).unwrap();
    assert_eq!(
        server.asked(),
        [0],
        "what the link led to is not gone on with"
    );
    assert!(!links::is_link(&folder.join("model")));

    fs::remove_file(folder.join("model")).unwrap();
    link_file(&theirs, &folder.join("model"));
    world.files.remove(&pieces).unwrap();
    assert_eq!(world.names(), Vec::<String>::new());
    assert_eq!(fs::read(&theirs).unwrap(), MODEL);
}

#[test]
fn a_record_that_names_a_file_elsewhere_deletes_nothing_there() {
    let (world, pieces) = with_model();
    let theirs = world.dirs.root().join("theirs");
    fs::write(&theirs, "x").unwrap();
    let record = BTreeMap::from([
        ("../theirs".to_owned(), String::new()),
        (theirs.to_string_lossy().into_owned(), String::new()),
    ]);
    world.files.write_down(&record).unwrap();
    world.files.remove(&pieces).unwrap();
    assert!(theirs.exists());
}

#[test]
fn removing_takes_what_came_and_no_folder() {
    let mut world = World::new();
    let pieces = [piece("engine", ENGINE, true), piece("model", MODEL, false)];
    world.files.remove(&pieces).unwrap();
    let server = Server::answering([Answer::Rest(ENGINE), Answer::Cut(MODEL, 9), Answer::Silence]);
    assert!(world.complete(&server, &pieces).is_err());
    fs::create_dir(world.files.folder().join("a folder")).unwrap();
    world.files.remove(&pieces).unwrap();
    assert_eq!(world.names(), ["a folder"]);
    assert_eq!(world.files.here(&pieces), 0);
}
