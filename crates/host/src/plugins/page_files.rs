//! Which files a plugin's pages are made of, and one hash over them all
//! (`plugins:files` and `PluginInfo::content_hash`), for a client that keeps
//! the pages.
//!
//! A page's files are the ones in the top folder of its entry, whole, as the
//! folder's watch counts them ([`watch`](super::watch)); a page at the root
//! of the plugin's folder has every file of the plugin beside it. Both leave
//! out `node_modules` and `.git`. A file is named here only when
//! `plugins:file` serves it: one inside the plugin's folder, links followed.
//! A page may still load a file from elsewhere in the plugin's folder, which
//! `plugins:file` serves and no list names.
//!
//! Worked out once at each read of the folder. The hash is over each file's
//! path and content, in the order of the paths, so it is the same on every
//! read of the same files, by any host.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use floti_protocol::channels::plugins::{PLUGIN_FILES_MAX, PluginPageFile};

use super::loader::{Inside, resolve_inside};
use super::manifest::Manifest;
use super::watch::{SKIPPED, segments};
use crate::sha256::{Sha256, hex_digest};

/// The most bytes a plugin's page files hold together. Past it they are not
/// read: a read of the folder waits on them.
const BYTES_MAX: u64 = 64 * 1024 * 1024;

/// The files of a plugin's pages, as one read of its folder found them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFiles {
    /// SHA-256 over every file's path and content, as lowercase hex.
    pub content_hash: String,
    /// In the order of their paths.
    pub files: Vec<PluginPageFile>,
}

/// The files of the pages `manifest` names in the folder `dir`, already
/// resolved.
///
/// # Errors
///
/// Why they are not known, to follow a colon: there are more than
/// [`PLUGIN_FILES_MAX`], they are too large together, or one cannot be read.
pub fn read(dir: &Path, manifest: &Manifest) -> Result<PageFiles, String> {
    let mut walk = Walk {
        dir,
        files: Vec::new(),
        folders: 0,
        bytes: 0,
    };
    match tops(manifest) {
        Tops::Everything => walk.folder("", &mut vec![dir.to_path_buf()])?,
        Tops::Folders(tops) => {
            for top in tops {
                walk.entry(&top, &mut vec![dir.to_path_buf()])?;
            }
        }
    }
    let mut files = walk.files;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut hash = Sha256::new();
    for file in &files {
        // The length keeps one file's path apart from the next's hash.
        hash.update(&(file.path.len() as u64).to_be_bytes());
        hash.update(file.path.as_bytes());
        hash.update(file.sha256.as_bytes());
    }
    Ok(PageFiles {
        content_hash: hash.finish_hex(),
        files,
    })
}

/// Where a plugin's pages keep their files.
enum Tops {
    /// A page sits in the plugin's folder itself.
    Everything,
    Folders(BTreeSet<String>),
}

fn tops(manifest: &Manifest) -> Tops {
    let entries = manifest
        .panels
        .values()
        .map(|panel| panel.entry.as_str())
        .chain(manifest.tabs.values().map(|tab| tab.entry.as_str()));
    let mut tops = BTreeSet::new();
    for entry in entries {
        let mut parts = segments(entry);
        match (parts.next(), parts.next()) {
            (Some(top), Some(_)) => {
                tops.insert(top.to_owned());
            }
            (Some(_), None) => return Tops::Everything,
            (None, _) => {}
        }
    }
    Tops::Folders(tops)
}

struct Walk<'a> {
    dir: &'a Path,
    files: Vec<PluginPageFile>,
    folders: usize,
    bytes: u64,
}

