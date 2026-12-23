//! The pictures a client sends for a session's messages (`session:picture`),
//! from their first bytes to the end of the session.
//!
//! **Where they are.** In [`FOLDER`] of the session's launch folder, which is
//! under the host's data folder and goes with the session, or at the next
//! host's start after a crash. Each file has a name the host makes. The id a
//! client gives a picture is a key here and never part of a path.
//!
//! **In pieces, in order.** A piece is written where the last one ended. One
//! that starts anywhere else writes nothing and is answered with where the
//! next one starts, so a client that lost an answer goes on from there. What
//! arrives is held to the length first announced, to [`MOST_BYTES`] and to the
//! four picture formats by content. The file is the user's alone from the moment
//! it is made, and is written through one handle to its end, so no link put in
//! its place is followed.
//!
//! **Until it is sent.** At most [`MOST_UNSENT`] wait for the message they go
//! with; past that the one longest without a new piece makes way. They are
//! known in memory only: what a host left unsent is removed by the next one
//! ([`remove_all_but`]). A message takes its pictures with it, and names their
//! files in its row ([`Sent`]). Taken back, it has them removed; typed, they
//! stay until the session ends, since an agent may read them late.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use floti_protocol::channels::sessions::{PICTURE_PIECE_LEN, SessionPictureRequest};
use serde::{Deserialize, Serialize};

use crate::agent::pictures::{Format, HEAD_CHARS};
use crate::agent::{fill_random, hex};
use crate::conversation::picture::MOST_BYTES;
use crate::platform::links;
use crate::platform::private_files::{Native as NativeFiles, PrivateFiles as _};
use crate::session::SessionId;

/// The folder of a session's pictures in its launch folder.
const FOLDER: &str = "pictures";

/// The most pictures one message carries.
pub(super) const MOST_IN_A_MESSAGE: usize = 10;

/// The most pictures of one session that wait for their message: two
/// messages' worth.
const MOST_UNSENT: usize = 20;

/// The longest id a client may give a picture, in bytes.
const ID_BYTES: usize = 200;

const NOT_WRITTEN: &str = "The host could not store the picture.";
const NOT_A_PICTURE: &str = "The file is not a PNG, JPEG, GIF or WebP picture.";

/// A picture a message was sent with, as its row keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Sent {
    /// The client's id for it.
    pub id: String,
    /// Its file's name in the session's folder of pictures.
    pub file: String,
}

/// A picture that waits for its message.
struct Upload {
    id: String,
    /// The file it is written through, until it is whole.
    writing: Option<File>,
    path: PathBuf,
    /// Its first bytes, which tell its format.
    head: Vec<u8>,
    received: u64,
    total: u64,
}

/// The pictures of every session that wait for their message.
#[derive(Default)]
pub(super) struct Pictures {
    /// Each session's, the one longest without a new piece first.
    unsent: Mutex<HashMap<SessionId, Vec<Upload>>>,
}

impl Pictures {
    /// Takes `piece` of a picture for session `session`, whose launch folder
    /// is `launch`. How many of the picture's bytes the host has. `running`
    /// says whether the session still runs.
    ///
    /// # Errors
    ///
    /// A sentence when the picture is not taken. What there was of it is then
    /// gone, unless the piece is for another one.
    pub fn take(
        &self,
        session: SessionId,
        launch: &Path,
        piece: &SessionPictureRequest,
        running: impl FnOnce() -> bool,
    ) -> Result<u64, String> {
        let body = &piece.body.0;
        if piece.upload_id.is_empty() || piece.upload_id.len() > ID_BYTES {
            return Err(format!("A picture's id is 1 to {ID_BYTES} bytes long."));
        }
        if piece.total_bytes == 0 {
            return Err(NOT_A_PICTURE.to_owned());
        }
        if piece.total_bytes > MOST_BYTES {
            return Err(format!(
                "The picture is too large: at most {} MB is sent.",
                MOST_BYTES / (1024 * 1024)
            ));
        }
        if body.len() as u64 > PICTURE_PIECE_LEN {
            return Err(format!(
                "At most {} MB of a picture is sent at once.",
                PICTURE_PIECE_LEN / (1024 * 1024)
            ));
        }
        let mut unsent = self.unsent();
        // Looked at under the lock `forget` takes once it has ended.
        if !running() {
            return Err("The session has ended, so it takes nothing more.".to_owned());
        }
        let uploads = unsent.entry(session).or_default();
        let mut upload = match uploads.iter().position(|held| held.id == piece.upload_id) {
            Some(at) if uploads[at].total != piece.total_bytes => {
                return Err("Another picture was sent under that id.".to_owned());
            }
            Some(at) => uploads.remove(at),
            None if piece.offset > 0 => {
                return Err(
                    "The host no longer has the start of the picture. Send it again.".to_owned(),
                );
            }
            None => {
                while uploads.len() >= MOST_UNSENT {
                    uploads.remove(0).discard();
                }
                Upload::begin(launch, &piece.upload_id, piece.total_bytes)?
            }
        };
        if piece.offset == upload.received
            && upload.writing.is_some()
            && let Err(why) = upload.add(body)
        {
            upload.discard();
            return Err(why.to_owned());
        }
        let received = upload.received;
        uploads.push(upload);
        Ok(received)
    }

