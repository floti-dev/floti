//! Starting the host in the user's desktop session from a login outside it:
//! what `floti connect` does over SSH on a Windows PC its user is signed in
//! at ([`OnConnect::StartAtDesktop`](super::OnConnect::StartAtDesktop)).
//!
//! OpenSSH runs a login in session 0, and an administrator's elevated. Only
//! Task Scheduler starts a program in the same user's desktop session, not
//! elevated, without a password. So `floti connect` registers a task with no
//! trigger ([`task_xml`]), runs it, waits for the host to answer, and deletes
//! it whether or not the host did ([`start`]). Nothing starts the host at
//! sign-in. Deleting a task does not end what it started.
//!
//! The task runs `conhost.exe --headless <floti> start-host-at-desktop`: a
//! console program a task starts in the desktop session opens a terminal
//! window, and one `conhost.exe --headless` runs does not. That step
//! ([`run_step`]) starts `floti host` detached, as every start of a host
//! does, and ends, so no conhost stays beside the host.
//!
//! The host gets the desktop session's environment, never the login's. The
//! variables that say which folders floti uses ([`CARRIED`]) are the
//! exception: the step sets them as the login has them, so the host answers
//! where `floti connect` looks. They travel as one base64 word, which no
//! command line, XML or Task Scheduler's own substitution changes.
//!
//! `schtasks /Run` succeeds even when nothing starts, so only the host
//! answering says that it did.
//!
//! The task's XML stays in the data folder for as long as the task may
//! exist, and is its record: a connection cut before it deleted its task
//! leaves both, and the next `floti connect` and `floti uninstall` delete
//! them ([`remove_left`]). The name says which process registered it, so one
//! that is still starting a host is left alone.
//!
//! A build with the testkit never reaches Task Scheduler from here
//! ([`task_scheduler`]).

use std::ffi::OsString;
use std::future::Future;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use super::register::{OsCommand, SignInSystem, TASK_FILE_FOLDER, lists_task, must, remove_file};
use super::{SSH_VARS, xml_escape};
use crate::platform::folders::{
    CONFIG_DIR_VAR, CONFIG_READ_ONLY_VAR, DATA_DIR_VAR, LOG_DIR_VAR, RUNTIME_DIR_VAR, UserEnv,
};
use crate::platform::private_files::{Native as NativeFiles, PrivateFiles};
use crate::platform::process_tree::{Native as NativeTree, ProcessTree};

/// The subcommand the task runs, which nobody runs by hand.
pub const STEP: &str = "start-host-at-desktop";

/// What every task's name starts with. The process id of the `floti
/// connect` that registered it and a random part follow.
pub const TASK_PREFIX: &str = "Floti host start ";

/// The variables the host gets as the login has them: set where it sets
/// them, absent where it does not.
pub const CARRIED: [&str; 5] = [
    DATA_DIR_VAR,
    LOG_DIR_VAR,
    CONFIG_DIR_VAR,
    RUNTIME_DIR_VAR,
    CONFIG_READ_ONLY_VAR,
];

/// The Task Scheduler `floti connect` asks: this computer's.
#[cfg(not(any(test, feature = "testkit")))]
pub fn task_scheduler() -> super::register::NativeSystem {
    super::register::NativeSystem
}

/// The Task Scheduler `floti connect` asks in a build with the testkit,
/// which the crate's tests run as a program: none, so no test can register
/// a task on the computer that runs it.
#[cfg(any(test, feature = "testkit"))]
pub fn task_scheduler() -> NoTaskScheduler {
    NoTaskScheduler
}

/// A computer whose Task Scheduler cannot be reached.
#[cfg(any(test, feature = "testkit"))]
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTaskScheduler;

#[cfg(any(test, feature = "testkit"))]
impl SignInSystem for NoTaskScheduler {
    fn run(&self, _command: &OsCommand) -> std::io::Result<super::register::Ran> {
        Err(std::io::Error::other("a test build runs no OS command"))
    }

    fn desktop_session(&self) -> std::io::Result<bool> {
        Ok(true)
    }

    fn user_sid(&self) -> std::io::Result<String> {
        Ok("S-1-5-21-1-2-3-1001".to_owned())
    }
}