impl Walk<'_> {
    /// Every entry of the folder at `rel`, whose real folder is the last of
    /// `within` and the folders it was reached through the ones before it.
    fn folder(&mut self, rel: &str, within: &mut Vec<PathBuf>) -> Result<(), String> {
        self.folders += 1;
        if self.folders > PLUGIN_FILES_MAX {
            return Err(format!(
                "their files are in more than {PLUGIN_FILES_MAX} folders"
            ));
        }
        let unread = |err: std::io::Error| format!("{} could not be read: {err}", named(rel));
        for entry in std::fs::read_dir(self.dir.join(rel)).map_err(unread)? {
            let name = entry.map_err(unread)?.file_name();
            // A page asks for a file by text, so one whose name is not text
            // is one no page can ask for.
            let Some(name) = name.to_str() else {
                continue;
            };
            let below = if rel.is_empty() {
                name.to_owned()
            } else {
                format!("{rel}/{name}")
            };
            self.entry(&below, within)?;
        }
        Ok(())
    }

    /// The file or the folder at `rel`. One that is gone, or that leads out
    /// of the plugin's folder, is passed over.
    fn entry(&mut self, rel: &str, within: &mut Vec<PathBuf>) -> Result<(), String> {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        if SKIPPED.contains(&name) {
            return Ok(());
        }
        if let Inside::File(target) = resolve_inside(self.dir, rel) {
            return self.file(rel, &target);
        }
        let Ok(real) = std::fs::canonicalize(self.dir.join(rel)) else {
            return Ok(());
        };
        // A link back to a folder it is in would be walked for ever.
        if !real.is_dir() || !real.starts_with(self.dir) || within.contains(&real) {
            return Ok(());
        }
        within.push(real);
        let walked = self.folder(rel, within);
        within.pop();
        walked
    }

    fn file(&mut self, rel: &str, target: &Path) -> Result<(), String> {
        if self.files.len() == PLUGIN_FILES_MAX {
            return Err(format!("they have more than {PLUGIN_FILES_MAX} files"));
        }
        let unread = |err: std::io::Error| format!("{rel} could not be read: {err}");
        let bytes = std::fs::metadata(target).map_err(unread)?.len();
        self.bytes = self.bytes.saturating_add(bytes);
        if self.bytes > BYTES_MAX {
            return Err(format!(
                "their files are over {} MB together",
                BYTES_MAX / (1024 * 1024)
            ));
        }
        let content = std::fs::read(target).map_err(unread)?;
        self.files.push(PluginPageFile {
            path: rel.to_owned(),
            bytes: content.len() as u64,
            sha256: hex_digest(&content),
        });
        Ok(())
    }
}

