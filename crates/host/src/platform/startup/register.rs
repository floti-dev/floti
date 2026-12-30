//! Registering a start-at-sign-in definition with the OS's per-user
//! mechanism, and starting the host through it, for `floti setup`. Windows
//! registers nothing for it ([`HostStart::WhenNeeded`]); the task that
//! starts a host at its desktop for `floti connect` is
//! [`at_desktop`](super::at_desktop)'s.
//!
//! - The LaunchAgent: the property list goes in `~/Library/LaunchAgents`,
//!   replacing the one there. When this user's GUI domain (`gui/<uid>`)
//!   exists, launchd is given it (`launchctl bootstrap`, after `bootout` when
//!   a different definition was loaded) and asked to start it
//!   (`launchctl kickstart`, which leaves a running host running). With no
//!   GUI domain launchd loads it at the next sign-in. Before a loaded agent
//!   is booted out, which ends the host it runs, the running host is asked
//!   to hand its sessions to its keeper and exit ([`HostHandOver`]), and the
//!   bootout waits for that; the host the new agent starts takes the keeper
//!   back, so replacing the agent ends no session.
//! - The systemd user unit: the unit file goes in `~/.config/systemd/user`,
//!   replacing the one there, and the user's own service manager reloads,
//!   enables and starts it (`systemctl --user`). First, on a server, lingering
//!   is turned on for the user ([`Linger`]), so the user's service manager,
//!   and the host with it, runs from boot with nobody signed in. A server is
//!   a computer whose default target (`systemctl get-default`) is not
//!   `graphical.target`, or one where that cannot be told; a computer that
//!   boots to a desktop keeps lingering as it is, so its host runs in the
//!   desktop session with the desktop's environment (design A3).
//!   `floti setup --linger` and `--no-linger` choose either way. Lingering is
//!   turned on with the user's own `loginctl enable-linger`, never through
//!   sudo or as root, and only once `loginctl show-user` says it is off; it
//!   is never turned off. When loginctl refuses, nothing is written,
//!   registered or started. A changed unit is only reloaded: `start` leaves
//!   a running host running, so there is nothing to hand over.
//!
//! Every step is one OS command run through a [`SignInSystem`], never a
//! shell, and nothing asks for admin rights or touches a system folder or a
//! system service. The host is started by the mechanism, in the user's
//! signed-in session, never as a child of the process that registered it,
//! so a setup run over ssh never leaves a host under ssh. Each entry has
//! one fixed name, so running setup again replaces it and never adds a
//! second.
//!
//! `floti uninstall` takes each entry out again ([`unregister`]) through the
//! same mechanism, and never turns lingering off.
//!
//! On Windows an earlier floti registered the logon task "Floti host" with
//! Task Scheduler, from XML it kept under the data folder. `floti setup`,
//! `floti update`, the host's own start and `floti uninstall` delete it
//! ([`remove_leftover_task`], [`leftovers_line`]):
//! `schtasks /Delete` when `schtasks /Query` lists it, and the XML with its
//! folder. Deleting a task never ends what it started, so the host it
//! started runs on until it next restarts; nothing here ends it.
//!
//! Every mechanism is compiled on every OS and tested everywhere with a fake
//! system, like the generators.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use super::{HostStart, LeftoverTask, StartupDefinition, StartupKind};
use crate::platform::folders::{CONFIG_READ_ONLY_VAR, UserEnv};

/// One OS command: a program, found on `PATH`, and its arguments, run
/// without a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsCommand {
    pub program: String,
    pub args: Vec<OsString>,
}

impl OsCommand {
    pub(super) fn new(program: &str, args: &[&str]) -> Self {
        Self {
            program: program.to_owned(),
            args: args.iter().map(OsString::from).collect(),
        }
    }

    pub(super) fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// The command line, for a failure to name.
    pub fn described(&self) -> String {
        self.args
            .iter()
            .fold(self.program.clone(), |mut line, arg| {
                line.push(' ');
                line.push_str(&arg.to_string_lossy());
                line
            })
    }
}

