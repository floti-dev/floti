//! Reading and replacing Pi's files. A file is replaced whole in one step, so
//! Pi never reads half of one, and `settings.json` under the lock Pi takes
//! for it (`proper-lockfile`: a folder beside the file, refreshed while it is
//! held).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::agent_definitions::editing::{create_with, replace_with};

/// How often Pi tries for the lock, and how long it waits between.
const TRIES: u32 = 10;
const BETWEEN: Duration = Duration::from_millis(20);

/// How old a lock nobody refreshes has to be before it is taken over, as
/// `proper-lockfile` has it.
const STALE: Duration = Duration::from_secs(10);

/// The text of `path`, or `None` where there is no such file.
pub fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("{} could not be read: {err}", path.display())),
    }
}

/// Puts `text` in place of what `path` holds, or makes it where `new` says
/// that there is none. Who may read the file stays as it is.
pub fn write(path: &Path, text: &str, new: bool) -> Result<(), String> {
    let whole = |beside: &Path| -> io::Result<()> {
        let mut out = fs::File::create(beside)?;
        if !new {
            fs::set_permissions(beside, fs::metadata(path)?.permissions())?;
        }
        out.write_all(text.as_bytes())?;
        out.sync_all()
    };
    let written = if new {
        create_with(path, whole)
    } else {
        replace_with(path, whole)
    };
    written.map_err(|err| format!("{} could not be written: {err}", path.display()))
}

/// Pi's lock on a file, held until it is dropped.
#[derive(Debug)]
pub struct Lock(PathBuf);

impl Lock {
    /// Takes it, trying as often as Pi does.
    pub fn take(path: &Path) -> Result<Self, String> {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".lock");
        let lock = path.with_file_name(name);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)
                .map_err(|err| format!("{} could not be made: {err}", folder.display()))?;
        }
        for _ in 0..TRIES {
            match fs::create_dir(&lock) {
                Ok(()) => return Ok(Self(lock)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    if is_stale(&lock) {
                        let _ = fs::remove_dir(&lock);
                    } else {
                        std::thread::sleep(BETWEEN);
                    }
                }
                Err(err) => {
                    return Err(format!("{} could not be locked: {err}", path.display()));
                }
            }
        }
        Err("Pi is changing its settings. Try again.".to_owned())
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

fn is_stale(lock: &Path) -> bool {
    let changed = fs::metadata(lock).and_then(|lock| lock.modified());
    changed.is_ok_and(|changed| {
        SystemTime::now()
            .duration_since(changed)
            .is_ok_and(|age| age > STALE)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn the_lock_is_pis_is_let_go_of_and_is_taken_over_only_once_nobody_refreshes_it() {
        let dirs = TestDirs::new();
        let file = dirs.home.join("pi agent").join("settings.json");
        let held = file.with_file_name("settings.json.lock");
        let lock = Lock::take(&file).unwrap();
        assert!(held.is_dir());
        assert!(Lock::take(&file).unwrap_err().contains("Try again"));
        drop(lock);
        assert!(!held.exists());

        fs::create_dir(&held).unwrap();
        assert!(!is_stale(&held));
    }

    #[test]
    fn a_file_is_made_with_its_folder_and_replaced_with_nothing_left_beside_it() {
        let dirs = TestDirs::new();
        let folder = dirs.home.join("pi agent");
        let file = folder.join("models.json");
        assert_eq!(read(&file), Ok(None));
        write(&file, "{}", true).unwrap();
        write(&file, "{ }", false).unwrap();
        assert_eq!(read(&file), Ok(Some("{ }".to_owned())));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    }
}
