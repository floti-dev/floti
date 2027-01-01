//! The GGUF files under one folder, by the directory each lies in.
//!
//! Links to files are followed, as Hugging Face's snapshots are links to
//! their blobs; a link to a folder is not.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use super::read_small;

/// How many folders deep below a root are looked in.
const MAX_DEPTH: u32 = 8;
/// How the folder of one repository in a Hugging Face cache is named.
const REPOSITORY: &str = "models--";

/// One `.gguf` file.
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub file_name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// The files of one directory.
#[derive(Debug)]
pub struct Directory {
    /// Where it is below its root, or below its repository's revision, as
    /// part of a model's name: empty, or ending in `/`.
    pub prefix: String,
    pub files: Vec<Entry>,
}

/// What a walk has met, over every root of one look.
pub struct Walk<'a> {
    /// How many more directory entries are looked at.
    pub left: usize,
    pub directories: Vec<Directory>,
    pub unreadable: Vec<PathBuf>,
    pub give_up: &'a AtomicBool,
}

/// A directory's entries, sorted by name.
struct Listing {
    folders: Vec<(String, PathBuf)>,
    files: Vec<Entry>,
}

impl Walk<'_> {
    /// Walks `root`. A repository of a Hugging Face cache directly in it is
    /// walked by revision; `repositories_only` leaves out everything else.
    pub fn root(&mut self, root: &Path, repositories_only: bool) {
        let Some(mut listing) = self.list(root) else {
            return;
        };
        for (name, path) in std::mem::take(&mut listing.folders) {
            if let Some(repository) = name.strip_prefix(REPOSITORY) {
                self.repository(&path, &repository.replace("--", "/"));
            } else if !repositories_only {
                self.below(&path, format!("{name}/"), 1);
            }
        }
        if !repositories_only {
            self.keep(String::new(), listing.files);
        }
    }

    /// Walks a repository's revisions, the one its `main` names first, then
    /// the newest, so that of a file two of them hold that one is taken.
    fn repository(&mut self, path: &Path, name: &str) {
        let main = read_small(&path.join("refs/main")).unwrap_or_default();
        let main = main.trim();
        let Some(listing) = self.list(&path.join("snapshots")) else {
            return;
        };
        let mut revisions: Vec<_> = listing
            .folders
            .into_iter()
            .map(|(revision, path)| {
                let modified = fs::metadata(&path).and_then(|meta| meta.modified()).ok();
                (revision == main, modified, revision, path)
            })
            .collect();
        revisions.sort_by(|a, b| b.cmp(a));
        for (.., path) in revisions {
            self.below(&path, format!("{name}/"), 3);
        }
    }

    fn below(&mut self, path: &Path, prefix: String, depth: u32) {
        let Some(listing) = self.list(path) else {
            return;
        };
        if depth < MAX_DEPTH {
            for (name, path) in listing.folders {
                self.below(&path, format!("{prefix}{name}/"), depth + 1);
            }
        }
        self.keep(prefix, listing.files);
    }

    fn keep(&mut self, prefix: String, files: Vec<Entry>) {
        if !files.is_empty() {
            self.directories.push(Directory { prefix, files });
        }
    }

    /// The `.gguf` files directly in `path`.
    pub fn files(&mut self, path: &Path) -> Vec<Entry> {
        self.list(path)
            .map_or_else(Vec::new, |listing| listing.files)
    }

    /// The folders and `.gguf` files in `path`. `None` when there is nothing
    /// to walk: it is not there, it cannot be read (which is noted), the
    /// look was given up, or enough has been looked at.
    fn list(&mut self, path: &Path) -> Option<Listing> {
        if self.left == 0 || self.give_up.load(Ordering::Relaxed) {
            return None;
        }
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return None,
            Err(_) => {
                self.unreadable.push(path.to_owned());
                return None;
            }
        };
        let mut listing = Listing {
            folders: Vec::new(),
            files: Vec::new(),
        };
        for entry in entries {
            if self.left == 0 || self.give_up.load(Ordering::Relaxed) {
                break;
            }
            self.left -= 1;
            let Ok(entry) = entry else {
                self.unreadable.push(path.to_owned());
                break;
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                listing.folders.push((file_name, entry.path()));
                continue;
            }
            if !is_gguf(&file_name) {
                continue;
            }
            let path = entry.path();
            // A link's own entry says nothing of the file it leads to. One
            // that leads nowhere, or to a folder, is left alone.
            let meta = if kind.is_symlink() {
                fs::metadata(&path)
            } else {
                entry.metadata()
            };
            if let Ok(meta) = meta
                && meta.is_file()
            {
                listing.files.push(Entry {
                    path,
                    file_name,
                    size: meta.len(),
                    modified: meta.modified().ok(),
                });
            }
        }
        listing.folders.sort();
        listing.files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        Some(listing)
    }
}

fn is_gguf(file_name: &str) -> bool {
    Path::new(file_name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("gguf"))
}