    /// Hands the pictures `ids` of session `session`, all of them whole, to
    /// `send`, which queues the message they go with. Refused, they wait on.
    ///
    /// # Errors
    ///
    /// A sentence when there are too many, one is not here or not whole, or
    /// `send` refuses.
    pub fn send<T>(
        &self,
        session: SessionId,
        ids: &[String],
        send: impl FnOnce(&[Sent]) -> Result<T, String>,
    ) -> Result<T, String> {
        if ids.len() > MOST_IN_A_MESSAGE {
            return Err(format!(
                "Too many pictures: a message carries at most {MOST_IN_A_MESSAGE}."
            ));
        }
        if (1..ids.len()).any(|n| ids[..n].contains(&ids[n])) {
            return Err("A picture is in the message twice.".to_owned());
        }
        let mut unsent = self.unsent();
        let uploads = unsent.entry(session).or_default();
        let mut sent = Vec::with_capacity(ids.len());
        for id in ids {
            let upload = uploads
                .iter()
                .find(|held| held.id == *id && held.writing.is_none())
                .ok_or("The host does not have all of a picture. Send it again.")?;
            let file = upload.path.file_name().unwrap_or_default();
            sent.push(Sent {
                id: id.clone(),
                file: file.to_string_lossy().into_owned(),
            });
        }
        let queued = send(&sent)?;
        uploads.retain(|held| !ids.contains(&held.id));
        Ok(queued)
    }

    /// Session `session` has ended: its folder goes with it, and what waited
    /// is forgotten.
    pub fn forget(&self, session: SessionId) {
        self.unsent().remove(&session);
    }

    fn unsent(&self) -> MutexGuard<'_, HashMap<SessionId, Vec<Upload>>> {
        self.unsent.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Upload {
    /// An empty picture `id` of `total` bytes, in a new file under `launch`.
    fn begin(launch: &Path, id: &str, total: u64) -> Result<Self, String> {
        let folder = folder(launch).ok_or(NOT_WRITTEN)?;
        let mut name = [0_u8; 8];
        fill_random(&mut name);
        let path = folder.join(hex(&name));
        // Opened again to be held: the handle it is made with lets nobody
        // remove the file on Windows, and the session may end meanwhile.
        drop(NativeFiles.create_new(&path).map_err(|_| NOT_WRITTEN)?);
        let writing = (!links::is_link(&path))
            .then(|| OpenOptions::new().write(true).open(&path).ok())
            .flatten()
            .ok_or(NOT_WRITTEN)?;
        Ok(Self {
            id: id.to_owned(),
            writing: Some(writing),
            path,
            head: Vec::new(),
            received: 0,
            total,
        })
    }

    /// Adds `body`, and once the picture is whole gives its file the name of
    /// its format.
    fn add(&mut self, body: &[u8]) -> Result<(), &'static str> {
        let received = self.received + body.len() as u64;
        if received > self.total {
            return Err("More of the picture was sent than its length.");
        }
        let missing = HEAD_CHARS.saturating_sub(self.head.len());
        self.head.extend(body.iter().take(missing));
        let whole = received == self.total;
        let format = Format::of(&self.head);
        if format.is_none() && (whole || self.head.len() == HEAD_CHARS) {
            return Err(NOT_A_PICTURE);
        }
        let file = self.writing.as_mut().ok_or(NOT_WRITTEN)?;
        file.write_all(body).map_err(|_| NOT_WRITTEN)?;
        self.received = received;
        if let Some(format) = format.filter(|_| whole) {
            // Closed before it is renamed.
            self.writing = None;
            let named = self.path.with_extension(format.extension());
            std::fs::rename(&self.path, &named).map_err(|_| NOT_WRITTEN)?;
            self.path = named;
        }
        Ok(())
    }

    fn discard(self) {
        drop(self.writing);
        remove(&self.path);
    }
}

/// The folder of pictures in the launch folder `launch`, made where it is not
/// there, or `None` where it cannot be or is a link.
fn folder(launch: &Path) -> Option<PathBuf> {
    let folder = launch.join(FOLDER);
    match std::fs::create_dir(&folder) {
        Ok(()) => Some(folder),
        Err(_) => is_ours(&folder).then_some(folder),
    }
}

/// Whether `folder` is a folder, and not a link to one.
fn is_ours(folder: &Path) -> bool {
    folder.is_dir() && !links::is_link(folder)
}

