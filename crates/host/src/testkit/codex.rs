//! The fake Codex (`test/fake-agents/codex.mjs`), installed the way npm
//! installs `@openai/codex`, with a `CODEX_HOME` of the test's own.
//!
//! The package, `node_modules/@openai/codex`, is under a folder named like an
//! npm prefix, with the program npm leaves for its bin script
//! ([`ProgramLauncher::write_npm_bin`]: npm's batch shim on Windows), so the
//! launcher meets what it meets on a machine. The package's script loads the
//! fake, handing it every argument.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{TestDirs, node};
use crate::agent::codex::{CodexBackend, CodexSettings};
use crate::platform::launcher::{self, ProgramLauncher};

/// The fake Codex, installed under a test's folders.
#[derive(Debug)]
pub struct FakeCodex {
    program: PathBuf,
    home: PathBuf,
}

impl FakeCodex {
    /// Installs it under `dirs`: the package in a folder named like an npm
    /// prefix, and an empty `CODEX_HOME`.
    pub fn install(dirs: &TestDirs) -> Self {
        Self::install_at(dirs.folder("npm prefix"), dirs.folder("codex home"))
    }

    /// Installs another under `dirs`, its folders named after `name`.
    pub fn install_as(dirs: &TestDirs, name: &str) -> Self {
        Self::install_at(
            dirs.folder(&format!("{name} npm prefix")),
            dirs.folder(&format!("{name} home")),
        )
    }

    fn install_at(prefix: PathBuf, home: PathBuf) -> Self {
        Self {
            program: install_package(&prefix),
            home,
        }
    }

    /// The backend, running this install with its `CODEX_HOME`.
    pub fn backend(&self) -> CodexBackend {
        CodexBackend::new(self.settings())
    }

    /// What [`FakeCodex::backend`] is made with, for a test that changes one.
    pub fn settings(&self) -> CodexSettings {
        CodexSettings {
            program: self.program.clone().into_os_string(),
            config_dir: self.home.clone(),
            pass_config_dir: true,
            search_first: Vec::new(),
            path: None,
            ask_within: crate::agent::ask::ASK_WITHIN,
        }
    }

    /// Its `CODEX_HOME`.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The program a launch names: the shim, or the script on macOS and Linux.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The folder its program is in, which a `PATH` names to find it.
    pub fn bin_folder(&self) -> &Path {
        self.program.parent().expect("the program is in a folder")
    }

    /// Makes `codex --version` report `version`.
    pub fn report_version(&self, version: &str) {
        std::fs::write(self.home.join("fake-version"), version).expect("write fake-version");
    }

