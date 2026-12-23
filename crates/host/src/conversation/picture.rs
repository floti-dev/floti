//! A picture's bytes, read from where its agent's record has them.
//!
//! What is read is what the record told ([`PictureAt`]); nothing a client
//! sends reaches a path. Every read checks again that the bytes are a PNG,
//! JPEG, GIF or WebP picture of at most [`MOST_BYTES`]: a record is written
//! by an agent, and a file it names may have become anything since.
//!
//! A file is opened once, from the path its links lead to, and checked and
//! read through that handle. Only a regular file is opened, and never one that
//! holds an agent's credential. Nor is one on another computer, by its own path
//! or by a link's: Windows would sign in there, wherever a record says.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Component, Path, PathBuf, Prefix};

use floti_protocol::Bytes;
use floti_protocol::channels::sessions::{PICTURE_PIECE_LEN, PicturePiece};

use super::encoding_of;
use crate::agent::codex::lines;
use crate::agent::config_listing::is_credential;
use crate::agent::live::{LineAt, parse_line};
use crate::agent::pictures::{Format, PictureAt, decoded};

/// The largest picture shown.
pub const MOST_BYTES: u64 = 10 * 1024 * 1024;

const GONE: &str = "The picture is no longer there.";
const TOO_LARGE: &str = "The picture is larger than 10 MB, the most Floti shows.";
const NO_PICTURE: &str = "The file is not a PNG, JPEG, GIF or WebP picture.";
const ELSEWHERE: &str = "The picture is on another computer, where Floti does not open files.";
const UNREADABLE: &str = "The picture could not be read.";

/// The picture `at` in the record `record`, from `offset` on: at most
/// [`PICTURE_PIECE_LEN`] bytes of it. A file among `credentials` is refused
/// unopened.
///
/// # Errors
///
/// A sentence for the user when it is gone, too large, no picture or cannot
/// be read.
pub fn piece(
    record: &Path,
    at: &PictureAt,
    offset: u64,
    credentials: &[PathBuf],
) -> Result<PicturePiece, String> {
    let told = match at {
        PictureAt::Recorded { line, pointer } => recorded(record, *line, pointer, offset),
        PictureAt::File(path) => file(path, offset, credentials),
    };
    told.map_err(str::to_owned)
}

fn recorded(
    record: &Path,
    line: LineAt,
    pointer: &str,
    offset: u64,
) -> Result<PicturePiece, &'static str> {
    let mut found = None;
    lines::for_each_line_from(record, encoding_of(record), line, |at, text| {
        if at.number < line.number {
            return ControlFlow::Continue(());
        }
        if at.number == line.number {
            found = parse_line(text);
        }
        ControlFlow::Break(())
    })
    .map_err(|_| UNREADABLE)?;
    let text = found
        .as_ref()
        .and_then(|line| line.pointer(pointer)?.as_str());
    let whole = decoded(text.ok_or(GONE)?, MOST_BYTES)
        .map_err(|()| NO_PICTURE)?
        .ok_or(TOO_LARGE)?;
    let format = Format::of(&whole).ok_or(NO_PICTURE)?;
    let from = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(whole.len());
    let to = whole.len().min(from + PICTURE_PIECE_LEN as usize);
    Ok(PicturePiece {
        media_type: format.media_type().to_owned(),
        total_bytes: whole.len() as u64,
        body: Bytes(whole[from..to].to_vec()),
    })
}