/// How an OS command ended.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ran {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    /// The last line it wrote, standard error first, unedited.
    fn last_line(&self) -> Option<&str> {
        [&self.stderr, &self.stdout].into_iter().find_map(|text| {
            text.lines()
                .map(str::trim_end)
                .rfind(|line| !line.trim().is_empty())
        })
    }
}

/// What registering asks of the OS. [`NativeSystem`] runs the real commands;
/// a test gives a fake that records them.
pub trait SignInSystem {
    /// Runs `command` to its end and says how it ended.
    fn run(&self, command: &OsCommand) -> io::Result<Ran>;

    /// Whether this user has a desktop session on this computer now, at the
    /// console or over remote desktop, connected or not. Windows answers it;
    /// registering asks nothing of it.
    fn desktop_session(&self) -> io::Result<bool>;

    /// Whether this process runs inside a WSL distro, where systemd may not
    /// be running at all. Asked only for the user unit.
    fn inside_wsl(&self) -> bool {
        false
    }

    /// The SID of the user this process runs as, for a task to name. Only
    /// Windows has one.
    fn user_sid(&self) -> io::Result<String> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Whether the user's systemd service manager answers here: `systemctl
/// --user show-environment` succeeds. In a WSL distro that runs no systemd
/// it fails, and no unit would ever be started.
pub fn user_manager_answers(system: &dyn SignInSystem) -> bool {
    system
        .run(&OsCommand::new(
            "systemctl",
            &["--user", "show-environment"],
        ))
        .is_ok_and(|ran| ran.success)
}

/// The real OS: commands run windowless with no standard input.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeSystem;

impl SignInSystem for NativeSystem {
    fn run(&self, command: &OsCommand) -> io::Result<Ran> {
        use crate::platform::launcher::{Native as NativeLauncher, ProgramLauncher};
        let mut process = std::process::Command::new(&command.program);
        process
            .args(&command.args)
            .stdin(std::process::Stdio::null());
        NativeLauncher.windowless(&mut process);
        let output = process.output()?;
        Ok(Ran {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn desktop_session(&self) -> io::Result<bool> {
        super::signin::desktop_session()
    }

    fn inside_wsl(&self) -> bool {
        use crate::platform::folders::UserEnv;
        use crate::platform::wsl::{Native as NativeWsl, WslSide};
        NativeWsl.inside(&UserEnv::from_process())
    }

    fn user_sid(&self) -> io::Result<String> {
        super::signin::user_sid()
    }
}

/// The host running on this user's folders, as registering meets it before
/// it replaces the definition its service manager runs it by. Setup gives
/// the host on this computer; a test gives a fake that records the ask.
pub trait HostHandOver {
    /// Asks a running host to let go of its session keeper and exit, as a
    /// restart for an update does, and waits until it has exited. `Err` is
    /// the one line to say when a host answered but could not be seen to
    /// exit, or could not be asked.
    fn hand_over(&self) -> Result<HandedOver, String>;
}

/// What [`HostHandOver::hand_over`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandedOver {
    /// No host answered: there was nothing to hand over.
    NoHost,
    /// A host handed its sessions to its keeper and has exited.
    Exited,
}

/// Where registering left the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Started {
    /// Registered, and started in the user's signed-in session.
    Running,
    /// Registered and started by a service manager that keeps running with
    /// nobody signed in: the systemd user unit with lingering on.
    KeepsRunning,
    /// Registered; nobody is signed in, so it starts at the next sign-in.
    AtNextSignIn,
}

/// Whether setup turns lingering on for the systemd user unit, so the host
/// runs with nobody signed in. Only the user unit asks; the LaunchAgent has
/// no such thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Linger {
    /// On for a server, as it is on a computer that boots to a desktop: what
    /// setup does with no flag, and what the desktop's install runs.
    #[default]
    ByComputer,
    /// On, whatever the computer boots to (`floti setup --linger`).
    On,
    /// As it is, never asked about or changed (`floti setup --no-linger`).
    AsItIs,
}

/// The default target of a computer that boots to a desktop.
pub const DESKTOP_TARGET: &str = "graphical.target";

/// The folder under the data folder an earlier floti kept its logon task's
/// XML in.
pub const TASK_FILE_FOLDER: &str = "startup";

/// Where `definition`'s file is written, under `home`.
pub fn definition_file(definition: &StartupDefinition, home: &Path) -> PathBuf {
    definition
        .user_folder
        .split('/')
        .fold(home.to_path_buf(), |path, part| path.join(part))
        .join(&definition.file_name)
}

/// Where an earlier floti kept `task`'s XML, under `data`.
pub fn leftover_task_file(task: &LeftoverTask, data: &Path) -> PathBuf {
    data.join(TASK_FILE_FOLDER).join(task.file_name)
}

/// What [`remove_leftover_task`] found there and took out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeftoverRemoved {
    /// The task, from Task Scheduler.
    pub task: bool,
    /// Its XML, from the data folder.
    pub file: bool,
}

