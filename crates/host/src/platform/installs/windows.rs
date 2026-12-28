//! Windows: the desktop app is the per-user NSIS install, installed or
//! updated by the release's own installer, run silently, or with its small
//! window for an app that quit for its update. floti itself is put in place
//! by `platform::standalone`.
//!
//! The installer is started out of any job the caller is in
//! (`CREATE_BREAKAWAY_FROM_JOB`), so it finishes even when what ran
//! `floti update` ends first: a session's shell is in its host's job, which
//! ends with that host however the host comes to stop. A job that refuses
//! to let go is no reason not to install; the installer then starts inside
//! it.
//!
//! A session has no display in session 0, where services and ssh logins
//! run: nothing started there reaches the signed-in user's desktop. The
//! installer makes the Start menu entry.
//!
//! The app is installed in `%LOCALAPPDATA%\Programs\Floti\desktop`, beside
//! floti's own `Programs\Floti\bin`, as `Floti.exe` with `Uninstall Floti.exe`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{Desktop, DesktopRemoval, Installs, desktop_dir_override, file_name};
use crate::platform::folders::UserEnv;
use crate::platform::process_table::ProcessRow;
use crate::platform::windows_path::{self, comparable, inside};
use crate::{Error, Result};

/// What the desktop app is called, and so its program and its uninstaller:
/// `productName` in `electron-builder.yml`.
pub const DESKTOP_NAME: &str = "Floti";

/// Where the app is installed, under the per-user Programs folder: beside
/// floti's own `Floti\bin` (`INSTALL_FOLDER` in `build/installer.nsh`).
pub const INSTALL_FOLDER: [&str; 2] = ["Floti", "desktop"];

pub struct Native;

/// One per-user uninstall entry: what it runs to uninstall, and the version
/// it says is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallEntry {
    pub uninstall_string: String,
    pub display_version: String,
}

/// Installs and shows nothing.
const SILENTLY: &str = "/S";

/// Installs with the installer's window, asks nothing, and opens the app
/// (`build/installer.nsh`).
const IN_VIEW: &str = "--updated";

impl Native {
    /// Runs the installer `release` of `desktop` and waits for it.
    fn run_installer(desktop: &Desktop, release: &Path, how: &str) -> Result<()> {
        let status = system::run_out_of_job(
            Command::new(release)
                .arg(how)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .map_err(|source| Error::path("run", release, source))?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::Refused(format!(
                "The {} installer {} ended with {status}.",
                desktop.name,
                file_name(release)
            )))
        }
    }

    fn program(desktop: &Desktop) -> PathBuf {
        windows_path::join(&desktop.path, &[&Self::program_name(desktop)])
    }

    /// The app's program's file name: `Floti.exe`.
    fn program_name(desktop: &Desktop) -> String {
        format!("{}.exe", desktop.name)
    }

    fn uninstaller(desktop: &Desktop) -> PathBuf {
        windows_path::join(&desktop.path, &[&format!("Uninstall {}.exe", desktop.name)])
    }

    /// Where the app is installed in `programs`, whether it is there or not.
    fn floti_install(programs: &Path) -> Desktop {
        Desktop {
            name: DESKTOP_NAME,
            path: windows_path::join(programs, &INSTALL_FOLDER),
        }
    }

    /// `desktop` when it is an install: its program and its uninstaller are
    /// there. A portable copy has no uninstaller and is not one.
    fn installed(desktop: Desktop) -> Option<Desktop> {
        (Self::program(&desktop).is_file() && Self::uninstaller(&desktop).is_file())
            .then_some(desktop)
    }

    /// The folder per-user programs are installed in for `env`.
    fn programs(env: &UserEnv) -> Option<PathBuf> {
        // Only a full path: a relative one would be read against whatever
        // folder floti happened to start in.
        desktop_dir_override(env).or_else(|| {
            env.var_any_case("LOCALAPPDATA")
                .map(PathBuf::from)
                .filter(|local| windows_path::is_absolute(local))
                .map(|local| windows_path::join(&local, &["Programs"]))
        })
    }

    /// The version the uninstall entry of the install `desktop` gives,
    /// among `entries`: the one whose uninstaller is that install's.
    pub fn uninstall_version(entries: &[UninstallEntry], desktop: &Desktop) -> Option<String> {
        let uninstaller = comparable(&Self::uninstaller(desktop).to_string_lossy());
        entries
            .iter()
            .find(|entry| {
                let program = entry.uninstall_string.trim_start();
                let program = match program.strip_prefix('"') {
                    Some(quoted) => quoted.split('"').next().unwrap_or_default(),
                    None => program.split(" /").next().unwrap_or_default().trim_end(),
                };
                comparable(program) == uninstaller
            })
            .map(|entry| entry.display_version.trim().to_owned())
            .filter(|version| !version.is_empty())
    }

    /// Whether `command_line` runs `program`: its first argument, quoted or
    /// not, is that path, compared as Windows compares paths.
    pub fn runs_program(command_line: &str, program: &Path) -> bool {
        let wanted = comparable(&program.to_string_lossy());
        let line = command_line.trim_start();
        match line.strip_prefix('"') {
            Some(quoted) => quoted
                .split('"')
                .next()
                .is_some_and(|first| comparable(first) == wanted),
            None => {
                let first = line.get(..wanted.len()).unwrap_or_default();
                let rest = &line[first.len()..];
                comparable(first) == wanted && (rest.is_empty() || rest.starts_with(' '))
            }
        }
    }

    /// Why a process in the session `session` has no display: session 0
    /// has none. A session that cannot be told counts as having one.
    pub fn no_display_in(session: Option<u32>) -> Option<String> {
        (session == Some(0)).then(|| {
            "this session has no desktop (it is session 0, where ssh logins and services run)"
                .to_owned()
        })
    }
}

