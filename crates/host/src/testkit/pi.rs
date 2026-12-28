//! The fake Pi (`test/fake-agents/pi.mjs`), installed the way npm installs
//! `@earendil-works/pi-coding-agent`, with a folder of the test's own in place
//! of `~/.pi/agent`. The package's script loads the fake, so the launcher
//! meets what it meets on a machine: npm's batch shim on Windows.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{TestDirs, node};
use crate::agent::pi::{PiBackend, PiSettings};
use crate::platform::launcher::{self, ProgramLauncher};

/// The script of the package its program runs.
const PACKAGE_SCRIPT: &str = "node_modules/@earendil-works/pi-coding-agent/dist/bundle/cli.js";

/// The fake Pi, installed under a test's folders.
#[derive(Debug)]
pub struct FakePi {
    home: PathBuf,
    program: PathBuf,
    agent_dir: PathBuf,
}

impl FakePi {
    /// Installs it under `dirs`: the package in a folder named like an npm
    /// prefix, and an empty folder for its state.
    pub fn install(dirs: &TestDirs) -> Self {
        let prefix = dirs.folder("pi npm prefix");
        let script = write_package(&prefix);
        Self {
            home: dirs.home.clone(),
            program: launcher::Native.write_npm_bin(&prefix, "pi", &script, node()),
            agent_dir: dirs.folder("pi agent"),
        }
    }

    /// Installs it under `dirs` as the installer at pi.dev does on Windows,
    /// and answers that install's folder too: a release of the package beside
    /// what says which one is in use, and a batch file that starts it.
    pub fn install_managed(dirs: &TestDirs) -> (Self, PathBuf) {
        let agent_dir = dirs.folder("pi agent");
        let root = agent_dir.join("install");
        write_package(&root.join("releases").join("1.12.0"));
        let program = dirs.folder("pi bin").join("pi.cmd");
        std::fs::write(&program, "@rem Runs the release current-version names.\r\n")
            .expect("the batch file");
        std::fs::write(root.join("current-version"), "1.12.0\n").expect("the version in use");
        let marker = serde_json::json!({
            "kind": "pi-managed-install",
            "schemaVersion": 1,
            "layout": "releases-v1",
            "entrypoint": { "path": program },
        });
        std::fs::write(root.join("managed-install.json"), marker.to_string()).expect("its marker");
        let fake = Self {
            home: dirs.home.clone(),
            program,
            agent_dir,
        };
        (fake, root)
    }

    /// The backend, running this install with its folder.
    pub fn backend(&self) -> PiBackend {
        PiBackend::new(self.settings())
    }

    /// What [`FakePi::backend`] is made with, for a test that changes one.
    pub fn settings(&self) -> PiSettings {
        PiSettings {
            program: self.program.clone().into_os_string(),
            home: self.home.clone(),
            agent_dir: self.agent_dir.clone(),
            node_dir: None,
            env: PiSettings::moved_to(&self.agent_dir),
            search_first: Vec::new(),
            path: None,
            ask_within: crate::agent::ask::ASK_WITHIN,
        }
    }

    /// Its folder, where Pi keeps `~/.pi/agent`.
    pub fn agent_dir(&self) -> &Path {
        &self.agent_dir
    }

    /// The program a launch names: the shim, or the script on macOS and Linux.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Makes `pi --version` report `version`.
    pub fn report_version(&self, version: &str) {
        self.write("fake-version", version);
    }

    /// Makes `pi --list-models` list `models`, each a provider, an id and
    /// whether it thinks.
    pub fn list_models(&self, models: &[(&str, &str, bool)]) {
        let mut table = "provider  model  context  max-out  thinking  images\n".to_owned();
        for (provider, model, thinks) in models {
            let thinks = if *thinks { "yes" } else { "no" };
            table.push_str(&format!(
                "{provider}  {model}  128K  16.4K  {thinks}  no  \n"
            ));
        }
        self.write("fake-models.txt", &table);
    }

    /// Signs it in to `providers` and to nothing else.
    pub fn sign_in_to(&self, providers: &[&str]) {
        let ready = serde_json::to_string(providers).expect("a list");
        self.write("fake-ready.json", &ready);
    }

    /// Leaves it with no provider set up, and so no model.
    pub fn sign_out(&self) {
        self.write("fake-signed-out", "");
    }

    /// Makes `pi --list-models` never answer.
    pub fn hang_on_models(&self) {
        self.write("fake-models-hang", "");
    }

    /// Writes `text` to `name` in its folder.
    pub fn write(&self, name: &str, text: &str) {
        std::fs::write(self.agent_dir.join(name), text)
            .unwrap_or_else(|err| panic!("write {name}: {err}"));
    }

    /// What `name` in its folder holds.
    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.agent_dir.join(name))
            .unwrap_or_else(|err| panic!("read {name}: {err}"))
    }

    /// Each question Floti put to it (`--version`, `--list-models`), in the
    /// order asked.
    pub fn asked(&self) -> Vec<String> {
        std::fs::read_to_string(self.agent_dir.join("fake-asks.log"))
            .map(|asked| asked.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// Every run log the fake has written, in no order.
    pub fn logs(&self) -> Vec<Value> {
        let Ok(entries) = std::fs::read_dir(self.agent_dir.join("fake-agent")) else {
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
    let package = script.ancestors().nth(3).expect("the package's folder");
    std::fs::create_dir_all(script.parent().expect("a folder")).expect("the package's folder");
    std::fs::write(
        package.join("package.json"),
        r#"{ "name": "@earendil-works/pi-coding-agent", "version": "1.12.0", "type": "module" }"#,
    )
    .expect("the package's manifest");
    let fake = fake_script().to_string_lossy().into_owned();
    std::fs::write(
        &script,
        format!(
            "import {{ pathToFileURL }} from 'node:url'\nawait import(pathToFileURL({}).href)\n",
            serde_json::to_string(fake.strip_prefix(r"\\?\").unwrap_or(&fake))
                .expect("a JSON string")
        ),
    )
    .expect("the package's script");
    script
}

/// The fake's script in the repository.
fn fake_script() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("test")
        .join("fake-agents")
        .join("pi.mjs");
    std::fs::canonicalize(&path).unwrap_or(path)
}
