//! The folders with the models laid out for this computer, which the engine
//! writes (`pack`) and maps while it runs.
//!
//! Each has a name of its own, `packed-<what it is made of>-<number>`, as the
//! engine writes only where nothing is, and removes none: one that runs may
//! have it mapped. It gives a folder that name once it is whole. Before that it
//! is `<name>.<its own>.new`, which stays where the engine was ended.

use std::io;
use std::path::{Path, PathBuf};

use super::pieces::Piece;
use crate::platform::{held_files, links};
use crate::sha256::hex_digest;

/// Those of one set of pieces, in the folder the pieces are in.
#[derive(Clone)]
pub struct Packed {
    folder: PathBuf,
    /// Tells this set of pieces from every other.
    of: String,
}

/// What a name says.
#[derive(Debug, PartialEq, Eq)]
struct Named<'a> {
    of: &'a str,
    number: u32,
    is_whole: bool,
}

/// `name` read, or `None` for one this never gives.
fn named(name: &str) -> Option<Named<'_>> {
    let (of, rest) = name.strip_prefix("packed-")?.split_once('-')?;
    let is_hash = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    let (number, rest) = rest
        .split_once('.')
        .map_or((rest, None), |(number, rest)| (number, Some(rest)));
    let is_unfinished = |rest: &str| {
        let own = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'.';
        rest == "new" || rest.ends_with(".new") && rest.bytes().all(own)
    };
    let is_ours = of.len() == 12
        && of.bytes().all(is_hash)
        && number.bytes().all(|b| b.is_ascii_digit())
        && rest.is_none_or(is_unfinished);
    let number = number.parse().ok().filter(|_| is_ours)?;
    Some(Named {
        of,
        number,
        is_whole: rest.is_none(),
    })
}

impl Packed {
    pub fn new(folder: &Path, pieces: &[Piece]) -> Self {
        let hashes: Vec<&str> = pieces.iter().map(|piece| piece.sha256.as_str()).collect();
        let hash = hex_digest(hashes.join(" ").as_bytes());
        Self {
            folder: folder.to_path_buf(),
            of: hash[..12].to_owned(),
        }
    }

    fn numbered(&self, number: u32) -> PathBuf {
        self.folder.join(format!("packed-{}-{number}", self.of))
    }

    /// The newest that is whole. Whether it fits is the engine's to say.
    pub fn newest(&self) -> Option<PathBuf> {
        // A link is none of ours, whatever it is called.
        let is_folder =
            |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|found| found.is_dir());
        names(&self.folder)
            .ok()?
            .iter()
            .filter_map(|name| named(name))
            .filter(|named| named.is_whole && named.of == self.of)
            .filter(|named| is_folder(&self.numbered(named.number)))
            .map(|named| named.number)
            .max()
            .map(|number| self.numbered(number))
    }

    /// A name that nothing in the folder has or had before it was whole.
    pub fn another(&self) -> io::Result<PathBuf> {
        let names = names(&self.folder)?;
        let numbers = names.iter().filter_map(|name| named(name));
        let last = numbers.map(|named| named.number).max();
        Ok(self.numbered(last.map_or(1, |last| last.saturating_add(1))))
    }

    /// Every other one than [`Self::newest`], finished or not.
    pub fn old(&self) -> io::Result<Vec<PathBuf>> {
        let newest = self.newest();
        let mut all = all(&self.folder)?;
        all.retain(|path| Some(path) != newest.as_ref());
        Ok(all)
    }

    /// Has `pack` write one under a new name, and answers once it has exited.
    /// One that is ended leaves what it wrote, more than a gigabyte, which goes
    /// then, or before the next where the host ended too.
    pub fn make(&self, pack: impl FnOnce(PathBuf) -> Result<(), String>) -> Result<(), String> {
        self.remove_unfinished();
        let made = self.another().map_err(|err| err.to_string()).and_then(pack);
        if made.is_err() {
            self.remove_unfinished();
        }
        made
    }

    /// Removes what was never finished, which no engine is ever given. No
    /// `pack` may run.
    fn remove_unfinished(&self) {
        let removed = self.try_remove_unfinished();
        if let Err(err) = removed {
            log_line!("floti host: half a laid out speech model could not be deleted: {err}");
        }
    }

    fn try_remove_unfinished(&self) -> io::Result<()> {
        let names = names(&self.folder)?;
        let unfinished = names
            .iter()
            .filter(|name| named(name).is_some_and(|named| !named.is_whole));
        remove(unfinished.map(|name| self.folder.join(name)))
    }
}