impl LeftoverRemoved {
    /// Whether anything was there.
    pub fn any(self) -> bool {
        self.task || self.file
    }
}

/// Takes out what an earlier floti registered that `start` no longer does,
/// for `floti setup` and `floti update`, and answers what was there: on
/// Windows the logon task and its XML ([`remove_leftover_task`]); nothing
/// where the host starts at sign-in, whose entry setup replaces.
pub fn remove_leftovers(
    system: &dyn SignInSystem,
    start: &HostStart,
    data: &Path,
) -> Result<LeftoverRemoved, String> {
    match start {
        HostStart::AtSignIn(_) => Ok(LeftoverRemoved::default()),
        HostStart::WhenNeeded { leftover } => remove_leftover_task(system, leftover, data),
    }
}

/// What `floti setup`, `floti update` and a host's start say once they have
/// taken out what an earlier floti registered that `start` does not
/// ([`remove_leftovers`]): on Windows the logon task "Floti host" and its
/// XML. `None` when there was nothing. A failure is a warning naming the
/// command that deletes it, and fails nothing: a cleanup never fails an
/// install, an update or a start.
pub fn leftovers_line(system: &dyn SignInSystem, start: &HostStart, data: &Path) -> Option<String> {
    let HostStart::WhenNeeded { leftover } = start else {
        return None;
    };
    match remove_leftovers(system, start, data) {
        Ok(LeftoverRemoved {
            task: false,
            file: false,
        }) => None,
        Ok(LeftoverRemoved { task: true, .. }) => Some(format!(
            "Deleted the logon task \"{}\" an earlier floti registered; the Floti host starts when Floti or a connection needs it.",
            leftover.name
        )),
        Ok(LeftoverRemoved {
            task: false,
            file: true,
        }) => Some(format!(
            "Deleted {}, the XML of the logon task \"{}\" an earlier floti registered, whose task was gone already.",
            leftover_task_file(leftover, data).display(),
            leftover.name
        )),
        Err(why) => Some(format!(
            "Warning: the logon task \"{}\" an earlier floti registered was not deleted ({}); schtasks /Delete /TN \"{}\" /F deletes it.",
            leftover.name,
            why.replace(['\r', '\n'], " "),
            leftover.name
        )),
    }
}

/// [`leftovers_line`] at a host's start, for the user `env` describes: a
/// host updated in the background relaunches on the new floti and runs no
/// setup, and the desktop app then finds floti current and runs none
/// either, so the host takes out what an earlier floti registered itself.
/// A host started with [`CONFIG_READ_ONLY_VAR`] set (a development or check
/// run beside the installed Floti) leaves the computer's entries alone and
/// asks nothing.
pub fn leftovers_at_start(
    system: &dyn SignInSystem,
    start: &HostStart,
    data: &Path,
    env: &UserEnv,
) -> Option<String> {
    if env.var(CONFIG_READ_ONLY_VAR).is_some() {
        return None;
    }
    leftovers_line(system, start, data)
}

