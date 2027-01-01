//! Takes away what an earlier Floti downloaded for a cleanup that had a model of
//! its own: gigabytes nothing reads any more.

use std::io;
use std::path::Path;

use super::sets::{is_folder, names, remove_empty};
use crate::downloads::{RECORD, RECORD_NEW};

/// Where those files are, in the data folder.
const CLEANUP_FOLDER: &str = "speech-cleanup";

/// Every file Floti ever downloaded into it, and how its hash begins, which the
/// name of a part has. They are not taken from the record there: one that
/// cannot be read would leave them for good.
const DOWNLOADED: [(&str, &str); 6] = [
    ("gemma-4-E2B-it-Q4_0.gguf", "8e30dff3ac4c"),
    ("floti-cleanup-engine-0.1.0-windows-x64.exe", "db838b4ddef4"),
    (
        "floti-cleanup-engine-0.1.0-windows-arm64.exe",
        "c5b730ca87fa",
    ),
    ("floti-cleanup-engine-0.1.0-macos-arm64", "08c2ca6c50d9"),
    ("floti-cleanup-engine-0.1.0-linux-x64", "aa14cc297740"),
    ("floti-cleanup-engine-0.1.0-linux-arm64", "aa25266316e4"),
];

/// What the cleanup's engine wrote by itself, in that folder.
const READ_FOLDER: &str = "read";

/// Deletes them by their names, and each folder where nothing else is in it.
/// Only files themselves go, and a folder that is a link is left alone.
pub fn remove(data: &Path) -> io::Result<()> {
    let folder = data.join(CLEANUP_FOLDER);
    if !is_folder(&folder) {
        return Ok(());
    }
    let read = folder.join(READ_FOLDER);
    if is_folder(&read) {
        for name in names(&read)?.iter().filter(|name| is_the_engines(name)) {
            remove_file(&read.join(name))?;
        }
        remove_empty(&read)?;
    }
    for (name, hash) in DOWNLOADED {
        remove_file(&folder.join(name))?;
        remove_file(&folder.join(format!("{name}.{hash}.part")))?;
    }
    remove_file(&folder.join(RECORD_NEW))?;
    remove_file(&folder.join(RECORD))?;
    remove_empty(&folder)
}

/// Deletes the file at `path`, where there is one.
fn remove_file(path: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(path).is_ok_and(|found| found.is_file()) {
        crate::downloads::remove(path)?;
    }
    Ok(())
}

/// Whether the engine, of which there was one version, wrote files of this name.
fn is_the_engines(name: &str) -> bool {
    let is_hash = |hash: &str| {
        hash.len() == 16 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    };
    name == "being-written.part" || name.strip_suffix("-0.1.0.read").is_some_and(is_hash)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testkit::{TestDirs, link_folder};

    const MODEL: &str = DOWNLOADED[0].0;

    /// What a Floti with that cleanup had on the disk.
    fn fill(folder: &Path) {
        let read = folder.join(READ_FOLDER);
        fs::create_dir_all(&read).unwrap();
        for (name, hash) in DOWNLOADED {
            fs::write(folder.join(name), "x").unwrap();
            fs::write(folder.join(format!("{name}.{hash}.part")), "x").unwrap();
        }
        fs::write(folder.join(RECORD), "{}").unwrap();
        fs::write(read.join("0123456789abcdef-0.1.0.read"), "x").unwrap();
        fs::write(read.join("being-written.part"), "x").unwrap();
    }

    #[test]
    fn all_of_it_goes_and_its_folder_with_it() {
        let dirs = TestDirs::new();
        remove(&dirs.data).expect("there is none");
        let folder = dirs.data.join(CLEANUP_FOLDER);
        for record in [r#"{"a name":"aa"}"#, "not to be read"] {
            fill(&folder);
            fs::write(folder.join(RECORD), record).unwrap();
            remove(&dirs.data).unwrap();
            assert!(!folder.exists(), "{record}");
        }
        assert!(dirs.data.exists());
    }

    #[test]
    fn what_somebody_else_put_there_stays_with_the_folder_it_is_in() {
        let dirs = TestDirs::new();
        let folder = dirs.data.join(CLEANUP_FOLDER);
        fill(&folder);
        // Whatever the record says of it.
        fs::write(folder.join(RECORD), r#"{"another.gguf":"aa"}"#).unwrap();
        let read = folder.join(READ_FOLDER);
        let theirs = [
            folder.join("another.gguf"),
            read.join("notes.read"),
            read.join("0123456789abcdef-notes.read"),
            read.join("ABCDEF0123456789-0.1.0.read"),
        ];
        for file in &theirs {
            fs::write(file, "theirs").unwrap();
        }
        // A folder is no file of ours, whatever it is called.
        let named_alike = read.join("fedcba9876543210-0.1.0.read");
        fs::create_dir(&named_alike).unwrap();
        remove(&dirs.data).unwrap();
        for file in &theirs {
            assert_eq!(fs::read(file).unwrap(), b"theirs");
        }
        assert!(named_alike.exists());
        assert!(!folder.join(MODEL).exists());
        assert!(!read.join("being-written.part").exists());
    }

    #[test]
    fn a_link_is_never_followed() {
        let dirs = TestDirs::new();
        let elsewhere = dirs.folder("elsewhere");
        fill(&elsewhere);
        let folder = dirs.data.join(CLEANUP_FOLDER);
        link_folder(&elsewhere, &folder);
        remove(&dirs.data).unwrap();
        assert!(elsewhere.join(MODEL).exists());

        // Nor one to where the engine wrote.
        let (data, read) = (dirs.folder("other data"), elsewhere.join(READ_FOLDER));
        let folder = data.join(CLEANUP_FOLDER);
        fs::create_dir(&folder).unwrap();
        link_folder(&read, &folder.join(READ_FOLDER));
        remove(&data).unwrap();
        assert!(read.join("being-written.part").exists());
    }
}