/// The paths of `sent`, pictures of the session with the launch folder
/// `launch`, in order.
///
/// # Errors
///
/// A sentence when one is gone.
pub(super) fn paths(launch: &Path, sent: &[Sent]) -> Result<Vec<PathBuf>, String> {
    let folder = launch.join(FOLDER);
    sent.iter()
        .map(|picture| {
            let path = folder.join(&picture.file);
            (is_ours(&folder) && path.is_file() && !links::is_link(&path))
                .then_some(path)
                .ok_or_else(|| "a picture that goes with it is gone".to_owned())
        })
        .collect()
}

/// Removes the pictures `sent` of a message that is not to be typed.
pub(super) fn remove_sent(launch: &Path, sent: &[Sent]) {
    let folder = launch.join(FOLDER);
    if is_ours(&folder) {
        for picture in sent {
            remove(&folder.join(&picture.file));
        }
    }
}

/// Removes every picture in the launch folder `launch` but `kept`: what a
/// host that ended had not sent.
pub(super) fn remove_all_but(launch: &Path, kept: &[Sent]) {
    let folder = launch.join(FOLDER);
    if !is_ours(&folder) {
        return;
    }
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if !kept.iter().any(|picture| name == picture.file.as_str()) {
            remove(&entry.path());
        }
    }
}