    /// Updates it in place to report `version`, as `npm i -g @openai/codex`
    /// does: the program keeps its path, and the package's script, its
    /// `package.json` (naming `version`) and the program are written again.
    /// The script grows by a line, so the file the program runs is not the
    /// one it was.
    pub fn update_in_place(&self, version: &str) {
        self.report_version(version);
        let script = self.package_script();
        let mut text = std::fs::read_to_string(&script).expect("the package's script");
        text.push_str(&format!("// {version}\n"));
        std::fs::write(&script, text).expect("rewrite the package's script");
        let package = script
            .parent()
            .and_then(Path::parent)
            .expect("the package's folder");
        std::fs::write(
            package.join("package.json"),
            format!(r#"{{ "name": "@openai/codex", "version": "{version}", "type": "module" }}"#),
        )
        .expect("rewrite the package's manifest");
        let program = std::fs::read(&self.program).expect("the program");
        std::fs::write(&self.program, program).expect("rewrite the program");
    }

    /// The script the package's program runs.
    fn package_script(&self) -> PathBuf {
        let prefix = self
            .program
            .ancestors()
            .find(|folder| folder.join("node_modules").is_dir())
            .expect("the npm prefix");
        prefix
            .join("node_modules")
            .join("@openai")
            .join("codex")
            .join("bin")
            .join("codex.js")
    }

    /// Makes `codex login status` say it is not logged in.
    pub fn sign_out(&self) {
        std::fs::write(self.home.join("fake-signed-out"), "").expect("write fake-signed-out");
    }

    /// Makes every run open on its update menu, whatever `-c` says.
    pub fn open_on_update_menu(&self) {
        std::fs::write(self.home.join("fake-update-menu"), "").expect("write fake-update-menu");
    }

    /// Makes `codex debug models` print `catalog` in place of the one
    /// 0.174.0 printed.
    pub fn use_catalog(&self, catalog: &Value) {
        std::fs::write(self.home.join("fake-models.json"), catalog.to_string())
            .expect("write fake-models.json");
    }

    /// Makes `codex debug models` never answer, with a process of its own
    /// holding its output open.
    pub fn hang_on_catalog(&self) {
        std::fs::write(self.home.join("fake-models-hang"), "").expect("write fake-models-hang");
    }

    /// Makes `codex debug models` hold its answer until
    /// [`FakeCodex::release_catalog`].
    pub fn hold_catalog(&self) {
        std::fs::write(self.home.join("fake-models-hold"), "").expect("write fake-models-hold");
    }

    /// Whether a `codex debug models` is holding its answer now.
    pub fn catalog_held(&self) -> bool {
        self.home.join("fake-models-held").is_file()
    }

    /// Lets a held `codex debug models` answer.
    pub fn release_catalog(&self) {
        let _ = std::fs::remove_file(self.home.join("fake-models-hold"));
    }

    /// Makes `codex --version` never answer.
    pub fn hang_on_version(&self) {
        std::fs::write(self.home.join("fake-version-hang"), "").expect("write fake-version-hang");
    }

    /// Makes `codex --version` answer again.
    pub fn answer_version(&self) {
        std::fs::remove_file(self.home.join("fake-version-hang"))
            .expect("remove fake-version-hang");
    }

    /// Makes `codex debug models` answer again.
    pub fn answer_catalog(&self) {
        std::fs::remove_file(self.home.join("fake-models-hang")).expect("remove fake-models-hang");
    }

    /// The pids of the last `codex debug models` that hung and of the
    /// process it started, once it has written both.
    pub fn hung_pids(&self) -> Option<[u32; 2]> {
        let written = std::fs::read_to_string(self.home.join("fake-models-hang.pids")).ok()?;
        let pids: Vec<u32> = written
            .lines()
            .filter_map(|line| line.parse().ok())
            .collect();
        <[u32; 2]>::try_from(pids).ok()
    }

    /// Forgets the pids of the last `codex debug models` that hung.
    pub fn forget_hung_pids(&self) {
        let _ = std::fs::remove_file(self.home.join("fake-models-hang.pids"));
    }

    /// Makes every run leave its thread's lock file as it ends, for a test
    /// that holds it after, as Codex's server holds a thread after its TUI
    /// ends.
    pub fn leave_lock_files(&self) {
        std::fs::write(self.home.join("fake-leaves-lock-files"), "")
            .expect("write fake-leaves-lock-files");
    }

    /// Starts it in `cwd` as a person does in a terminal of their own,
    /// outside any host, its input held open until it is told to quit
    /// ([`OutsideCodex::quit`]) or dropped, which ends it.
    pub fn start_outside(&self, cwd: &Path) -> OutsideCodex {
        let child = std::process::Command::new(node())
            .arg(self.package_script())
            .current_dir(cwd)
            .env("CODEX_HOME", &self.home)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("start the fake codex");
        OutsideCodex { child }
    }

    /// Every run log the fake has written, in no order.
    pub fn logs(&self) -> Vec<Value> {
        let Ok(entries) = std::fs::read_dir(self.home.join("fake-agent")) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok())
            .collect()
    }
}

/// The fake's script in the repository.
fn fake_script() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("test")
        .join("fake-agents")
        .join("codex.mjs");
    std::fs::canonicalize(&path).unwrap_or(path)
}

/// Writes the package under `prefix` and answers the program that runs it.
fn install_package(prefix: &Path) -> PathBuf {
    let package = prefix.join("node_modules").join("@openai").join("codex");
    let bin = package.join("bin");
    std::fs::create_dir_all(&bin).expect("the package's folder");
    std::fs::write(
        package.join("package.json"),
        r#"{ "name": "@openai/codex", "version": "0.174.0", "type": "module" }"#,
    )
    .expect("the package's manifest");
    let fake = fake_script().to_string_lossy().into_owned();
    let fake = fake.strip_prefix(r"\\?\").unwrap_or(&fake).to_owned();
    std::fs::write(
        bin.join("codex.js"),
        format!(
            "import {{ pathToFileURL }} from 'node:url'\nawait import(pathToFileURL({}).href)\n",
            serde_json::to_string(&fake).expect("a JSON string")
        ),
    )
    .expect("the package's script");
    launcher::Native.write_npm_bin(prefix, "codex", &bin.join("codex.js"), node())
}

/// The fake Codex run outside any host, ended when dropped.
#[derive(Debug)]
pub struct OutsideCodex {
    child: std::process::Child,
}

impl OutsideCodex {
    /// Its pid.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Types `text` into it, as a person does.
    pub fn type_text(&mut self, text: &str) {
        use std::io::Write;
        let input = self.child.stdin.as_mut().expect("its input is held");
        input
            .write_all(text.as_bytes())
            .expect("type into the fake codex");
        input.flush().expect("type into the fake codex");
    }

    /// Ends its input, which quits it as Ctrl-D does, and waits for it.
    pub fn quit(mut self) {
        drop(self.child.stdin.take());
        self.child.wait().expect("the fake codex ends");
    }
}

impl Drop for OutsideCodex {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