impl Installs for Native {
    fn bundles(&self, desktop: &Desktop, running: &Path) -> bool {
        inside(running, &desktop.path)
    }

    fn desktop(&self, env: &UserEnv) -> Option<Desktop> {
        let programs = Self::programs(env)?;
        Self::installed(Self::floti_install(&programs))
    }

    fn desktop_target(&self, env: &UserEnv) -> Option<Desktop> {
        // The installed app, which the installer updates; with none, the
        // folder a new install goes in.
        self.desktop(env)
            .or_else(|| Self::programs(env).map(|programs| Self::floti_install(&programs)))
    }

    fn desktop_version(&self, desktop: &Desktop) -> Option<String> {
        Self::uninstall_version(&system::uninstall_entries(), desktop)
    }

    fn carried_floti(&self, _desktop: &Desktop) -> Option<PathBuf> {
        // installer.nsh runs `floti install-self` itself.
        None
    }

    fn is_desktop_process(&self, desktop: &Desktop, row: &ProcessRow) -> bool {
        // By the program's full path alone, never by image name: the app's
        // Floti.exe and the host's floti.exe differ only by case, and the
        // host, its keeper and its bridges hold every session. A process
        // whose command line cannot be read is not taken for the app.
        let Some(command_line) = &row.command_line else {
            return false;
        };
        Self::runs_program(command_line, &Self::program(desktop))
    }

    fn opener(&self, desktop: &Desktop) -> (PathBuf, Vec<String>) {
        (Self::program(desktop), Vec::new())
    }

    fn no_display(&self, _env: &UserEnv) -> Option<String> {
        Self::no_display_in(system::session_id())
    }

    fn removal(&self, env: &UserEnv) -> Option<DesktopRemoval> {
        let desktop = self.desktop(env)?;
        Some(DesktopRemoval {
            uninstaller: Some((
                Self::uninstaller(&desktop),
                format!("/S _?={}", desktop.path.display()),
            )),
            gone_after: Some(Self::program(&desktop)),
            remove: vec![desktop.path.clone()],
            shown: desktop.path,
        })
    }

    fn install_desktop(&self, desktop: &Desktop, release: &Path) -> Result<()> {
        Self::run_installer(desktop, release, SILENTLY)
    }

    fn updates_in_view(&self, env: &UserEnv) -> bool {
        self.no_display(env).is_none()
    }

    fn update_in_view(&self, desktop: &Desktop, release: &Path) -> Result<()> {
        Self::run_installer(desktop, release, IN_VIEW)
    }
}