/// Deletes `task` from Task Scheduler when `schtasks /Query` lists it, then
/// its XML under `data` and that file's folder once it is empty, and
/// answers which of them was there. Never `schtasks /End`: a host the task
/// started runs on. `Err` is the one line to say: the last line the failing
/// command wrote, unedited, or why the file could not be removed.
pub fn remove_leftover_task(
    system: &dyn SignInSystem,
    task: &LeftoverTask,
    data: &Path,
) -> Result<LeftoverRemoved, String> {
    let listed = must(
        system,
        &OsCommand::new("schtasks", &["/Query", "/FO", "CSV", "/NH"]),
    )?;
    let registered = lists_task(&listed.stdout, task.name);
    if registered {
        must(
            system,
            &OsCommand::new("schtasks", &["/Delete", "/TN", task.name, "/F"]),
        )?;
    }
    let file = leftover_task_file(task, data);
    let written = remove_file(&file)?;
    if let Some(folder) = file.parent() {
        // Only when empty: the folder holds nothing else of floti's.
        let _ = std::fs::remove_dir(folder);
    }
    Ok(LeftoverRemoved {
        task: registered,
        file: written,
    })
}

/// Writes `definition` where its OS reads it, replacing what was there,
/// registers it with the OS's per-user mechanism, and starts the host
/// through that mechanism when the user is signed in. For the user unit,
/// lingering is settled first, as `linger` says, so a refusal leaves the
/// unit there as it was. A loaded LaunchAgent that changed is replaced only
/// once `host` has handed its sessions over, and a hand-over that fails
/// writes and replaces nothing. `Err` is the one line to say: the last line
/// the failing command wrote, unedited, or why the file could not be written
/// or the host not handed over.
pub fn register_and_start(
    system: &dyn SignInSystem,
    host: &dyn HostHandOver,
    definition: &StartupDefinition,
    home: &Path,
    linger: Linger,
) -> Result<Started, String> {
    let lingering = match definition.kind {
        StartupKind::SystemdUserUnit => settle_lingering(system, linger)?,
        StartupKind::LaunchAgent => false,
    };
    let file = definition_file(definition, home);
    let bytes = definition.file_bytes();
    let changed = std::fs::read(&file).ok().as_deref() != Some(bytes.as_slice());
    match definition.kind {
        StartupKind::LaunchAgent => launch_agent(system, host, definition, &file, &bytes, changed),
        StartupKind::SystemdUserUnit => {
            write_file(&file, &bytes)?;
            user_unit(system, definition, lingering)
        }
    }
}

fn launch_agent(
    system: &dyn SignInSystem,
    host: &dyn HostHandOver,
    definition: &StartupDefinition,
    file: &Path,
    bytes: &[u8],
    changed: bool,
) -> Result<Started, String> {
    // No GUI domain: nobody is signed in at the screen, and launchd loads the
    // agent from the folder at the next sign-in.
    let Some(domain) = gui_domain(system)? else {
        write_file(file, bytes)?;
        return Ok(Started::AtNextSignIn);
    };
    let service = format!("{domain}/{}", definition.name);
    let loaded = ran(system, &OsCommand::new("launchctl", &["print", &service]))?.success;
    // launchd keeps the definition it loaded; a changed one is loaded afresh.
    // Unchanged, the agent is left as it is, a running host too.
    let reload = loaded && changed;
    if reload {
        // Booting the agent out sends its host SIGTERM and kills what is
        // left in the job's process group. The host hands its sessions to
        // its keeper, which runs in a session of its own, and has exited
        // before the bootout, so the host the new agent starts takes them
        // back.
        host.hand_over().map_err(|why| {
            format!(
                "the running host did not hand its sessions over, so the LaunchAgent was not replaced: {why}"
            )
        })?;
    }
    write_file(file, bytes)?;
    if reload {
        must(system, &OsCommand::new("launchctl", &["bootout", &service]))?;
    }
    if !loaded || changed {
        must(
            system,
            &OsCommand::new("launchctl", &["bootstrap", &domain]).arg(file),
        )?;
    }
    must(
        system,
        &OsCommand::new("launchctl", &["kickstart", &service]),
    )?;
    Ok(Started::Running)
}

