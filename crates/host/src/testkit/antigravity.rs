//! The fake Antigravity CLI (`test/fake-agents/antigravity.mjs`), run as
//! Node on its script the way the fake Claude Code is, with a state root of
//! the test's own in place of `~/.gemini/antigravity-cli`. It is installed
//! with its onboarding finished and signed in, as an agy a person has run
//! once is.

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
    /// Its state root under `dirs`, holding only the record of its finished
    /// onboarding.
    pub fn install(dirs: &TestDirs) -> Self {
        let install = Self {
            home: dirs.home.clone(),
            state: dirs.folder("agy state"),
        };
        install.finish_onboarding();
        install
    }

    /// Writes the record of its finished onboarding, as agy does once a
    /// person has been through its first screen.
    pub fn finish_onboarding(&self) {
        let cache = self.state.join("cache");
        std::fs::create_dir_all(&cache).expect("create the fake's cache");
        std::fs::write(
            cache.join("onboarding.json"),
            r#"{"onboardingComplete":true,"consumerOnboardingComplete":true}"#,
        )
        .expect("write onboarding.json");
    }

    /// Takes the record of its finished onboarding away, as on a state root
    /// agy has never run in: its TUI opens on its first screen.
    pub fn forget_onboarding(&self) {
        let _ = std::fs::remove_file(self.state.join("cache").join("onboarding.json"));
    }

    /// Makes `agy login --status` say nobody is signed in.
    pub fn sign_out(&self) {
        std::fs::write(self.state.join("fake-signed-out"), "").expect("write fake-signed-out");
    }

    /// Makes `agy login --status` never answer.
    pub fn hang_on_sign_in(&self) {
        std::fs::write(self.state.join("fake-login-hang"), "").expect("write fake-login-hang");
    }

    /// Makes `agy login --status` and `agy models` answer as agy does
    /// offline.
    pub fn go_offline(&self) {
        std::fs::write(self.state.join("fake-offline"), "").expect("write fake-offline");
    }

    /// Makes `agy models` list `ids`, one a line.
    pub fn list_models(&self, ids: &[&str]) {
        std::fs::write(self.state.join("fake-models.txt"), ids.join("\n"))
            .expect("write fake-models.txt");
    }

    /// Makes `agy models` never answer, holding its output open with a
    /// process of its own, until [`FakeAntigravity::answer_catalog`].
    pub fn hang_on_catalog(&self) {
        std::fs::write(self.state.join("fake-models-hang"), "").expect("write fake-models-hang");
    }

    /// Lets `agy models` answer again.
    pub fn answer_catalog(&self) {
        std::fs::remove_file(self.state.join("fake-models-hang")).expect("remove fake-models-hang");
    }

    /// The pids of the last `agy models` that hung and of the process it
    /// started, once it has written both.
    pub fn hung_pids(&self) -> Option<[u32; 2]> {
        let written = std::fs::read_to_string(self.state.join("fake-models-hang.pids")).ok()?;
        let pids: Vec<u32> = written
            .lines()
            .filter_map(|line| line.parse().ok())
            .collect();
        <[u32; 2]>::try_from(pids).ok()
    }

    /// Each question Floti put to it (`--version`, `login --status`,
    /// `models`), in the order asked.
    pub fn asked(&self) -> Vec<String> {
        std::fs::read_to_string(self.state.join("fake-asks.log"))
            .map(|asked| asked.lines().map(str::to_owned).collect())
            .unwrap_or_default()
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
