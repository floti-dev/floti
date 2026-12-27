//! Which files Floti opens to show, and the folder each is read as part of.
//!
//! Any file the user's account can read is shown, wherever it is. A folder
//! the host knows ([`KnownRoots`]) is what a path is told from, what git
//! compares it with and what a save is filed under; it is no fence. A file
//! in none of them is read as part of the folder it stands in, and nothing
//! above or beside it is walked to read it.
//!
//! Some files are never opened: every agent's and GitHub's credentials, and
//! the keys Floti keeps. They are told by name, as a path is spelled and
//! where it leads, and by which file it is, whatever it is called
//! ([`FileIdentities`]). What is read is read from the file that was checked
//! ([`Readable::open`]), so nothing takes its place in between.

use std::fs::File;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;

use super::content::guard::segments_below;
use super::files::paths::{is_inside_root, real_path};
use super::roots::KnownRoots;
use crate::agent::AgentBackend;
use crate::agent_config::normalize;
use crate::client::{DEVICE_KEY_FILE, PINNED_HOST_FILE};
use crate::platform::file_identity::{self, FileIdentities, FileIdentity};
use crate::platform::folders::UserEnv;
use crate::platform::windows_path::like_on_a_share;
use crate::push::PUSH_PHONES_FILE;
use crate::route::ROUTE_KEY_FILE;
use crate::server::HOST_KEY_FILE;

/// A file Floti may open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The known folder the file is in, links followed, or else the folder it
    /// stands in.
    pub root: PathBuf,
    pub path: PathBuf,
    /// Whether `root` is a known folder.
    pub is_known: bool,
}

type Secrets = Box<dyn Fn() -> Vec<PathBuf> + Send + Sync>;

/// What Floti opens to show.
pub struct Readable {
    roots: Arc<KnownRoots>,
    secrets: Secrets,
}

impl Readable {
    /// Every file but those at or under a path `secrets` answers, which is
    /// asked for each file: an agent makes a key for each of its sessions.
    pub fn new(
        roots: Arc<KnownRoots>,
        secrets: impl Fn() -> Vec<PathBuf> + Send + Sync + 'static,
    ) -> Self {
        Self {
            roots,
            secrets: Box::new(secrets),
        }
    }

    /// Every file but the credentials of `backends` and GitHub's, and the
    /// host's own keys in `data`.
    pub fn of(
        roots: Arc<KnownRoots>,
        backends: Vec<Arc<dyn AgentBackend>>,
        data: PathBuf,
        env: UserEnv,
    ) -> Self {
        Self::new(roots, move || {
            backends
                .iter()
                .flat_map(|backend| backend.credential_paths())
                .chain(github_sign_ins(&env))
                .chain([HOST_KEY_FILE, ROUTE_KEY_FILE, PUSH_PHONES_FILE].map(|key| data.join(key)))
                .collect()
        })
    }

    pub fn roots(&self) -> &Arc<KnownRoots> {
        &self.roots
    }

    /// `path`, folded, or the sentence saying why Floti does not open it.
    pub fn allowed(&self, path: &Path) -> Result<PathBuf, String> {
        if !path.is_absolute() {
            return Err(format!(
                "{} is not an absolute path, so Floti will not read it.",
                path.display()
            ));
        }
        let path = normalize(path);
        // Asking about a pipe opens it, so a device is told by its name.
        if is_device(&path) {
            return Err(format!("{} is not a file.", path.display()));
        }
        if self.is_secret(&path) {
            return Err(refused(&path));
        }
        Ok(path)
    }

    /// `path`, open to be read, or the sentence saying why Floti does not
    /// open it. The file that is open is the one checked. A secret found
    /// that way is closed with nothing of it read.
    pub fn open(&self, path: &Path) -> Result<io::Result<File>, String> {
        let path = self.allowed(path)?;
        let file = File::open(&path);
        if let Ok(file) = &file
            && file_identity::Native
                .of(file)
                .is_ok_and(|it| self.is_kept(it))
        {
            return Err(refused(&path));
        }
        Ok(file)
    }

    /// Whether `it` is a secret, or in a folder that is one.
    fn is_kept(&self, it: FileIdentity) -> bool {
        (self.secrets)().iter().any(|secret| holds(secret, it))
    }