/// This user's GUI domain on macOS (`gui/<uid>`), asked of launchd with
/// `launchctl print`, when it has one: someone is signed in at the Mac's
/// screen. `None` when launchd has none; an error when the user's id or
/// launchd could not be asked.
pub fn gui_domain(system: &dyn SignInSystem) -> Result<Option<String>, String> {
    let domain = format!("gui/{}", user_id(system)?);
    let answered = ran(system, &OsCommand::new("launchctl", &["print", &domain]))?;
    Ok(answered.success.then_some(domain))
}

/// This user's numeric id, from `id -u`.
fn user_id(system: &dyn SignInSystem) -> Result<String, String> {
    let uid = must(system, &OsCommand::new("id", &["-u"]))?;
    let uid = uid.stdout.trim();
    if uid.is_empty() || !uid.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("`id -u` answered {uid:?}, which is not a user id"));
    }
    Ok(uid.to_owned())
}

/// Settles lingering for the user unit as `linger` says, and answers whether
/// it is on: whether the user's service manager, and the host it starts,
/// keeps running with nobody signed in.
///
/// Turning it on is the user's own `loginctl enable-linger`, which names no
/// user and so acts on the caller, after `loginctl show-user <uid>` says it
/// is off. On a computer whose loginctl refuses (its policy lets only an
/// administrator turn lingering on) it fails with loginctl's last line,
/// unedited, and the line that administrator runs.
fn settle_lingering(system: &dyn SignInSystem, linger: Linger) -> Result<bool, String> {
    let wanted = match linger {
        Linger::On => true,
        Linger::AsItIs => false,
        Linger::ByComputer => !boots_to_desktop(system),
    };
    if !wanted {
        return Ok(false);
    }
    let uid = user_id(system)?;
    let shown = system.run(&OsCommand::new(
        "loginctl",
        &["show-user", &uid, "--property=Linger", "--value"],
    ));
    // `show-user` fails for a user with no session and lingering off, and
    // where loginctl cannot be run the enable below says why: either way
    // lingering is not known to be on.
    if shown.is_ok_and(|shown| shown.success && shown.stdout.trim() == "yes") {
        return Ok(true);
    }
    let said = match system.run(&OsCommand::new("loginctl", &["enable-linger"])) {
        Ok(enabled) if enabled.success => return Ok(true),
        Ok(enabled) => enabled.last_line().map(str::to_owned).unwrap_or_else(|| {
            "loginctl enable-linger failed and wrote nothing on standard error".to_owned()
        }),
        Err(err) => format!("could not run loginctl: {err}"),
    };
    let user = system
        .run(&OsCommand::new("id", &["-un"]))
        .ok()
        .filter(|named| named.success)
        .map(|named| named.stdout.trim().to_owned())
        .filter(|name| !name.is_empty() && !name.contains(char::is_whitespace))
        .unwrap_or(uid);
    Err(linger_refused_line(&said, &user))
}

/// The one line setup fails with when lingering could not be turned on for
/// `user`: what loginctl said, unedited, then the fix. The fix says "there"
/// rather than "here": the line is mostly read on another computer, in the
/// desktop's add-a-host dialog, which shows it unedited.
pub fn linger_refused_line(said: &str, user: &str) -> String {
    format!(
        "could not turn on lingering, which keeps the host running with nobody signed in: {said}. Ask an administrator there to run sudo loginctl enable-linger {user}, then run floti setup again."
    )
}

/// Whether this computer boots to a desktop: its default target is
/// [`DESKTOP_TARGET`]. Where that cannot be told it is taken for a server.
fn boots_to_desktop(system: &dyn SignInSystem) -> bool {
    system
        .run(&OsCommand::new("systemctl", &["get-default"]))
        .is_ok_and(|target| target.success && target.stdout.trim() == DESKTOP_TARGET)
}

fn user_unit(
    system: &dyn SignInSystem,
    definition: &StartupDefinition,
    lingering: bool,
) -> Result<Started, String> {
    let unit = definition.name.as_str();
    must(
        system,
        &OsCommand::new("systemctl", &["--user", "daemon-reload"]),
    )?;
    must(
        system,
        &OsCommand::new("systemctl", &["--user", "enable", unit]),
    )?;
    // `start` leaves a running host running; a stopped one starts.
    must(
        system,
        &OsCommand::new("systemctl", &["--user", "start", unit]),
    )?;
    Ok(if lingering {
        Started::KeepsRunning
    } else {
        Started::Running
    })
}