/// Starts the host whose binary is `program` in the user's desktop session,
/// and answers what `answered` does once it is there: the connection to the
/// host, or `None` when it did not answer in time. The task is deleted by
/// then, either way. `Err` is why no host answered, with no final stop.
pub async fn start<T>(
    system: &dyn SignInSystem,
    env: &UserEnv,
    program: &Path,
    data: &Path,
    answered: impl Future<Output = Option<T>>,
) -> Result<T, String> {
    let task = StartTask::run(system, env, program, data)?;
    let answer = answered.await;
    drop(task);
    answer.ok_or_else(|| "it did not answer in time".to_owned())
}

/// What `floti connect` says when no host came up at the desktop, for `why`,
/// in a login that must not start one itself: one sentence.
pub fn refusal(why: &str) -> String {
    format!(
        "the Floti host could not be started at that PC's desktop ({}), so open Floti on that PC.",
        why.trim_end().trim_end_matches('.')
    )
}

/// A registered task, deleted with its XML when dropped. One that Task
/// Scheduler will not delete keeps its XML, so the next connection tries
/// again.
struct StartTask<'a> {
    system: &'a dyn SignInSystem,
    name: String,
    file: PathBuf,
}

impl<'a> StartTask<'a> {
    /// Registers a task of this process's own and runs it.
    fn run(
        system: &'a dyn SignInSystem,
        env: &UserEnv,
        program: &Path,
        data: &Path,
    ) -> Result<Self, String> {
        let user = system
            .user_sid()
            .map_err(|err| format!("could not tell whose desktop it is: {err}"))?;
        let xml = task_xml(&user, program, &carried(env)?)?;
        let name = new_name()?;
        let file = data.join(TASK_FILE_FOLDER).join(format!("{name}.xml"));
        let create = OsCommand::new("schtasks", &["/Create", "/TN", &name, "/XML"]).arg(&file);
        let created = write_held(&file, &xml).and_then(|held| {
            let created = must(system, &create);
            drop(held);
            created
        });
        if let Err(why) = created {
            let _ = remove_file(&file);
            return Err(why);
        }
        let task = Self { system, name, file };
        must(
            system,
            &OsCommand::new("schtasks", &["/Run", "/TN", &task.name]),
        )?;
        Ok(task)
    }
}

impl Drop for StartTask<'_> {
    fn drop(&mut self) {
        if delete(self.system, &self.name).is_ok() {
            let _ = remove_file(&self.file);
        }
    }
}

/// Deletes every task a connection left, by the XML it kept under `data`,
/// but those whose `floti connect` is still `running`, and answers how many
/// there were. Asks Task Scheduler nothing when there is no XML, so every
/// connection can afford it. `Err` is the one line to say.
pub fn remove_left(
    system: &dyn SignInSystem,
    data: &Path,
    running: &dyn Fn(u32) -> bool,
) -> Result<usize, String> {
    let folder = data.join(TASK_FILE_FOLDER);
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Ok(0);
    };
    let left: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.path();
            let name = file.file_name()?.to_str()?.strip_suffix(".xml")?.to_owned();
            (!running(registered_by(&name)?)).then_some((name, file))
        })
        .collect();
    if left.is_empty() {
        return Ok(0);
    }
    let listed = must(
        system,
        &OsCommand::new("schtasks", &["/Query", "/FO", "CSV", "/NH"]),
    )?;
    let mut deleted = 0;
    for (name, file) in left {
        if lists_task(&listed.stdout, &name) {
            delete(system, &name)?;
            deleted += 1;
        }
        remove_file(&file)?;
    }
    Ok(deleted)
}

/// Whether process `pid` may still be running: one the OS would not tell of
/// counts as running, so its task is left alone.
pub fn may_run(pid: u32) -> bool {
    NativeTree.is_alive(pid) != floti_protocol::Knowable::Known(false)
}

fn delete(system: &dyn SignInSystem, name: &str) -> Result<(), String> {
    must(
        system,
        &OsCommand::new("schtasks", &["/Delete", "/TN", name, "/F"]),
    )
    .map(drop)
}

fn new_name() -> Result<String, String> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(|err| format!("the OS gave no random bytes: {err}"))?;
    Ok(format!(
        "{TASK_PREFIX}{}-{:016x}",
        std::process::id(),
        u64::from_ne_bytes(random)
    ))
}

/// The process that registered the task `name`, or `None` for a name
/// [`new_name`] does not make.
fn registered_by(name: &str) -> Option<u32> {
    let (pid, random) = name.strip_prefix(TASK_PREFIX)?.split_once('-')?;
    let hex = random.len() == 16 && random.bytes().all(|byte| byte.is_ascii_hexdigit());
    let digits = pid.bytes().all(|byte| byte.is_ascii_digit());
    (hex && digits).then(|| pid.parse().ok())?
}