fn file(path: &Path, offset: u64, credentials: &[PathBuf]) -> Result<PicturePiece, &'static str> {
    // Finding where links lead opens what is at the end of them.
    if !stays_here(path, &|at| std::fs::read_link(at).ok(), MOST_LINKS) {
        return Err(ELSEWHERE);
    }
    let real = std::fs::canonicalize(path).map_err(|_| GONE)?;
    let held = |credential: &PathBuf| {
        std::fs::canonicalize(credential)
            .is_ok_and(|credential| is_credential(&[credential], &real))
    };
    if !on_a_disk(&real) {
        return Err(ELSEWHERE);
    }
    if is_credential(credentials, path)
        || is_credential(credentials, &real)
        || credentials.iter().any(held)
    {
        return Err(UNREADABLE);
    }
    // Opening a pipe can wait for ever, so it is told apart before too.
    let regular = |meta: std::io::Result<std::fs::Metadata>| match meta {
        Ok(meta) if meta.is_file() => Ok(meta.len()),
        Ok(_) => Err(NO_PICTURE),
        Err(_) => Err(UNREADABLE),
    };
    regular(std::fs::metadata(&real))?;
    let mut opened = File::open(&real).map_err(|_| UNREADABLE)?;
    let total_bytes = regular(opened.metadata())?;
    let mut head = Vec::new();
    (&mut opened)
        .take(16)
        .read_to_end(&mut head)
        .map_err(|_| UNREADABLE)?;
    let format = Format::of(&head).ok_or(NO_PICTURE)?;
    if total_bytes > MOST_BYTES {
        return Err(TOO_LARGE);
    }
    let mut body = Vec::new();
    if offset < total_bytes {
        opened
            .seek(SeekFrom::Start(offset))
            .map_err(|_| UNREADABLE)?;
        opened
            .take(PICTURE_PIECE_LEN.min(total_bytes - offset))
            .read_to_end(&mut body)
            .map_err(|_| UNREADABLE)?;
    }
    Ok(PicturePiece {
        media_type: format.media_type().to_owned(),
        total_bytes,
        body: Bytes(body),
    })
}

/// The most links followed to one file.
const MOST_LINKS: usize = 40;

/// Whether `path`, and what each link on its way leads to, is on a disk of
/// this computer. `link_at` answers where the link at a path leads, and nothing
/// past a link is asked about before where it leads is known.
fn stays_here(path: &Path, link_at: &impl Fn(&Path) -> Option<PathBuf>, most_links: usize) -> bool {
    if most_links == 0 || !on_a_disk(path) {
        return false;
    }
    let mut at = PathBuf::new();
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        at.push(part);
        if matches!(part, Component::Normal(_))
            && let Some(target) = link_at(&at)
        {
            at.pop();
            let led = at.join(target).join(parts.as_path());
            return stays_here(&led, link_at, most_links - 1);
        }
    }
    true
}