/// Starts the host through `definition`'s service, as it is registered, for
/// `floti restart` where no host runs, and answers whether there was one to
/// start: not where nothing is registered, nor on a Mac with nobody signed in
/// at its screen. It writes and registers nothing.
///
/// # Errors
///
/// The last line the failing command wrote, unedited, or why it could not be
/// told what is registered.
pub fn start_registered(
    system: &dyn SignInSystem,
    definition: &StartupDefinition,
    home: &Path,
) -> Result<bool, String> {
    if !is_registered(system, definition, home)? {
        return Ok(false);
    }
    match definition.kind {
        StartupKind::LaunchAgent => {
            let Some(domain) = gui_domain(system)? else {
                return Ok(false);
            };
            let service = format!("{domain}/{}", definition.name);
            if !ran(system, &OsCommand::new("launchctl", &["print", &service]))?.success {
                must(
                    system,
                    &OsCommand::new("launchctl", &["bootstrap", &domain])
                        .arg(definition_file(definition, home)),
                )?;
            }
            must(
                system,
                &OsCommand::new("launchctl", &["kickstart", &service]),
            )?;
        }
        StartupKind::SystemdUserUnit => {
            must(
                system,
                &OsCommand::new("systemctl", &["--user", "start", &definition.name]),
            )?;
        }
    }
    Ok(true)
}

fn write_file(file: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|err| format!("could not make {}: {err}", folder.display()))?;
    }
    std::fs::write(file, bytes).map_err(|err| format!("could not write {}: {err}", file.display()))
}

/// Whether `definition` is registered with the OS's per-user mechanism, as
/// [`register_and_start`] registers it, looked at without changing anything:
///
/// - the LaunchAgent: its property list is in `~/Library/LaunchAgents`,
///   which launchd loads at each sign-in;
/// - the user unit: its unit file is in `~/.config/systemd/user` and
///   `systemctl --user is-enabled` says it is enabled.
///
/// `Ok(false)` is "not registered"; `Err` is why it could not be told: a
/// command that could not be run, a file that could not be read, or a
/// service manager that answered with no state.
pub fn is_registered(
    system: &dyn SignInSystem,
    definition: &StartupDefinition,
    home: &Path,
) -> Result<bool, String> {
    let name = definition.name.as_str();
    match definition.kind {
        StartupKind::LaunchAgent => file_there(&definition_file(definition, home)),
        StartupKind::SystemdUserUnit => {
            if !file_there(&definition_file(definition, home))? {
                return Ok(false);
            }
            let state = ran(
                system,
                &OsCommand::new("systemctl", &["--user", "is-enabled", name]),
            )?;
            if state.success {
                Ok(true)
            } else if !state.stdout.trim().is_empty() {
                // A state such as `disabled` or `masked`: there, not enabled.
                Ok(false)
            } else {
                Err(state.last_line().map_or_else(
                    || "systemctl --user is-enabled failed and wrote nothing".to_owned(),
                    str::to_owned,
                ))
            }
        }
    }
}

