//! A folder of its own for each set of pieces, beside those a Floti before put
//! straight into `speech/`. Files of two sets may have the same names, and the
//! one in use stays as it is until the other is whole.

use std::io;
use std::path::{Path, PathBuf};

use super::packed;
use super::pieces::Piece;
use crate::downloads::Files;
use crate::sha256::hex_digest;

/// What these files are of, for the log.
pub const OF: &str = "voice typing";

const PREFIX: &str = "files-";

/// Tells a set of pieces from every other.
pub fn id(pieces: &[Piece]) -> String {
    let hashes: Vec<&str> = pieces.iter().map(|piece| piece.sha256.as_str()).collect();
    hex_digest(hashes.join(" ").as_bytes())[..12].to_owned()
}

/// Whether [`id`] gives such a one.
pub fn is_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Where these pieces are, in `speech`.
pub fn folder(speech: &Path, pieces: &[Piece]) -> PathBuf {
    speech.join(format!("{PREFIX}{}", id(pieces)))
}

/// Deletes every set in `speech` but the one in `keep`: what Floti put there by
/// its names, and the folder where nothing else is in it. No engine may run on
/// one of them.
pub fn remove_others(speech: &Path, keep: Option<&Path>) -> io::Result<()> {
    let mut removed = Ok(());
    for name in names(speech)? {
        let folder = speech.join(&name);
        let is_set = name.strip_prefix(PREFIX).is_some_and(is_id) && is_folder(&folder);
        if is_set && Some(folder.as_path()) != keep {
            removed = removed.and(remove(&folder));
        }
    }
    removed
}

fn remove(folder: &Path) -> io::Result<()> {
    packed::remove(packed::all(folder)?)?;
    // The record there names the rest.
    Files::new(folder.to_path_buf(), OF).remove(&[])?;
    remove_empty(folder)
}

/// Whether it is a folder itself, and not a link to one.
pub fn is_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

pub fn remove_empty(folder: &Path) -> io::Result<()> {
    if std::fs::read_dir(folder)?.next().is_none() {
        std::fs::remove_dir(folder)?;
    }
    Ok(())
}

/// What is in `folder`, or nothing where there is none.
pub fn names(folder: &Path) -> io::Result<Vec<String>> {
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

    use super::*;
    use crate::downloads::RECORD;
    use crate::testkit::{TestDirs, link_folder};

    #[test]
    fn other_sets_go_by_their_names_and_nothing_else_does() {
        let dirs = TestDirs::new();
        let speech = dirs.folder("speech");
        let fill = |folder: &Path| {
            fs::create_dir_all(folder.join("packed-0123456789ab-1")).unwrap();
            fs::write(folder.join("model"), "x").unwrap();
            fs::write(folder.join(RECORD), r#"{"model":"aa"}"#).unwrap();
        };
        let [keep, old, shared] = [
            "files-aaaaaaaaaaaa",
            "files-bbbbbbbbbbbb",
            "files-cccccccccccc",
        ]
        .map(|name| speech.join(name));
        let theirs = speech.join("files-holiday");
        for folder in [&keep, &old, &shared, &theirs] {
            fill(folder);
        }
        fs::write(shared.join("notes"), "theirs").unwrap();
        let elsewhere = dirs.folder("elsewhere");
        fill(&elsewhere);
        link_folder(&elsewhere, &speech.join("files-dddddddddddd"));

        remove_others(&speech, Some(&keep)).unwrap();
        assert!(!old.exists());
        assert_eq!(names(&shared).unwrap(), ["notes"]);
        for folder in [&keep, &theirs, &elsewhere] {
            assert!(folder.join("model").exists(), "{}", folder.display());
        }
        remove_others(&dirs.data.join("none"), None).expect("there is nothing");
    }
}
