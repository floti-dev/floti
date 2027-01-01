//! The models' weights as this processor multiplies them, which `pack` writes
//! into a folder of their own, and the key beside them that says for what.
//!
//! Such files are mapped and used as they are, where the runtime would else lay
//! them out itself at each start, in memory of its own. But it does not look
//! whether they are for it: with those of another processor or another version
//! of the runtime it writes nonsense or ends. So they are used only while the
//! key is what this program would write now.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

/// The file the key is in.
const KEY: &str = "made-for";

/// Changes when what `pack` writes does.
const FORM: u32 = 1;

/// Files larger than this are not read again at each start, as long as their
/// size and time are what they were.
const LARGE: u64 = 16 * 1024 * 1024;

/// What weights are laid out for.
pub struct For<'a> {
    pub runtime: &'a str,
    pub processor: &'a str,
}

/// Has `make` write into a new folder, and puts the key and `folder`'s name on
/// it once all is on the disk. `sources` are the files of `model` it is made of.
///
/// # Errors
///
/// When one of them cannot be read or the folder not written, or when there is
/// one of that name which this did not write.
pub fn write(
    made_for: &For,
    model: &Path,
    sources: &[String],
    folder: &Path,
    make: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    // It is replaced whole, so it must not be somebody's, or the model's own.
    let is_empty =
        |folder: &Path| fs::read_dir(folder).is_ok_and(|mut files| files.next().is_none());
    if folder.exists() && !folder.join(KEY).is_file() && !is_empty(folder) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "the folder has other files in it",
        ));
    }
    let mut named = folder
        .file_name()
        .ok_or(io::ErrorKind::InvalidInput)?
        .to_owned();
    named.push(".new");
    let unfinished = folder.with_file_name(named);
    // One that was ended before it was done.
    remove(&unfinished)?;
    fs::create_dir_all(&unfinished)?;
    let written = (|| {
        let mut key = head(made_for);
        for name in sources {
            let (size, time) = size_and_time(&model.join(name))?;
            let _ = writeln!(key, "from {size} {time} {} {name}", sum(&model.join(name))?);
        }
        make(&unfinished)?;
        for entry in fs::read_dir(&unfinished)? {
            let entry = entry?;
            File::options().write(true).open(entry.path())?.sync_all()?;
            let name = entry.file_name();
            let name = name.to_str().ok_or(io::ErrorKind::InvalidData)?;
            let _ = writeln!(key, "made {} {name}", entry.metadata()?.len());
        }
        let file = unfinished.join(KEY);
        fs::write(&file, key)?;
        File::options().write(true).open(&file)?.sync_all()?;
        remove(folder)?;
        fs::rename(&unfinished, folder)
    })();
    if written.is_err() {
        let _ = remove(&unfinished);
    }
    written
}

/// Whether the files in `folder` are whole, for this computer, and made of what
/// `model` has now.
pub fn fits(made_for: &For, model: &Path, sources: &[String], folder: &Path) -> bool {
    let Ok(key) = fs::read_to_string(folder.join(KEY)) else {
        return false;
    };
    let Some(files) = key.strip_prefix(&head(made_for)) else {
        return false;
    };
    let mut found = Vec::new();
    for line in files.lines() {
        let fits = if let Some(line) = line.strip_prefix("from ") {
            let parts: Vec<&str> = line.splitn(4, ' ').collect();
            let &[size, time, sum, name] = parts.as_slice() else {
                return false;
            };
            found.push(name);
            is_the_same(&model.join(name), size, time, sum)
        } else {
            let made = line
                .strip_prefix("made ")
                .and_then(|line| line.split_once(' '));
            made.is_some_and(|(size, name)| {
                size_and_time(&folder.join(name)).is_ok_and(|(now, _)| now.to_string() == size)
            })
        };
        if !fits {
            return false;
        }
    }
    found.len() == sources.len() && sources.iter().all(|name| found.contains(&name.as_str()))
}

fn head(made_for: &For) -> String {
    let For { runtime, processor } = made_for;
    format!("form {FORM}\nruntime {runtime}\nprocessor {processor}\n")
}

fn is_the_same(file: &Path, size: &str, time: &str, was: &str) -> bool {
    let Ok((now, changed)) = size_and_time(file) else {
        return false;
    };
    let untouched = now > LARGE && changed.to_string() == time;
    now.to_string() == size && (untouched || sum(file).is_ok_and(|sum| sum == was))
}

/// Its bytes, and when it was last written, in nanoseconds.
fn size_and_time(file: &Path) -> io::Result<(u64, u128)> {
    let told = fs::metadata(file)?;
    let since = told
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Ok((told.len(), since.as_nanos()))
}

fn sum(file: &Path) -> io::Result<String> {
    let (mut file, mut sum) = (File::open(file)?, Sha256::new());
    let mut room = vec![0; 1024 * 1024];
    loop {
        match file.read(&mut room)? {
            0 => break,
            count => sum.update(&room[..count]),
        }
    }
    Ok(sum.finalize().iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    }))
}

/// Removes a folder, where there is one.
fn remove(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