/// A folder in a sentence: the plugin's own has no path under itself.
fn named(rel: &str) -> &str {
    if rel.is_empty() {
        "the plugin's folder"
    } else {
        rel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::links::{FolderLinks as _, Native};
    use crate::plugins::manifest::{self, Reading};
    use crate::plugins::pages;
    use crate::testkit::TestDirs;

    fn manifest(panel: &str, tab: &str) -> Manifest {
        let text = format!(
            r#"{{ "apiVersion": 2, "id": "x", "name": "X", "background": "bg/main.js",
                "panels": {{ "main": {{ "title": "Main", "entry": "{panel}" }} }},
                "tabs": {{ "view": {{ "title": "View", "entry": "{tab}" }} }} }}"#
        );
        match manifest::read(&text).unwrap() {
            Reading::Ok { manifest, .. } => *manifest,
            other => panic!("refused: {other:?}"),
        }
    }

    fn folder(dirs: &TestDirs, name: &str, files: &[(&str, &str)]) -> PathBuf {
        std::fs::canonicalize(dirs.plugin_folder(name, "{}", files)).unwrap()
    }

    fn paths(read: &PageFiles) -> Vec<&str> {
        read.files.iter().map(|file| file.path.as_str()).collect()
    }

    const FILES: &[(&str, &str)] = &[
        ("panel/index.html", "<p>panel</p>"),
        ("panel/parts/app script.js", "console.log(1)"),
        ("panel/node_modules/dep/index.js", "dep"),
        ("view/view.html", "<p>view</p>"),
        ("bg/main.js", "floti"),
        ("README.md", "read me"),
    ];

    #[test]
    fn the_files_are_those_in_each_pages_top_folder_with_their_size_and_hash() {
        let dirs = TestDirs::new();
        let dir = folder(&dirs, "two pages", FILES);
        let found = read(&dir, &manifest("./panel/index.html", "view/view.html")).unwrap();
        assert_eq!(
            paths(&found),
            [
                "panel/index.html",
                "panel/parts/app script.js",
                "view/view.html"
            ]
        );
        assert_eq!(found.files[1].bytes, 14);
        assert_eq!(found.files[1].sha256, hex_digest(b"console.log(1)"));
        for file in &found.files {
            let served = pages::read(&dir, &file.path, 0, None, 1);
            assert_eq!(served.status, 200, "{}", file.path);
            assert_eq!(hex_digest(&served.body.0), file.sha256);
        }
    }

    #[test]
    fn a_page_at_the_root_has_every_file_of_the_plugin_beside_it() {
        let dirs = TestDirs::new();
        let dir = folder(
            &dirs,
            "a page at the root",
            &[
                ("panel.html", "one"),
                ("style.css", "two"),
                ("view/view.html", "three"),
                (".git/HEAD", "ref"),
                ("node_modules/dep/index.js", "dep"),
            ],
        );
        let found = read(&dir, &manifest("panel.html", "view/view.html")).unwrap();
        assert_eq!(
            paths(&found),
            [
                "floti-plugin.json",
                "panel.html",
                "style.css",
                "view/view.html"
            ]
        );
    }

    #[test]
    fn the_hash_is_the_same_for_the_same_files_and_moves_with_a_path_or_a_content() {
        let dirs = TestDirs::new();
        let pages = manifest("panel/index.html", "view/view.html");
        let hash = |dir: &Path| read(dir, &pages).unwrap().content_hash;
        let dir = folder(&dirs, "first copy", FILES);
        let before = hash(&dir);
        assert_eq!(before.len(), 64);
        assert_eq!(hash(&folder(&dirs, "second copy", FILES)), before);

        std::fs::write(dir.join("README.md"), "not a page's").unwrap();
        assert_eq!(hash(&dir), before);
        std::fs::write(dir.join("view").join("view.html"), "<p>VIEW</p>").unwrap();
        let edited = hash(&dir);
        assert_ne!(edited, before);
        std::fs::rename(
            dir.join("panel").join("index.html"),
            dir.join("panel").join("other.html"),
        )
        .unwrap();
        assert_ne!(hash(&dir), edited);
    }

    #[test]
    fn a_link_is_followed_inside_the_plugins_folder_only_and_never_round() {
        let dirs = TestDirs::new();
        let dir = folder(
            &dirs,
            "linked pages",
            &[
                ("panel/index.html", "page"),
                ("shared/style.css", "shared"),
                ("view/view.html", "view"),
            ],
        );
        let outside = dirs.folder("outside");
        std::fs::write(outside.join("secret.txt"), "not the plugin's").unwrap();
        let panel = dir.join("panel");
        for (target, name) in [
            (dir.join("shared"), "shared"),
            (outside, "outside"),
            (panel.clone(), "round"),
        ] {
            Native.link_folder(&target, &panel.join(name)).unwrap();
        }
        let found = read(&dir, &manifest("panel/index.html", "view/view.html")).unwrap();
        assert_eq!(
            paths(&found),
            [
                "panel/index.html",
                "panel/shared/style.css",
                "view/view.html"
            ]
        );
    }

    #[test]
    fn more_files_than_a_list_names_are_not_known_and_it_says_why() {
        let dirs = TestDirs::new();
        let dir = folder(&dirs, "many files", &[("view/view.html", "view")]);
        let panel = dir.join("panel");
        std::fs::create_dir(&panel).unwrap();
        // The view's page is the last one that fits.
        for n in 0..PLUGIN_FILES_MAX - 1 {
            std::fs::write(panel.join(format!("{n}.html")), "").unwrap();
        }
        let pages = manifest("panel/0.html", "view/view.html");
        assert_eq!(read(&dir, &pages).unwrap().files.len(), PLUGIN_FILES_MAX);
        std::fs::write(panel.join("one more.html"), "").unwrap();
        assert_eq!(
            read(&dir, &pages).unwrap_err(),
            "they have more than 2000 files"
        );
    }
}