/// Takes `definition`'s entry out of the OS's per-user mechanism, as
/// [`register_and_start`] put it there, for `floti uninstall`, and answers
/// whether there was one. It is the explicit act, so it asks nothing.
///
/// - The LaunchAgent: when launchd has it loaded in the user's GUI domain,
///   `launchctl bootout` unloads it (which stops a host it runs); then its
///   property list goes from `~/Library/LaunchAgents`, so no later sign-in
///   loads it.
/// - The user unit: when its file or its link in `default.target.wants` is
///   there and the user's service manager answers, `systemctl --user disable
///   --now` disables and stops it, the file goes and the manager reloads.
///   Where the manager does not answer (a WSL distro without systemd, a login
///   with no user bus), the link and the file go by hand, which is what
///   `disable` removes. Lingering is never changed.
///
/// `Err` is the one line to say: the last line the failing command wrote,
/// unedited, or why a file could not be removed.
pub fn unregister(
    system: &dyn SignInSystem,
    definition: &StartupDefinition,
    home: &Path,
) -> Result<bool, String> {
    let name = definition.name.as_str();
    let file = definition_file(definition, home);
    match definition.kind {
        StartupKind::LaunchAgent => {
            let there = file_there(&file)?;
            let loaded = match gui_domain(system)? {
                Some(domain) => {
                    let service = format!("{domain}/{name}");
                    let loaded =
                        ran(system, &OsCommand::new("launchctl", &["print", &service]))?.success;
                    if loaded {
                        must(system, &OsCommand::new("launchctl", &["bootout", &service]))?;
                    }
                    loaded
                }
                None => false,
            };
            remove_file(&file)?;
            Ok(there || loaded)
        }
        StartupKind::SystemdUserUnit => {
            let wants = file
                .parent()
                .map(|folder| folder.join(WANTS_FOLDER).join(&definition.file_name));
            let linked = wants
                .as_deref()
                .is_some_and(|wants| std::fs::symlink_metadata(wants).is_ok());
            let unit_there = file_there(&file)?;
            if !unit_there && !linked {
                return Ok(false);
            }
            // systemctl refuses to disable a unit whose file is gone; its
            // link alone goes by hand.
            let managed = unit_there && user_manager_answers(system);
            if managed {
                must(
                    system,
                    &OsCommand::new("systemctl", &["--user", "disable", "--now", name]),
                )?;
            }
            if let Some(wants) = &wants {
                remove_file(wants)?;
            }
            remove_file(&file)?;
            if managed {
                must(
                    system,
                    &OsCommand::new("systemctl", &["--user", "daemon-reload"]),
                )?;
            }
            Ok(true)
        }
    }
}

/// The folder beside the user units that holds the link `systemctl --user
/// enable` makes for a unit wanted by `default.target`, as `floti.service`'s
/// `[Install]` section says.
pub const WANTS_FOLDER: &str = "default.target.wants";

/// Whether lingering is on for this user, as `loginctl show-user` says; not
/// when it says otherwise or cannot be asked. Read only, for `floti
/// uninstall` to say it left it on.
pub fn lingering_on(system: &dyn SignInSystem) -> bool {
    let Ok(uid) = user_id(system) else {
        return false;
    };
    system
        .run(&OsCommand::new(
            "loginctl",
            &["show-user", &uid, "--property=Linger", "--value"],
        ))
        .is_ok_and(|shown| shown.success && shown.stdout.trim() == "yes")
}

/// Removes `file`, a file or a link, and answers whether it was there.
pub(super) fn remove_file(file: &Path) -> Result<bool, String> {
    match std::fs::remove_file(file) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("could not remove {}: {err}", file.display())),
    }
}

/// Whether `listing`, schtasks' CSV rows with no header, holds the task in
/// the root folder named `name`: a row whose first field is `\<name>`.
pub fn lists_task(listing: &str, name: &str) -> bool {
    let wanted = format!("\\{name}");
    listing.lines().any(|row| {
        row.trim_start()
            .strip_prefix('"')
            .and_then(|rest| rest.split_once('"'))
            .is_some_and(|(task, _)| task.eq_ignore_ascii_case(&wanted))
    })
}

/// Whether `file` is there, or why that could not be told.
fn file_there(file: &Path) -> Result<bool, String> {
    match std::fs::metadata(file) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("could not look at {}: {err}", file.display())),
    }
}

/// Runs `command`; only not being able to run it at all is a failure.
fn ran(system: &dyn SignInSystem, command: &OsCommand) -> Result<Ran, String> {
    system
        .run(command)
        .map_err(|err| format!("could not run {}: {err}", command.program))
}

/// Runs `command`, which must succeed.
pub(super) fn must(system: &dyn SignInSystem, command: &OsCommand) -> Result<Ran, String> {
    let ran = ran(system, command)?;
    if ran.success {
        return Ok(ran);
    }
    Err(ran.last_line().map(str::to_owned).unwrap_or_else(|| {
        format!(
            "{} failed and wrote nothing on standard error",
            command.described()
        )
    }))
}