/// What only Windows itself can answer: the uninstall entries in the
/// registry, and starting a program out of a job. Elsewhere there are no
/// entries, and a program starts as it is.
#[cfg(windows)]
mod system {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, ExitStatus};

    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
        RegOpenKeyExW,
    };
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, GetCurrentProcessId};

    use super::UninstallEntry;

    /// The Remote Desktop Services session this process runs in.
    pub fn session_id() -> Option<u32> {
        let mut session = 0u32;
        // SAFETY: `session` receives the id; the process id is this one's.
        let ok = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
        (ok != 0).then_some(session)
    }

    /// Where every per-user uninstall entry is, under `HKEY_CURRENT_USER`.
    const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Every per-user uninstall entry that has both values; none when the
    /// key cannot be read.
    pub fn uninstall_entries() -> Vec<UninstallEntry> {
        let path = wide(UNINSTALL_KEY);
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: `path` is nul-terminated and `key` receives the handle.
        let opened =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) };
        if opened != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut entries = Vec::new();
        for index in 0.. {
            // Registry key names are at most 255 characters.
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            // SAFETY: `name` holds `length` characters; the other outputs
            // are not asked for.
            let status = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    name.as_mut_ptr(),
                    &mut length,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status != ERROR_SUCCESS {
                continue;
            }
            let mut subkey = name[..length as usize].to_vec();
            subkey.push(0);
            if let (Some(uninstall_string), Some(display_version)) = (
                string_value(key, &subkey, "UninstallString"),
                string_value(key, &subkey, "DisplayVersion"),
            ) {
                entries.push(UninstallEntry {
                    uninstall_string,
                    display_version,
                });
            }
        }
        // SAFETY: `key` was opened above and is closed once.
        unsafe { RegCloseKey(key) };
        entries
    }

    /// The text value `value` of `key`'s subkey `subkey` (nul-terminated).
    fn string_value(key: HKEY, subkey: &[u16], value: &str) -> Option<String> {
        let value = wide(value);
        let mut size: u32 = 0;
        // SAFETY: both names are nul-terminated; with no buffer the call
        // only says how many bytes the value needs.
        let sized = unsafe {
            RegGetValueW(
                key,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if sized != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        let mut size = (buffer.len() * 2) as u32;
        // SAFETY: `buffer` holds `size` bytes.
        let read = unsafe {
            RegGetValueW(
                key,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if read != ERROR_SUCCESS {
            return None;
        }
        let text = &buffer[..(size as usize / 2).min(buffer.len())];
        let text = text.split(|&unit| unit == 0).next().unwrap_or_default();
        Some(String::from_utf16_lossy(text))
    }

    /// Runs `command` out of the caller's job and waits for it; inside the
    /// job when the job refuses to let it go.
    pub fn run_out_of_job(command: &mut Command) -> std::io::Result<ExitStatus> {
        command.creation_flags(CREATE_BREAKAWAY_FROM_JOB);
        match command.status() {
            Err(err) if err.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
                command.creation_flags(0);
                command.status()
            }
            status => status,
        }
    }
}

#[cfg(not(windows))]
mod system {
    use std::process::{Command, ExitStatus};

    use super::UninstallEntry;

    pub fn uninstall_entries() -> Vec<UninstallEntry> {
        Vec::new()
    }

    pub fn session_id() -> Option<u32> {
        None
    }

    pub fn run_out_of_job(command: &mut Command) -> std::io::Result<ExitStatus> {
        command.status()
    }
}

#[cfg(any(test, feature = "testkit"))]
impl super::FakeDesktop for Native {
    fn fake_install(&self, apps: &Path, _version: &str) {
        let install = Self::floti_install(apps);
        std::fs::create_dir_all(&install.path).expect("make the fake install folder");
        std::fs::write(Self::program(&install), b"fake app").expect("write the fake app");
        std::fs::write(Self::uninstaller(&install), b"fake uninstaller")
            .expect("write the fake uninstaller");
    }

    fn fake_program(&self, apps: &Path) -> PathBuf {
        Self::program(&Self::floti_install(apps))
    }

    fn fake_release(&self, _work: &Path, version: &str, installer: &Path) -> (String, Vec<u8>) {
        (
            format!("{DESKTOP_NAME}-{version}-setup.exe"),
            std::fs::read(installer).expect("read the fake installer"),
        )
    }

    fn was_updated(&self, _apps: &Path, _version: &str, record: &Path) -> bool {
        let Ok(text) = std::fs::read_to_string(record) else {
            return false;
        };
        text.lines().any(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .is_ok_and(|run| run["args"] == serde_json::json!([SILENTLY]))
        })
    }
}
