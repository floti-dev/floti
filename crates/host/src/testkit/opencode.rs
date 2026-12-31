//! The fake OpenCode (`test/fake-agents/opencode.mjs`), installed the way npm
//! installs `@opencode/cli`, but for its program, which is a script here, with
//! every folder of its state under one of the test's own.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{TestDirs, node};
use crate::agent::opencode::{OpenCodeBackend, OpenCodeSettings};
use crate::platform::launcher::{self, ProgramLauncher};

/// The script of the package its program runs.
const PACKAGE_SCRIPT: &str = "node_modules/@opencode/cli/bin/opencode.js";

/// The fake OpenCode, installed under a test's folders.
#[derive(Debug)]
pub struct FakeOpenCode {
    home: PathBuf,
    program: PathBuf,
    dir: PathBuf,
}

impl FakeOpenCode {
    /// Installs it under `dirs`: the package in a folder named like an npm
    /// prefix, and an empty folder for its state.
    pub fn install(dirs: &TestDirs) -> Self {
        let prefix = dirs.folder("opencode npm prefix");
        let script = write_package(&prefix);
        Self {
            home: dirs.home.clone(),
            program: launcher::Native.write_npm_bin(&prefix, "opencode", &script, node()),
            dir: dirs.folder("opencode state"),
        }
    }

    /// The backend, running this install with its folders.
    pub fn backend(&self) -> OpenCodeBackend {
        OpenCodeBackend::new(self.settings())
    }

    /// What [`FakeOpenCode::backend`] is made with.
    pub fn settings(&self) -> OpenCodeSettings {
        OpenCodeSettings::kept_in(&self.home, self.program.clone().into_os_string(), &self.dir)
    }

    /// The folder its state is under, and what a test tells it.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The program a launch names: the shim, or the script on macOS and Linux.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Makes `opencode --version` report `version`.
    pub fn report_version(&self, version: &str) {
        self.write("fake-version", version);
    }

    /// Has `opencode models` list `models`.
    pub fn list_models(&self, models: &[&str]) {
        self.write("fake-models", &models.join("\n"));
    }

    /// Has `opencode auth list` print `connections`.
    pub fn connect(&self, connections: &str) {
        self.write("fake-auth.json", connections);
    }

    /// Writes `text` to the file `path` names from its folder.
    pub fn write(&self, path: &str, text: &str) {
        let file = self.dir.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("its folder");
        std::fs::write(&file, text).unwrap_or_else(|err| panic!("write {path}: {err}"));
    }

    /// The session `id` as it keeps it, where there is one.
    pub fn session(&self, id: &str) -> Option<Value> {
        let file = self
            .dir
            .join("data/opencode/sessions")
            .join(format!("{id}.json"));
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }

    /// Keeps `session` as it keeps one, by which its database changes.
    pub fn keep_session(&self, session: &Value) {
        let id = session["id"].as_str().expect("its id");
        self.write(
            &format!("data/opencode/sessions/{id}.json"),
            &session.to_string(),
        );
        self.touch_database();
    }

    /// Has it no session `id` any more.
    pub fn forget_session(&self, id: &str) {
        let file = self.dir.join(format!("data/opencode/sessions/{id}.json"));
        std::fs::remove_file(file).expect("the session");
        self.touch_database();
    }

    fn touch_database(&self) {
        use std::io::Write as _;
        let mut database = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("data/opencode/opencode.db"))
            .expect("what stands for its database");
        database.write_all(b".").expect("a change");
    }

    /// The sessions whose turn its background service took up.
    pub fn taken_up(&self) -> Vec<String> {
        self.lines("taken-up.log")
    }

    /// The arguments of each run of it, in order.
    pub fn asked(&self) -> Vec<String> {
        self.lines("fake-asks.log")
    }

    fn lines(&self, name: &str) -> Vec<String> {
        std::fs::read_to_string(self.dir.join(name))
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// Every run log the fake has written, in no order.
    pub fn logs(&self) -> Vec<Value> {
        let Ok(entries) = std::fs::read_dir(self.dir.join("fake-agent")) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok())
            .collect()
    }
}

/// Writes the package under `prefix`, its script loading the fake, and answers
/// that script.
fn write_package(prefix: &Path) -> PathBuf {
    let script = prefix.join(PACKAGE_SCRIPT);
    let package = script.ancestors().nth(2).expect("the package's folder");
    std::fs::create_dir_all(script.parent().expect("a folder")).expect("the package's folder");
    std::fs::write(
        package.join("package.json"),
        r#"{ "name": "@opencode/cli", "version": "2.7.0", "type": "module" }"#,
    )
    .expect("the package's manifest");
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fake-agents/opencode.mjs");
    let fake = std::fs::canonicalize(&fake).unwrap_or(fake);
    let fake = fake.to_string_lossy();
    let import = format!(
        "import {{ pathToFileURL }} from 'node:url'\nawait import(pathToFileURL({}).href)\n",
        serde_json::to_string(fake.strip_prefix(r"\\?\").unwrap_or(&fake)).expect("a JSON string")
    );
    std::fs::write(&script, import).expect("the package's script");
    script
}