/// Whether `path` is on a disk, and not on a share, a device or a pipe, which
/// Windows gives paths too.
fn on_a_disk(path: &Path) -> bool {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        Some(Component::RootDir) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::links::FolderLinks as _;
    use crate::testkit::{TestDirs, pictures};

    const NOWHERE: &str = "no record";

    fn read(path: &Path, offset: u64, credentials: &[PathBuf]) -> Result<PicturePiece, String> {
        let at = PictureAt::File(path.to_path_buf());
        piece(Path::new(NOWHERE), &at, offset, credentials)
    }

    #[test]
    fn a_named_file_is_read_in_pieces_by_its_content() {
        let dirs = TestDirs::new();
        let path = dirs.folder("a b").join("shot.jpg");
        // A PNG by content, whatever its name says, and longer than a piece.
        let mut whole = pictures::png(4, 4);
        whole.resize(PICTURE_PIECE_LEN as usize + 5, 7);
        std::fs::write(&path, &whole).unwrap();
        let first = read(&path, 0, &[]).unwrap();
        assert_eq!(first.media_type, "image/png");
        assert_eq!(first.total_bytes, whole.len() as u64);
        let rest = read(&path, first.body.len() as u64, &[]).unwrap();
        assert_eq!([first.body.0, rest.body.0].concat(), whole);
        for past in [whole.len() as u64, u64::MAX] {
            assert_eq!(read(&path, past, &[]).unwrap().body.len(), 0);
        }
    }

    #[test]
    fn a_file_that_is_no_picture_or_too_large_or_gone_is_refused() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("files");
        let refused = |name: &str, content: &[u8]| {
            let path = folder.join(name);
            std::fs::write(&path, content).unwrap();
            read(&path, 0, &[]).unwrap_err()
        };
        assert_eq!(refused("a.png", b"<svg/>"), NO_PICTURE);
        assert_eq!(refused("b.png", b""), NO_PICTURE);
        let large = folder.join("c.png");
        std::fs::write(&large, pictures::png(1, 1)).unwrap();
        File::options()
            .write(true)
            .open(&large)
            .unwrap()
            .set_len(MOST_BYTES + 1)
            .unwrap();
        assert_eq!(read(&large, 0, &[]).unwrap_err(), TOO_LARGE);
        assert_eq!(read(&folder.join("d.png"), 0, &[]).unwrap_err(), GONE);
        let named_like_one = folder.join("e.png");
        std::fs::create_dir(&named_like_one).unwrap();
        assert_eq!(read(&named_like_one, 0, &[]).unwrap_err(), NO_PICTURE);
    }

    #[test]
    fn a_credential_file_is_refused_by_its_path_and_through_a_link() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("agent");
        let secret = folder.join("auth.json");
        // Even one that would pass for a picture.
        std::fs::write(&secret, pictures::png(1, 1)).unwrap();
        assert!(read(&secret, 0, &[]).is_ok());
        let link = dirs.root().join("linked");
        crate::platform::links::Native
            .link_folder(&folder, &link)
            .unwrap();
        for path in [secret.clone(), link.join("auth.json")] {
            assert_eq!(
                read(&path, 0, std::slice::from_ref(&secret)).unwrap_err(),
                UNREADABLE
            );
        }
    }

    #[test]
    fn only_a_path_on_a_disk_of_this_computer_is_opened() {
        let dirs = TestDirs::new();
        assert!(on_a_disk(dirs.root()));
        assert!(!on_a_disk(Path::new("shots/a.png")));
        if std::path::MAIN_SEPARATOR == '\\' {
            for elsewhere in [
                r"\\server\share\a.png",
                "//server/share/a.png",
                r"\\?\UNC\server\share\a.png",
                r"\\.\pipe\a.png",
                r"\\server\pipe\a.png",
                r"\\?\GLOBALROOT\a.png",
            ] {
                assert_eq!(
                    read(Path::new(elsewhere), 0, &[]).unwrap_err(),
                    ELSEWHERE,
                    "{elsewhere}"
                );
            }
        }
    }

    #[test]
    fn a_link_that_leads_to_another_computer_is_not_followed() {
        let dirs = TestDirs::new();
        let (near, far) = (dirs.root().join("near"), dirs.root().join("far"));
        let asked = std::cell::RefCell::new(Vec::new());
        let link_at = |at: &Path| {
            asked.borrow_mut().push(at.to_path_buf());
            match at {
                at if at == near => Some(PathBuf::from("far")),
                // A path that is on no disk, on every OS.
                at if at == far => Some(PathBuf::from(if std::path::MAIN_SEPARATOR == '\\' {
                    r"\\server\share"
                } else {
                    "elsewhere"
                })),
                _ => None,
            }
        };
        let here = |path: &Path| stays_here(path, &link_at, MOST_LINKS);
        assert!(here(&dirs.root().join("a.png")));
        let on_windows = std::path::MAIN_SEPARATOR == '\\';
        assert_eq!(here(&near.join("folder").join("a.png")), !on_windows);
        assert!(!asked.borrow().contains(&near.join("folder")));
        assert!(!asked.borrow().iter().any(|at| on_windows && !on_a_disk(at)));
        // Links that lead round in a ring end.
        let ring = |at: &Path| (at == near).then(|| near.clone());
        assert!(!stays_here(&near, &ring, MOST_LINKS));
    }
}