    /// Whether `path` is at or under a secret, as spelled or where it leads,
    /// or another name of one.
    pub fn is_secret(&self, path: &Path) -> bool {
        let real = real_path(path);
        let spellings = [
            normalize(path),
            without_streams(path),
            without_streams(&real),
            real,
        ];
        spellings.iter().any(|path| is_device_key(path))
            || (self.secrets)().iter().any(|secret| {
                let led = real_path(secret);
                spellings.iter().any(|path| {
                    segments_below(secret, path).is_some()
                        || segments_below(&led, path).is_some()
                        || like_on_a_share(path, secret)
                })
            })
            || file_identity::Native
                .at(path)
                .is_ok_and(|it| self.is_kept(it))
    }

    /// `path`, read as part of `root` where that is a known folder with it
    /// inside, and of what [`find`](Self::find) answers where it is not.
    pub fn place(&self, root: &str, path: &Path) -> Result<Place, String> {
        let path = self.allowed(path)?;
        if let Ok(known) = self.roots.known(root)
            && is_inside_root(&known.path, &path)
        {
            return Ok(Place {
                root: known.path,
                path,
                is_known: true,
            });
        }
        self.placed(path)
    }

    /// `path`, read as part of the deepest known folder it is inside, or else
    /// of the folder it stands in.
    pub fn find(&self, path: &Path) -> Result<Place, String> {
        self.placed(self.allowed(path)?)
    }

    fn placed(&self, path: PathBuf) -> Result<Place, String> {
        let known = self.roots.inside(&path)?;
        let is_known = known.is_some();
        let root = known.map_or_else(
            || path.parent().unwrap_or(&path).to_path_buf(),
            |known| known.path,
        );
        Ok(Place {
            root,
            path,
            is_known,
        })
    }
}

fn refused(path: &Path) -> String {
    format!(
        "{} holds a sign-in or a key, so Floti does not open it.",
        path.display()
    )
}

/// Whether `it` is the file at `secret`, or one in the folder there.
fn holds(secret: &Path, it: FileIdentity) -> bool {
    file_identity::Native.at(secret).is_ok_and(|own| own == it)
        || std::fs::read_dir(secret).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|entry| !entry.path().is_symlink() && holds(&entry.path(), it))
        })
}

/// Whether Windows gives `path` to a device or a pipe.
pub fn is_device(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::DeviceNS(_))
    )
}

/// `path` with each name cut at a colon: on Windows the rest names a stream of
/// the same file. A look-alike elsewhere left unopened costs nothing.
fn without_streams(path: &Path) -> PathBuf {
    path.components()
        .map(|part| match part {
            Component::Normal(name) => {
                let name = name.to_string_lossy();
                PathBuf::from(name.split(':').next().unwrap_or_default())
            }
            other => PathBuf::from(other.as_os_str()),
        })
        .collect()
}

/// Whether `path` is a device's key to a host, which a client keeps beside
/// the key of the host it pinned.
fn is_device_key(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(DEVICE_KEY_FILE))
        && path.with_file_name(PINNED_HOST_FILE).exists()
}

