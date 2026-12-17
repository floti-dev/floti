//! The fake Antigravity CLI (`test/fake-agents/antigravity.mjs`), run as
//! Node on its script the way the fake Claude Code is, with a state root of
//! the test's own in place of `~/.gemini/antigravity-cli`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{TestDirs, node};
use crate::agent::antigravity::{AntigravityBackend, AntigravitySettings};

/// The fake agy, with its state root under a test's folders.
#[derive(Debug)]
pub struct FakeAntigravity {
    home: PathBuf,
    state: PathBuf,
}

impl FakeAntigravity {
    /// Its state root under `dirs`, empty.
    pub fn install(dirs: &TestDirs) -> Self {
        Self {
            home: dirs.home.clone(),
            state: dirs.folder("agy state"),
        }
    }

    /// The backend, running the fake with its state root.
    pub fn backend(&self) -> AntigravityBackend {
        AntigravityBackend::new(self.settings())
    }

    /// What [`FakeAntigravity::backend`] is made with, for a test that
    /// changes one.
    pub fn settings(&self) -> AntigravitySettings {
        AntigravitySettings {
            program: node().as_os_str().to_owned(),
            leading_args: vec![fake_script().into_os_string()],
            home: self.home.clone(),
            state_dir: self.state.clone(),
            pass_state_dir: true,
            search_after: Vec::new(),
            path: None,
            ask_within: crate::agent::ask::ASK_WITHIN,
        }
    }

    /// Its state root.
    pub fn state_dir(&self) -> &Path {
        &self.state
    }

    /// Makes `agy --version` report `version`.
    pub fn report_version(&self, version: &str) {
        std::fs::write(self.state.join("fake-version"), version).expect("write fake-version");
    }

    /// Every run log the fake has written, in no order.
    pub fn logs(&self) -> Vec<Value> {
        let Ok(entries) = std::fs::read_dir(self.state.join("fake-agent")) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok())
            .collect()
    }
}

impl FakeAntigravity {
    /// Starts it in `cwd` as a person does in a terminal of their own,
    /// outside any host, its input held open until it is told to quit
    /// ([`OutsideAntigravity::quit`]) or dropped, which ends it.
    pub fn start_outside(&self, cwd: &Path) -> OutsideAntigravity {
        let child = std::process::Command::new(node())
            .arg(fake_script())
            .current_dir(cwd)
            .env(crate::agent::antigravity::STATE_DIR_ENV, &self.state)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("start the fake agy");
        OutsideAntigravity { child }
    }

    /// The presence lock of `conversation`.
    pub fn presence_lock(&self, conversation: &str) -> PathBuf {
        self.state
            .join(crate::agent::antigravity::registry::PRESENCE_DIR)
            .join(format!("{conversation}.lock"))
    }
}

/// The fake agy run outside any host, ended when dropped.
#[derive(Debug)]
pub struct OutsideAntigravity {
    child: std::process::Child,
}

impl OutsideAntigravity {
    /// Ends its input, which quits it, and waits for it.
    pub fn quit(mut self) {
        drop(self.child.stdin.take());
        self.child.wait().expect("the fake agy ends");
    }
}

impl Drop for OutsideAntigravity {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The fake's script in the repository.
pub fn fake_script() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("test")
        .join("fake-agents")
        .join("antigravity.mjs");
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .map_or_else(|| path.clone(), PathBuf::from)
}