/// Every one in `folder`, of whatever pieces.
pub fn all(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let names = names(folder)?;
    let ours = names.iter().filter(|name| named(name).is_some());
    Ok(ours.map(|name| folder.join(name)).collect())
}

/// Removes these, each as far as it can be. A link is unlinked and not
/// followed.
pub fn remove(folders: impl IntoIterator<Item = PathBuf>) -> io::Result<()> {
    let mut removed = Ok(());
    for folder in folders {
        let gone = held_files::remove_tree(&links::Native, &folder).map_err(io::Error::other);
        removed = removed.and(gone);
    }
    removed
}

fn names(folder: &Path) -> io::Result<Vec<String>> {
    let entries = match std::fs::read_dir(folder) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let names = entries.map(|entry| Ok(entry?.file_name().into_string().ok()));
    names.filter_map(Result::transpose).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use url::Url;

    use super::*;
    use crate::testkit::{TestDirs, link_folder};

    fn piece(sha256: &str) -> Piece {
        Piece {
            name: "model".into(),
            url: Url::parse("https://example.com/model").unwrap(),
            bytes: 1,
            sha256: sha256.into(),
            program: false,
        }
    }

    #[test]
    fn only_names_it_gives_are_its_own() {
        let whole = named("packed-0123456789ab-12").unwrap();
        assert_eq!(
            (whole.of, whole.number, whole.is_whole),
            ("0123456789ab", 12, true)
        );
        for unfinished in [
            "packed-0123456789ab-3.new",
            "packed-0123456789ab-3.77.a-1.new",
        ] {
            let named = named(unfinished).unwrap();
            assert_eq!((named.number, named.is_whole), (3, false), "{unfinished}");
        }
        for other in [
            "packed-0123456789ab",
            "packed-0123456789ab-",
            "packed-0123456789ab-+1",
            "packed-0123456789ab-1 copy",
            "packed-0123456789ab-1.old",
            "packed-0123456789ab-1.brandnew",
            "packed-0123456789ab-1.my notes.new",
            "packed-0123456789AB-1",
            "packed-holiday-1",
            "my packed-0123456789ab-1",
        ] {
            assert_eq!(named(other), None, "{other}");
        }
    }

    #[test]
    fn each_is_new_and_the_newest_whole_one_of_its_pieces_is_used() {
        let dirs = TestDirs::new();
        let folder = dirs.folder("speech");
        let (ours, other) = (
            Packed::new(&folder, &[piece("aa")]),
            Packed::new(&folder, &[piece("bb")]),
        );
        assert_eq!(ours.newest(), None);
        let first = ours.another().unwrap();
        fs::create_dir(&first).unwrap();
        assert_eq!(ours.newest(), Some(first.clone()));
        assert_eq!(other.newest(), None);

        let second = ours.another().unwrap();
        fs::create_dir(&second).unwrap();
        // One that was ended keeps its number from the next.
        let mut ended = ours.another().unwrap().into_os_string();
        ended.push(".77.new");
        let ended = PathBuf::from(ended);
        fs::create_dir(&ended).unwrap();
        let fourth = ours.another().unwrap();
        assert!(fourth.to_str().unwrap().ends_with("-4"), "{fourth:?}");
        assert_eq!(ours.newest(), Some(second.clone()));

        // A link is not used, and goes without what it leads to.
        let theirs = dirs.folder("theirs");
        fs::write(theirs.join("a letter"), "dear").unwrap();
        link_folder(&theirs, &fourth);
        assert_eq!(ours.newest(), Some(second.clone()));

        // One that is ended too takes with it what it and the last one left.
        let made = ours.make(|folder| {
            assert!(!ended.exists() && first.exists());
            let mut unfinished = folder.into_os_string();
            unfinished.push(".78-0.new");
            fs::create_dir(unfinished).unwrap();
            Err("it was ended".to_owned())
        });
        assert_eq!(made, Err("it was ended".to_owned()));
        assert!(
            names(&folder)
                .unwrap()
                .iter()
                .all(|name| !name.ends_with(".new"))
        );
        fs::write(folder.join("pieces.json"), "{}").unwrap();
        remove(ours.old().unwrap()).unwrap();
        assert_eq!(all(&folder).unwrap(), [second]);
        assert!(folder.join("pieces.json").exists());
        assert!(theirs.join("a letter").exists());
    }
}