/// Writes `text` as `schtasks /Create /XML` reads it, UTF-16 with a byte
/// order mark, and answers the file held ([`held`]) until Task Scheduler has
/// read it.
fn write_held(file: &Path, text: &str) -> Result<std::fs::File, String> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|err| format!("could not create {}: {err}", folder.display()))?;
    }
    let bytes: Vec<u8> = std::iter::once(0xfeff)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    NativeFiles
        .write(file, &bytes)
        .map_err(|err| err.to_string())?;
    held(file, &bytes)
}

/// `file` open so that on Windows nothing can change, replace or delete it
/// meanwhile, once it is seen to hold `bytes`: a program of the user's that
/// is not elevated may write in the data folder, and an elevated login
/// registers what the file says.
fn held(file: &Path, bytes: &[u8]) -> Result<std::fs::File, String> {
    let mut found = Vec::new();
    let held = super::signin::open_unchanging(file)
        .and_then(|mut held| held.read_to_end(&mut found).map(|_| held))
        .map_err(|err| format!("could not read {}: {err}", file.display()))?;
    if found != bytes {
        return Err(format!("{} was changed before it was read", file.display()));
    }
    Ok(held)
}

/// The task for the user whose SID is `user`: no trigger, their desktop
/// session's token and never an elevated one, at normal priority (a task's
/// own default is below it, and everything the host starts would inherit
/// it), on battery too and with no time limit. The user may delete it from
/// any login of theirs, an elevated one's task included.
fn task_xml(user: &str, program: &Path, carried: &str) -> Result<String, String> {
    let mut arguments = format!("--headless {} {STEP}", quoted(program)?);
    if !carried.is_empty() {
        arguments.push(' ');
        arguments.push_str(carried);
    }
    let user = xml_escape(user);
    let arguments = xml_escape(&arguments);
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <SecurityDescriptor>D:(A;;FA;;;{user})(A;;FA;;;BA)(A;;FA;;;SY)</SecurityDescriptor>
  </RegistrationInfo>
  <Triggers />
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>%SystemRoot%\System32\conhost.exe</Command>
      <Arguments>{arguments}</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    ))
}

/// `program` as one word of the task's arguments, in double quotes. Refused
/// where it would not arrive as it is: Task Scheduler puts a variable's
/// value in place of `%NAME%` and an argument's in place of `$(Arg0)`.
fn quoted(program: &Path) -> Result<String, String> {
    let refused = || format!("a task cannot name {}", program.display());
    let text = program.to_str().ok_or_else(refused)?;
    if text.contains('"')
        || text.contains("$(")
        || text.matches('%').count() > 1
        || text.chars().any(char::is_control)
    {
        return Err(refused());
    }
    Ok(format!("\"{text}\""))
}

