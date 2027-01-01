//! Takes away what an earlier Floti downloaded for a cleanup that had a model of
//! its own: gigabytes nothing reads any more.

use std::io;
use std::path::Path;

use crate::downloads::Files;

/// Where those files are, in the data folder.
const CLEANUP_FOLDER: &str = "speech-cleanup";

/// What the cleanup's engine wrote by itself, in that folder.
const READ_FOLDER: &str = "read";

/// Deletes them by their names, and each folder where nothing else is in it. A
/// folder that is a link is left alone, and a link in the place of a file is
/// unlinked.
pub fn remove(data: &Path) -> io::Result<()> {
    let folder = data.join(CLEANUP_FOLDER);
    if !is_folder(&folder) {
        return Ok(());
    }
    let read = folder.join(READ_FOLDER);
    if is_folder(&read) {
        for file in std::fs::read_dir(&read)? {
            let file = file?;
            if file.file_name().to_str().is_some_and(is_the_engines) {
                crate::downloads::remove(&file.path())?;
            }
        }
        remove_empty(&read)?;
    }
    // The record there names the rest.
    Files::new(folder.clone(), "the cleanup").remove(&[])?;
    remove_empty(&folder)
}

/// Whether it is a folder itself, and not a link to one.
fn is_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

/// Whether the engine wrote files of this name.
fn is_the_engines(name: &str) -> bool {
    let hash = name.strip_suffix(".read").and_then(|name| name.get(..17));
    let is_hash = |hash: &str| {
        hash.strip_suffix('-')
            .is_some_and(|hash| u64::from_str_radix(hash, 16).is_ok())
    };
    name == "being-written.part" || hash.is_some_and(is_hash)
}

fn remove_empty(folder: &Path) -> io::Result<()> {
    if std::fs::read_dir(folder)?.next().is_none() {
        std::fs::remove_dir(folder)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::downloads::RECORD;
    use crate::testkit::{TestDirs, link_folder};

    /// What a Floti with that cleanup had on the disk.
    fn fill(folder: &Path) {
        let read = folder.join(READ_FOLDER);
        fs::create_dir_all(&read).unwrap();
        let record = r#"{"engine-0.1.0":"aa","the-model.gguf":"bb","the-model.gguf.cc.part":"cc"}"#;
        fs::write(folder.join(RECORD), record).unwrap();
        for file in ["engine-0.1.0", "the-model.gguf", "the-model.gguf.cc.part"] {
            fs::write(folder.join(file), "x").unwrap();
        }
        fs::write(read.join("0123456789abcdef-77.read"), "x").unwrap();
        fs::write(read.join("being-written.part"), "x").unwrap();
    }

    #[test]
    fn all_of_it_goes_and_its_folder_with_it() {
        let dirs = TestDirs::new();
        remove(&dirs.data).expect("there is none");
        let folder = dirs.data.join(CLEANUP_FOLDER);
        fill(&folder);
        remove(&dirs.data).unwrap();
        assert!(!folder.exists());
        assert!(dirs.data.exists());
    }

    #[test]
    fn what_somebody_else_put_there_stays_with_the_folder_it_is_in() {
        let dirs = TestDirs::new();
        let folder = dirs.data.join(CLEANUP_FOLDER);
        fill(&folder);
        let theirs = [
            folder.join("another.gguf"),
            folder.join(READ_FOLDER).join("notes.read"),
        ];
        for file in &theirs {
            fs::write(file, "theirs").unwrap();
        }
        remove(&dirs.data).unwrap();
        for file in &theirs {
            assert_eq!(fs::read(file).unwrap(), b"theirs");
        }
        assert!(!folder.join("the-model.gguf").exists());
        assert!(!folder.join(READ_FOLDER).join("being-written.part").exists());
    }

    #[test]
    fn a_link_is_never_followed() {
        let dirs = TestDirs::new();
        let elsewhere = dirs.folder("elsewhere");
        fill(&elsewhere);
        let folder = dirs.data.join(CLEANUP_FOLDER);
        link_folder(&elsewhere, &folder);
        remove(&dirs.data).unwrap();
        assert!(elsewhere.join("the-model.gguf").exists());

        // Nor one to where the engine wrote.
        let (data, read) = (dirs.folder("other data"), elsewhere.join(READ_FOLDER));
        let folder = data.join(CLEANUP_FOLDER);
        fs::create_dir(&folder).unwrap();
        link_folder(&read, &folder.join(READ_FOLDER));
        remove(&data).unwrap();
        assert!(read.join("being-written.part").exists());
    }
}