/// Removes the file `path`, or the link, and never what a link leads to.
fn remove(path: &Path) {
    if let Err(err) = std::fs::remove_file(path)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        log_line!("floti host: a session's picture could not be removed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::Bytes;

    use super::*;
    use crate::platform::links::{FolderLinks as _, Native};
    use crate::testkit::TestDirs;
    use crate::testkit::pictures::png;

    const SESSION: SessionId = SessionId(5);

    struct World {
        pictures: Pictures,
        launch: PathBuf,
        dirs: TestDirs,
    }

    impl World {
        fn new() -> Self {
            let dirs = TestDirs::new();
            Self {
                pictures: Pictures::default(),
                launch: dirs.folder("a launch"),
                dirs,
            }
        }

        fn piece(&self, id: &str, offset: usize, total: usize, body: &[u8]) -> Result<u64, String> {
            let piece = SessionPictureRequest {
                host_session_id: 5,
                upload_id: id.to_owned(),
                offset: offset as u64,
                total_bytes: total as u64,
                body: Bytes(body.to_vec()),
            };
            self.pictures.take(SESSION, &self.launch, &piece, || true)
        }

        /// Sends the whole picture `id` at once.
        fn whole(&self, id: &str) {
            let picture = png(2, 2);
            self.piece(id, 0, picture.len(), &picture).unwrap();
        }

        fn sent(&self, ids: &[&str]) -> Result<Vec<Sent>, String> {
            let ids: Vec<String> = ids.iter().map(|&id| id.to_owned()).collect();
            self.pictures.send(SESSION, &ids, |sent| Ok(sent.to_vec()))
        }

        fn files(&self) -> Vec<String> {
            let mut files: Vec<String> = std::fs::read_dir(self.launch.join(FOLDER))
                .into_iter()
                .flatten()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            files.sort();
            files
        }
    }

    #[test]
    fn a_picture_is_put_together_from_its_pieces_under_a_name_of_the_hosts() {
        let world = World::new();
        let picture = png(3, 2);
        let len = picture.len() as u64;
        let id = "../../a client's id";
        assert_eq!(world.piece(id, 0, picture.len(), &picture[..10]), Ok(10));
        let begun = world.launch.join(FOLDER).join(&world.files()[0]);
        assert!(NativeFiles.owner_only(&begun).unwrap());
        assert!(world.sent(&[id]).is_err(), "not whole yet");
        // One sent again and one that leaves a gap change nothing.
        for offset in [0, 20] {
            let again = world.piece(id, offset, picture.len(), &picture[..10]);
            assert_eq!(again, Ok(10));
        }
        assert_eq!(world.piece(id, 10, picture.len(), &picture[10..]), Ok(len));
        assert_eq!(world.piece(id, 0, picture.len(), &picture), Ok(len));

        let sent = world.sent(&[id]).unwrap();
        assert_eq!(world.files(), [sent[0].file.clone()]);
        let (name, extension) = sent[0].file.split_once('.').unwrap();
        assert!(name.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(extension, "png");
        let paths = paths(&world.launch, &sent).unwrap();
        assert_eq!(std::fs::read(&paths[0]).unwrap(), picture);
        assert!(NativeFiles.owner_only(&paths[0]).unwrap());
        assert!(world.sent(&[id]).is_err(), "it went with its message");
        remove_sent(&world.launch, &sent);
        assert_eq!(world.files(), [] as [&str; 0]);
        assert!(super::paths(&world.launch, &sent).is_err());
    }

    #[test]
    fn what_is_no_picture_or_not_as_announced_is_refused_and_removed() {
        let world = World::new();
        let picture = png(3, 2);
        let len = picture.len();
        let most = usize::try_from(MOST_BYTES).unwrap();
        let long = "x".repeat(ID_BYTES + 1);
        for (id, offset, total, body, why) in [
            ("html", 0, 20, &b"<svg>not one</svg>  "[..], "not a PNG"),
            ("part", 0, 5000, &[b'x'; 100], "not a PNG"),
            ("none", 0, 0, b"", "not a PNG"),
            ("large", 0, most + 1, &picture, "too large"),
            ("over", 0, len - 1, &picture, "than its length"),
            ("late", 10, len, &picture[10..], "Send it again"),
            ("", 0, len, &picture, "id is"),
            (&long, 0, len, &picture, "id is"),
        ] {
            let refused = world.piece(id, offset, total, body).unwrap_err();
            assert!(refused.contains(why), "{id}: {refused}");
        }
        world.piece("one", 0, len, &picture[..10]).unwrap();
        let refused = world.piece("one", 10, len + 1, &picture[10..]).unwrap_err();
        assert!(refused.contains("Another picture"), "{refused}");
        assert_eq!(world.files().len(), 1, "only the last one's");

        let piece = SessionPictureRequest {
            host_session_id: 5,
            upload_id: "two".to_owned(),
            offset: 0,
            total_bytes: len as u64,
            body: Bytes(picture),
        };
        let ended = world
            .pictures
            .take(SESSION, &world.launch, &piece, || false);
        assert!(ended.unwrap_err().contains("has ended"));
    }

    #[test]
    fn a_message_takes_whole_pictures_once_and_keeps_them_waiting_where_it_is_refused() {
        let world = World::new();
        let ids: Vec<String> = (0..=MOST_IN_A_MESSAGE).map(|n| n.to_string()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        for id in &ids {
            world.whole(id);
        }
        assert!(world.sent(&ids).unwrap_err().contains("at most 10"));
        assert!(world.sent(&["1", "1"]).unwrap_err().contains("twice"));
        assert!(world.sent(&["1", "nine"]).unwrap_err().contains("again"));
        let refused: Result<(), String> = world
            .pictures
            .send(SESSION, &["1".to_owned()], |_| Err("no room".to_owned()));
        assert_eq!(refused, Err("no room".to_owned()));
        let sent = world.sent(&ids[1..]).unwrap();
        let named: Vec<&str> = sent.iter().map(|picture| picture.id.as_str()).collect();
        assert_eq!(named, ids[1..]);
    }

    #[test]
    fn past_the_most_that_wait_the_one_longest_without_a_piece_makes_way() {
        let world = World::new();
        for n in 0..MOST_UNSENT {
            world.whole(&n.to_string());
        }
        // Asked about again, the first is no longer the oldest.
        world.whole("0");
        world.whole("one more");
        assert_eq!(world.files().len(), MOST_UNSENT);
        assert!(world.sent(&["1"]).is_err());
        assert!(world.sent(&["0", "2", "one more"]).is_ok());
    }

    #[test]
    fn the_next_host_keeps_only_what_messages_were_sent_with() {
        let world = World::new();
        for id in ["sent", "whole"] {
            world.whole(id);
        }
        let picture = png(3, 2);
        world
            .piece("begun", 0, picture.len(), &picture[..10])
            .unwrap();
        let sent = world.sent(&["sent"]).unwrap();
        world.pictures.forget(SESSION);
        assert!(world.sent(&["whole"]).is_err());
        remove_all_but(&world.launch, &sent);
        assert_eq!(world.files(), [sent[0].file.clone()]);
    }

    #[test]
    fn a_session_that_ends_during_an_upload_takes_its_folder_with_it() {
        let world = World::new();
        world.piece("begun", 0, 100, &png(3, 2)[..10]).unwrap();
        links::remove_tree(&Native, &world.launch).unwrap();
        assert!(!world.launch.exists());
    }

    #[test]
    fn a_link_where_the_folder_should_be_is_never_followed() {
        let world = World::new();
        let elsewhere = world.dirs.folder("elsewhere");
        std::fs::write(elsewhere.join("theirs.png"), png(1, 1)).unwrap();
        Native
            .link_folder(&elsewhere, &world.launch.join(FOLDER))
            .unwrap();
        let picture = png(3, 2);
        assert!(world.piece("one", 0, picture.len(), &picture).is_err());
        let theirs = [Sent {
            id: "one".to_owned(),
            file: "theirs.png".to_owned(),
        }];
        assert!(paths(&world.launch, &theirs).is_err());
        remove_sent(&world.launch, &theirs);
        remove_all_but(&world.launch, &[]);
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 1);
    }
}