/// The [`CARRIED`] variables `env` sets, as the step's one argument, or
/// nothing when it sets none.
pub fn carried(env: &UserEnv) -> Result<String, String> {
    let set = CARRIED
        .iter()
        .filter_map(|name| env.var(name).map(|value| (name, value)))
        .map(|(name, value)| {
            value
                .to_str()
                .map(|value| format!("{name}={value}"))
                .ok_or_else(|| format!("{name} is not valid Unicode"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(URL_SAFE_NO_PAD.encode(set.join("\0")))
}

/// What [`carried`] made `word` from, or `None` for anything else.
fn uncarried(word: &str) -> Option<Vec<(&'static str, OsString)>> {
    let text = String::from_utf8(URL_SAFE_NO_PAD.decode(word).ok()?).ok()?;
    text.split('\0')
        .map(|entry| {
            let (name, value) = entry.split_once('=')?;
            let name = CARRIED.into_iter().find(|known| *known == name)?;
            Some((name, OsString::from(value)))
        })
        .collect()
}

/// `floti start-host-at-desktop [<carried>]`, what the task runs in the
/// desktop session: starts `floti host`, this executable, detached, from the
/// user's home folder and with the [`CARRIED`] variables as the login had
/// them. Its exit status is 0 once the host is started, 1 when it could not
/// be and 2 for a command line [`task_xml`] does not write, which starts
/// nothing. Called by `main` before it starts any thread.
pub fn run_step(args: &[String]) -> u8 {
    let set = match args {
        [] => Some(Vec::new()),
        [word] => uncarried(word),
        _ => None,
    };
    let Some(set) = set else {
        return 2;
    };
    for name in CARRIED {
        // SAFETY: this process has only its main thread, so nothing reads
        // the environment meanwhile.
        unsafe { std::env::remove_var(name) };
    }
    for (name, value) in set {
        // SAFETY: as above.
        unsafe { std::env::set_var(name, value) };
    }
    // A task starts in the system folder, which the host would keep as its
    // own.
    if let Some(home) = std::env::home_dir() {
        let _ = std::env::set_current_dir(home);
    }
    let started = std::env::current_exe()
        .and_then(|floti| NativeTree.start_detached(&floti, &["host"], &SSH_VARS));
    match started {
        Ok(_) => 0,
        Err(err) => {
            eprintln!("floti {STEP}: could not start the Floti host: {err}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::path::{Path, PathBuf};

    use super::super::register::{OsCommand, Ran, SignInSystem};
    use super::*;
    use crate::testkit::TestDirs;

    const FLOTI: &str = r"C:\Users\Zoë O'Neil & co\floti.exe";
    const SID: &str = "S-1-5-21-7-8-9-1001";

    /// A Task Scheduler that keeps the tasks it is given, by name and XML.
    #[derive(Default)]
    struct FakeTasks {
        tasks: RefCell<Vec<(String, String)>>,
        ran: RefCell<Vec<&'static str>>,
        /// The step it refuses, such as `/Run`.
        refuses: Cell<Option<&'static str>>,
        /// The XML of the last task it was given.
        xml: RefCell<String>,
    }

    impl FakeTasks {
        fn refusing(step: &'static str) -> Self {
            let tasks = Self::default();
            tasks.refuses.set(Some(step));
            tasks
        }

        fn names(&self) -> Vec<String> {
            let tasks = self.tasks.borrow();
            tasks.iter().map(|(name, _)| name.clone()).collect()
        }
    }

    impl SignInSystem for FakeTasks {
        fn run(&self, command: &OsCommand) -> io::Result<Ran> {
            assert_eq!(command.program, "schtasks");
            let args: Vec<&str> = command
                .args
                .iter()
                .map(|arg| arg.to_str().unwrap())
                .collect();
            let step = ["/Create", "/Run", "/Query", "/Delete"]
                .into_iter()
                .find(|step| *step == args[0])
                .expect("a step it knows");
            self.ran.borrow_mut().push(step);
            if self.refuses.get() == Some(step) {
                return Ok(Ran {
                    stderr: "ERROR: Access is denied.\r\n".to_owned(),
                    ..Ran::default()
                });
            }
            let mut stdout = String::new();
            match args[..] {
                ["/Create", "/TN", name, "/XML", file] => {
                    let bytes = std::fs::read(file).unwrap();
                    // Held while Task Scheduler reads it.
                    if cfg!(windows) {
                        assert!(std::fs::write(file, "<Task/>").is_err());
                        assert!(std::fs::rename(file, format!("{file}.old")).is_err());
                        assert!(std::fs::remove_file(file).is_err());
                    }
                    let units: Vec<u16> = bytes
                        .chunks(2)
                        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                        .collect();
                    assert_eq!(units[0], 0xfeff, "a byte order mark");
                    let xml = String::from_utf16(&units[1..]).unwrap();
                    self.xml.replace(xml.clone());
                    self.tasks.borrow_mut().push((name.to_owned(), xml));
                }
                ["/Run", "/TN", name] => assert_eq!(self.names(), [name]),
                ["/Query", "/FO", "CSV", "/NH"] => {
                    for name in self.names() {
                        stdout.push_str(&format!("\"\\{name}\",\"N/A\",\"Ready\"\r\n"));
                    }
                }
                ["/Delete", "/TN", name, "/F"] => {
                    self.tasks.borrow_mut().retain(|(known, _)| known != name);
                }
                _ => panic!("ran schtasks {args:?}"),
            }
            Ok(Ran {
                success: true,
                stdout,
                stderr: String::new(),
            })
        }

        fn desktop_session(&self) -> io::Result<bool> {
            Ok(true)
        }

        fn user_sid(&self) -> io::Result<String> {
            Ok(SID.to_owned())
        }
    }

    fn env(vars: &[(&str, &str)]) -> UserEnv {
        UserEnv {
            home: None,
            vars: vars
                .iter()
                .map(|(name, value)| ((*name).into(), (*value).into()))
                .collect(),
        }
    }

    /// The XML files under `data`, by name.
    fn records(data: &Path) -> Vec<String> {
        std::fs::read_dir(data.join(TASK_FILE_FOLDER))
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn record(data: &Path, name: &str) -> PathBuf {
        let file = data.join(TASK_FILE_FOLDER).join(format!("{name}.xml"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "<Task/>").unwrap();
        file
    }

    async fn start_with(
        tasks: &FakeTasks,
        dirs: &TestDirs,
        answer: Option<u8>,
    ) -> Result<u8, String> {
        let answered = async {
            // The task and its record are there while the host is awaited.
            assert_eq!(tasks.names().len(), 1);
            assert_eq!(records(&dirs.data), [format!("{}.xml", tasks.names()[0])]);
            answer
        };
        start(tasks, &env(&[]), Path::new(FLOTI), &dirs.data, answered).await
    }

    #[tokio::test]
    async fn the_task_is_registered_run_and_deleted_whether_or_not_the_host_answers() {
        for (answer, said) in [
            (Some(7), Ok(7)),
            (None, Err("it did not answer in time".to_owned())),
        ] {
            let (tasks, dirs) = (FakeTasks::default(), TestDirs::new());
            assert_eq!(start_with(&tasks, &dirs, answer).await, said);
            assert_eq!(*tasks.ran.borrow(), ["/Create", "/Run", "/Delete"]);
            assert!(tasks.names().is_empty());
            assert!(records(&dirs.data).is_empty());
        }
    }

    #[tokio::test]
    async fn a_step_task_scheduler_refuses_is_said_and_leaves_no_task() {
        for (step, ran) in [
            ("/Create", &["/Create"][..]),
            ("/Run", &["/Create", "/Run", "/Delete"][..]),
        ] {
            let (tasks, dirs) = (FakeTasks::refusing(step), TestDirs::new());
            let never = async { unreachable!("waited for a host nothing started") };
            let said: Result<u8, String> =
                start(&tasks, &env(&[]), Path::new(FLOTI), &dirs.data, never).await;
            assert_eq!(said, Err("ERROR: Access is denied.".to_owned()));
            assert_eq!(*tasks.ran.borrow(), ran);
            assert!(tasks.names().is_empty());
            assert!(records(&dirs.data).is_empty(), "{step}");
        }
        assert_eq!(
            refusal("ERROR: Access is denied."),
            "the Floti host could not be started at that PC's desktop (ERROR: Access is denied), so open Floti on that PC."
        );
    }

    #[tokio::test]
    async fn a_task_that_would_not_be_deleted_goes_with_the_next_connection() {
        let (tasks, dirs) = (FakeTasks::refusing("/Delete"), TestDirs::new());
        assert_eq!(start_with(&tasks, &dirs, Some(7)).await, Ok(7));
        assert_eq!(records(&dirs.data).len(), 1, "its record stays");
        tasks.refuses.set(None);
        // While the connection that registered it runs, it is that one's.
        let this_process = |pid| pid == std::process::id();
        assert_eq!(remove_left(&tasks, &dirs.data, &this_process), Ok(0));
        assert_eq!(tasks.names().len(), 1);
        assert_eq!(remove_left(&tasks, &dirs.data, &|_| false), Ok(1));
        assert!(tasks.names().is_empty());
        assert!(records(&dirs.data).is_empty());
    }

    #[test]
    fn what_a_cut_connection_left_is_found_by_its_record_and_nothing_else_is_touched() {
        let (tasks, dirs) = (FakeTasks::default(), TestDirs::new());
        assert_eq!(remove_left(&tasks, &dirs.data, &|_| false), Ok(0));
        // Names no connection makes, an earlier floti's logon task among them.
        for name in [
            "Floti host",
            "Floti host start 12",
            "Floti host start 12-zz",
            "Floti host start +2-0123456789abcdef",
        ] {
            record(&dirs.data, name);
        }
        assert_eq!(remove_left(&tasks, &dirs.data, &|_| false), Ok(0));
        assert!(tasks.ran.borrow().is_empty(), "nothing to ask about");
        assert_eq!(records(&dirs.data).len(), 4);

        // Cut before the task was registered: the record alone goes.
        let cut = record(&dirs.data, "Floti host start 12-0123456789abcdef");
        assert_eq!(remove_left(&tasks, &dirs.data, &|_| false), Ok(0));
        assert_eq!(*tasks.ran.borrow(), ["/Query"]);
        assert!(!cut.exists());

        // A task Task Scheduler will not delete keeps its record.
        let refusing = FakeTasks::refusing("/Delete");
        let name = "Floti host start 12-0123456789abcdef";
        refusing
            .tasks
            .borrow_mut()
            .push((name.to_owned(), String::new()));
        let kept = record(&dirs.data, name);
        assert_eq!(
            remove_left(&refusing, &dirs.data, &|_| false),
            Err("ERROR: Access is denied.".to_owned())
        );
        assert!(kept.exists());
    }

    #[test]
    fn the_task_has_no_trigger_no_elevation_no_limits_and_normal_priority() {
        let xml = task_xml(SID, Path::new(FLOTI), "").unwrap();
        for part in [
            "<Triggers />",
            "<UserId>S-1-5-21-7-8-9-1001</UserId>",
            "<LogonType>InteractiveToken</LogonType>",
            "<RunLevel>LeastPrivilege</RunLevel>",
            "<Priority>4</Priority>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            r"<Command>%SystemRoot%\System32\conhost.exe</Command>",
        ] {
            assert!(xml.contains(part), "no {part} in:\n{xml}");
        }
    }

    /// The folder overrides, which hold what a path may and what XML, a
    /// command line and Task Scheduler each read as their own.
    #[tokio::test]
    async fn folders_with_spaces_accents_and_marks_reach_the_step_as_the_login_had_them() {
        let set = [
            (DATA_DIR_VAR, r"D:\Zoë's & <data> %PATH% $(Arg0)\"),
            (RUNTIME_DIR_VAR, r"D:\日本 語\run"),
            (CONFIG_READ_ONLY_VAR, "1"),
        ];
        let mut login = env(&set);
        login
            .vars
            .insert("SSH_CONNECTION".into(), "192.0.2.1".into());
        let (tasks, dirs) = (FakeTasks::default(), TestDirs::new());
        let answered = async { Some(()) };
        start(&tasks, &login, Path::new(FLOTI), &dirs.data, answered)
            .await
            .unwrap();
        let xml = tasks.xml.borrow();
        let arguments = xml
            .split_once("<Arguments>")
            .and_then(|(_, rest)| rest.split_once("</Arguments>"))
            .unwrap()
            .0;
        let (before, word) = arguments.rsplit_once(' ').unwrap();
        assert_eq!(
            before,
            r"--headless &quot;C:\Users\Zoë O&apos;Neil &amp; co\floti.exe&quot; start-host-at-desktop"
        );
        assert!(
            word.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte)),
            "{word}"
        );
        assert_eq!(
            uncarried(word).unwrap(),
            set.map(|(name, value)| (name, OsString::from(value)))
        );
    }

    #[test]
    fn a_program_a_task_would_change_is_refused_and_one_percent_sign_is_not() {
        for changed in [r"C:\%TEMP%\floti.exe", r"C:\$(Arg0)\floti.exe", "C:\\a\"b"] {
            assert!(quoted(Path::new(changed)).is_err(), "{changed}");
        }
        assert_eq!(
            quoted(Path::new(r"C:\100% mine\floti.exe")).unwrap(),
            r#""C:\100% mine\floti.exe""#
        );
    }

    #[test]
    fn a_file_swapped_before_it_is_held_is_not_registered() {
        let dirs = TestDirs::new();
        let file = record(&dirs.data, "Floti host start 12-0123456789abcdef");
        assert!(held(&file, b"<Task/>").is_ok());
        let why = held(&file, b"<Task>mine</Task>").unwrap_err();
        assert!(why.ends_with("was changed before it was read"), "{why}");
    }

    /// Before it changes this process's environment or starts anything.
    #[test]
    fn the_step_starts_nothing_for_a_command_line_no_task_has() {
        let other = URL_SAFE_NO_PAD.encode("PATH=C:\\elsewhere");
        for args in [vec!["not base64!"], vec![&other], vec!["", ""]] {
            let args: Vec<String> = args.into_iter().map(str::to_owned).collect();
            assert_eq!(run_step(&args), 2, "{args:?}");
        }
    }

    /// The Task Scheduler of a build a test runs is none at all.
    #[test]
    fn a_test_build_reaches_no_task_scheduler() {
        let query = OsCommand::new("schtasks", &["/Query"]);
        assert!(task_scheduler().run(&query).is_err());
    }
}
