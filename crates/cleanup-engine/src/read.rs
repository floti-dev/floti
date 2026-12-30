//! The beginnings of prompts the model has read, on the disk: reading one
//! takes seconds, and finding it there does not. No text to go on with is
//! among them.

use std::fs;
use std::path::{Path, PathBuf};

/// What such a file ends with. It is of use to this version of the program
/// alone, whose name is in it too.
const ENDS: &str = concat!("-", env!("CARGO_PKG_VERSION"), ".read");

pub struct Read(PathBuf);

impl Read {
    pub fn new(folder: PathBuf) -> Self {
        Self(folder)
    }

    /// Where this beginning is, if it is there. Whether it is the same one is
    /// for the reader to see.
    pub fn file(&self, begins: &str) -> PathBuf {
        self.0.join(name(begins))
    }

    /// Has `save` write the file of this beginning, unless it is there, and
    /// deletes those that are neither its nor of `others`.
    pub fn keep<'a>(
        &self,
        begins: &'a str,
        others: impl Iterator<Item = &'a str>,
        save: impl FnOnce(&Path) -> bool,
    ) {
        let file = self.file(begins);
        if file.exists() {
            return;
        }
        let part = self.0.join("being-written.part");
        let is_there =
            fs::create_dir_all(&self.0).is_ok() && save(&part) && fs::rename(&part, &file).is_ok();
        if !is_there {
            let _ = fs::remove_file(&part);
            return;
        }
        let wanted: Vec<String> = others.chain([begins]).map(name).collect();
        for found in fs::read_dir(&self.0).into_iter().flatten().flatten() {
            let found = found.file_name();
            let Some(found) = found.to_str().filter(|found| found.ends_with(".read")) else {
                continue;
            };
            if !wanted.iter().any(|wanted| wanted == found) {
                let _ = fs::remove_file(self.0.join(found));
            }
        }
    }
}

/// FNV-1a: it tells beginnings apart, no more.
fn name(begins: &str) -> String {
    let hash = begins
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}{ENDS}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_beginning_is_written_once_and_those_nobody_uses_go() {
        let place = std::env::temp_dir().join(format!("floti read {}", std::process::id()));
        let read = Read::new(place.clone());
        let write = |text: &'static str| move |file: &Path| fs::write(file, text).is_ok();
        read.keep("one", [].into_iter(), write("1"));
        read.keep("one", [].into_iter(), |_| unreachable!("it is there"));
        read.keep("two", ["one"].into_iter(), write("2"));
        assert_eq!(fs::read(read.file("one")).unwrap(), b"1");
        fs::write(place.join("somebody else's"), "").unwrap();
        read.keep("three", ["two"].into_iter(), write("3"));
        assert!(!read.file("one").exists());
        assert!(read.file("two").exists());
        // One that cannot be written leaves nothing, and takes nothing away.
        read.keep("four", [].into_iter(), |file| fs::write(file, "").is_err());
        assert_eq!(fs::read_dir(&place).unwrap().count(), 3);
        fs::remove_dir_all(&place).unwrap();
    }
}