/// Every place GitHub's CLI may keep its `hosts.yml` for the user `env`
/// describes, on any OS. Named here, and never opened.
pub(crate) fn github_sign_ins(env: &UserEnv) -> Vec<PathBuf> {
    let home = |below: &[&str]| {
        let home = env.home.clone()?;
        Some(below.iter().fold(home, |path, part| path.join(part)))
    };
    [
        env.absolute_var("GH_CONFIG_DIR"),
        env.absolute_var("XDG_CONFIG_HOME")
            .map(|config| config.join("gh")),
        env.absolute_var("APPDATA")
            .map(|config| config.join("GitHub CLI")),
        home(&["AppData", "Roaming", "GitHub CLI"]),
        home(&[".config", "gh"]),
    ]
    .into_iter()
    .flatten()
    .map(|folder| folder.join("hosts.yml"))
    .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::agent::claude_code::ClaudeCodeSettings;
    use crate::platform::links::{FolderLinks, Native};
    use crate::server::backends;
    use crate::store::Store;
    use crate::testkit::{TestDirs, link_folder};

    /// What a host opens for the user `dirs` describes, with a session in
    /// each of `known`.
    fn reading(dirs: &TestDirs, known: &[&Path]) -> Readable {
        let store = Arc::new(Mutex::new(Store::open(&dirs.data).unwrap()));
        let known: Vec<String> = known.iter().map(|at| at.display().to_string()).collect();
        let env = dirs.user_env();
        Readable::of(
            Arc::new(KnownRoots::new(store, move || known.clone())),
            backends(&env, ClaudeCodeSettings::from_env(&env)),
            dirs.data.clone(),
            env,
        )
    }

    fn put(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }

    #[test]
    fn no_credential_and_no_key_is_opened_however_it_is_named() {
        let dirs = TestDirs::new();
        let home = normalize(&dirs.home);
        let env = dirs.user_env();
        // In a known folder too.
        let reading = reading(&dirs, &[&home]);
        let session_key = home.join(".claude").join("sessions").join("12.ab.key");
        put(&session_key);
        let client = dirs.folder("a client");
        put(&client.join(PINNED_HOST_FILE));
        let mut kept: Vec<PathBuf> = backends(&env, ClaudeCodeSettings::from_env(&env))
            .iter()
            .flat_map(|backend| backend.credential_paths())
            .chain(github_sign_ins(&env))
            .chain([HOST_KEY_FILE, ROUTE_KEY_FILE, PUSH_PHONES_FILE].map(|key| dirs.data.join(key)))
            .collect();
        kept.push(client.join(DEVICE_KEY_FILE));
        assert!(kept.contains(&session_key), "{kept:?}");
        for path in &kept {
            let refused = reading.allowed(path).unwrap_err();
            assert!(refused.contains("holds a sign-in or a key"), "{refused}");
        }

        let credentials = home.join(".claude").join(".credentials.json");
        put(&credentials);
        let spelled = credentials.display().to_string();
        let elsewhere = dirs.folder("elsewhere");
        link_folder(&home.join(".claude"), &elsewhere.join("link"));
        for path in [
            elsewhere.join("link").join(".credentials.json"),
            elsewhere.join("..").join(
                credentials
                    .strip_prefix(elsewhere.parent().unwrap())
                    .unwrap(),
            ),
            credentials.with_file_name(".CREDENTIALS.json"),
            credentials.with_file_name(".credentials.json::$DATA"),
            // On Windows, through the share of the disk it is on.
            PathBuf::from(format!(r"\\localhost\{}$\{}", &spelled[..1], &spelled[3..])),
        ] {
            assert!(reading.allowed(&path).is_err(), "{}", path.display());
        }
        // By another name of the same file, known before it is open and after.
        let other_name = elsewhere.join("notes.txt");
        std::fs::hard_link(&credentials, &other_name).unwrap();
        assert!(reading.allowed(&other_name).is_err());
        assert!(reading.open(&other_name).is_err());
        let own = file_identity::Native
            .of(&File::open(&other_name).unwrap())
            .unwrap();
        assert!(reading.is_kept(own));
        // One in a folder that is kept whole too.
        let folder = dirs.folder("kept whole");
        let key = folder.join("a folder").join("key");
        put(&key);
        let in_folder = elsewhere.join("key.txt");
        std::fs::hard_link(&key, &in_folder).unwrap();
        assert!(reading.allowed(&in_folder).is_ok());
        let whole = Readable::new(Arc::clone(reading.roots()), move || vec![folder.clone()]);
        assert!(whole.allowed(&in_folder).is_err());

        // What stands beside one is a file like any other.
        assert!(
            reading
                .allowed(&home.join(".claude").join("CLAUDE.md"))
                .is_ok()
        );
        assert!(reading.allowed(&elsewhere.join(DEVICE_KEY_FILE)).is_ok());
        Native.unlink_folder(&elsewhere.join("link")).unwrap();
    }

    #[test]
    fn a_file_is_read_from_the_folder_asked_for_or_the_deepest_known_or_its_own() {
        let dirs = TestDirs::new();
        let work = normalize(&dirs.folder("my work"));
        let api = normalize(&dirs.folder("my work/api"));
        let elsewhere = normalize(&dirs.folder("not known"));
        let reading = reading(&dirs, &[&work, &api]);
        let place = |root: &Path, path: &Path| {
            let place = reading.place(&root.display().to_string(), path).unwrap();
            (place.root, place.is_known)
        };
        let file = api.join("a.rs");
        assert_eq!(place(&work, &file), (work.clone(), true));
        assert_eq!(place(&elsewhere, &file), (api.clone(), true));
        let loose = elsewhere.join("a.rs");
        assert_eq!(place(&work, &loose), (elsewhere.clone(), false));
        // Through a link out of a known folder it is where it is spelled.
        link_folder(&elsewhere, &work.join("out"));
        let through = work.join("out").join("a.rs");
        assert_eq!(place(&work, &through), (work.join("out"), false));
        Native.unlink_folder(&work.join("out")).unwrap();

        let relative = reading.find(Path::new("a.rs")).unwrap_err();
        assert!(relative.contains("is not an absolute path"), "{relative}");
    }
}
