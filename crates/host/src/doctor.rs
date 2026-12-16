//! `floti doctor`: whether each host this device uses answers, and what is
//! wrong on this computer.
//!
//! It checks this computer's host through its local socket and each host on
//! another computer this device added through that host's own transport
//! (the user's `ssh -o BatchMode=yes <target>`, or the command the user
//! gave), exactly as a client reaches it: the Noise handshake, `hello`, and
//! one `host:ping`, timed. It prints one line per host, this computer's
//! first: that it answers, with its floti version and the round trip, or
//! why not. For a transport that failed, that is the last line ssh or the
//! command wrote on standard error, unedited, and the line to try by hand
//! in a terminal (`ssh build-box floti connect`, or the command followed by
//! `floti connect`).
//!
//! Of this computer's host, once it answers, it reports how it stands, one
//! fact a line (`This PC: <fact>`): its version and protocol, its folders,
//! each agent CLI against its tested range and its sign-in, each plugin with
//! its load state and error, and the agent limits. It asks the host for them
//! (`app:info`, `setup:status`, `plugins:list`, `settings:read`) and says
//! them through [`crate::status`], as `desktop_status` does, so the two never
//! say a thing two ways. They are asked once the host has answered its ping,
//! and given [`STATUS_DEADLINE`] apart from it, so a host slow to say how it
//! stands still counts as answering. None of them is a problem; one it could
//! not ask is said as a line too, and changes nothing about how doctor ends.
//! It also asks for the plugin secrets list (`secrets:list`), and a host
//! whose secret store is waiting on this computer's own store (a macOS
//! keychain prompt nobody has answered) or was refused by it is a problem,
//! said in the host's own sentence ([`secrets_line`]).
//!
//! Beside this computer's host it reports each problem it finds on this
//! computer, one line each with the line that fixes it
//! (`This PC: <problem> | fix: <line>`), and each thing it could not tell,
//! with why (`This PC: could not tell <what>: <why>`): the host's
//! start-at-sign-in entry, this floti on the user's `PATH`, and each agent
//! installed, in its tested range and signed in ([`this_computer`]). Each
//! installed agent also gets a line of its own with its version and, where
//! it can be asked, that it is signed in
//! (`This PC: Codex 0.174.0 is installed and signed in`). It exits with
//! [`DoctorExit::Problems`] when any host does not answer or this computer
//! has a problem; one it could not tell about is not one.
//!
//! It starts no host, pins and pairs nothing, retries nothing, registers,
//! writes and changes nothing on this computer, and reads or writes nothing
//! of ssh's own setup: a host on another computer is reached
//! with the device key and pinned host key in the client folder kept for it,
//! read only, and one whose folder holds no pinned key is reported as not
//! added yet. This computer's host is reached with a key made for the one
//! check and kept nowhere.
//!
//! `floti doctor --record` is how it learns the hosts on other computers:
//! the desktop runs it whenever its hosts change, with them as JSON on
//! standard input ([`RecordedHost`]), and it writes them, owner-only, as
//! [`HOSTS_FILE`] in the data folder. Nothing in it is secret: a name, how
//! the host is reached, the full path of floti there when one was given, and
//! the client folder kept for it. The host process never reads it.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use floti_protocol::BackendId;
use floti_protocol::channel::RequestChannel;
use floti_protocol::channels::host::HostPing;
use floti_protocol::channels::plugins::{PluginsList, SecretsList, SecretsState};
use floti_protocol::channels::workspace::{ReadAppInfo, ReadSettings, ReadSetupStatus};
use floti_protocol::message::{ClientKind, ErrorReply, Welcome};
use floti_protocol::noise::KeyPair;
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use crate::bridge::{Transport, reach_through, remote_floti_problem};
use crate::client::{self, ClientError, ClientKeys, Connection, TRANSPORT_HANDSHAKE_DEADLINE};
use crate::platform::command_shell::{CommandShell, Native as NativeShell};
use crate::platform::folders::{self, Folders, UserEnv};
use crate::platform::private_files::{Native as NativeFiles, PrivateFiles};
use crate::platform::wsl::{self, WslSide, distro_name_problem};
use crate::server::{host_public_key, local_endpoint};
use crate::status::{self, HostStatus, StatusFolders, StatusParts};
use crate::this_computer::{self, Finding};

/// `-d <distro> --`: what follows `wsl.exe` to run a line in `distro`.
fn in_distro(distro: &str) -> Vec<String> {
    vec!["-d".to_owned(), distro.to_owned(), "--".to_owned()]
}

/// The hosts on other computers `floti doctor` checks, in the data folder.
pub const HOSTS_FILE: &str = "hosts.json";

/// What every line about this computer's host starts with.
pub const THIS_PC: &str = "This PC";

/// The name `floti doctor` says `hello` with.
const CLIENT_NAME: &str = "floti doctor";

/// How long a host on this computer has to answer.
const LOCAL_DEADLINE: Duration = Duration::from_secs(10);

/// How long a host that answered has to say how it stands, once it has:
/// `setup:status` runs each agent CLI's version command. Past it, doctor
/// says it could not ask, and the host still counts as answering.
const STATUS_DEADLINE: Duration = Duration::from_secs(30);

/// How `floti doctor` ended, which is its exit status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorExit {
    /// Every host answered and this computer has no problem, or the hosts
    /// were recorded.
    Answered,
    /// A host did not answer, or this computer has a problem.
    Problems,
    /// The command line was not `floti doctor [--record]`.
    Usage,
    /// The hosts could not be recorded or read: standard input that is not
    /// the hosts, a folder that does not resolve, a file that could not be
    /// written.
    Failed,
}

impl DoctorExit {
    pub fn code(self) -> u8 {
        match self {
            Self::Answered => 0,
            Self::Problems => 1,
            Self::Usage => 2,
            Self::Failed => 3,
        }
    }
}

/// A host on another computer this device added, as the desktop keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedHost {
    pub id: String,
    /// What every surface calls it.
    pub name: String,
    pub transport: RecordedTransport,
    /// The full path of floti on that computer, for a login whose `PATH`
    /// does not have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floti: Option<String>,
    /// The client folder this device keeps for it: its device key and the
    /// host key it pinned.
    pub folder: PathBuf,
}

/// How a host on another computer is reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RecordedTransport {
    /// The user's own `ssh`, given the target exactly as typed.
    Ssh { target: String },
    /// A command that carries bytes unchanged, as its words.
    Command {
        program: String,
        #[serde(default)]
        args: Vec<String>,
    },
    /// A WSL distro: on this PC through its `wsl.exe`, or, with `through`,
    /// on the Windows PC that ssh target reaches, through that PC's.
    Wsl {
        distro: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        through: Option<String>,
    },
}

impl RecordedHost {
    /// The transport that reaches it: `ssh -o BatchMode=yes <target>`, so
    /// ssh never asks for a password, the command as given, `wsl.exe -d
    /// <distro> --` with the line as written, or `ssh -o BatchMode=yes
    /// <target> wsl.exe -d <distro> --`.
    pub fn transport(&self) -> Transport {
        let batch = || vec!["-o".to_owned(), "BatchMode=yes".to_owned()];
        let (program, args, as_written): (String, Vec<String>, bool) = match &self.transport {
            RecordedTransport::Ssh { target } => (
                "ssh".to_owned(),
                [batch(), vec![target.clone()]].concat(),
                false,
            ),
            RecordedTransport::Command { program, args } => (program.clone(), args.clone(), false),
            RecordedTransport::Wsl {
                distro,
                through: None,
            } => {
                let program = wsl::Native.program(&UserEnv::from_process()).map_or_else(
                    || "wsl.exe".to_owned(),
                    |wsl| wsl.program.to_string_lossy().into_owned(),
                );
                (program, in_distro(distro), true)
            }
            RecordedTransport::Wsl {
                distro,
                through: Some(target),
            } => (
                "ssh".to_owned(),
                [
                    batch(),
                    vec![target.clone(), "wsl.exe".to_owned()],
                    in_distro(distro),
                ]
                .concat(),
                false,
            ),
        };
        Transport {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            floti: self.floti.clone(),
            as_written,
        }
    }

    /// The line to try by hand in a terminal: the transport as typed, then
    /// the line it runs there (`ssh build-box floti connect`, or the command
    /// followed by `floti connect`).
    pub fn line_to_try(&self) -> String {
        let distro_words = |distro: &'_ str| -> Vec<String> { in_distro(distro) };
        let owned: Vec<String> = match &self.transport {
            RecordedTransport::Ssh { target } => vec!["ssh".to_owned(), target.clone()],
            RecordedTransport::Command { program, args } => std::iter::once(program.clone())
                .chain(args.iter().cloned())
                .collect(),
            RecordedTransport::Wsl {
                distro,
                through: None,
            } => [vec!["wsl.exe".to_owned()], distro_words(distro)].concat(),
            RecordedTransport::Wsl {
                distro,
                through: Some(target),
            } => [
                vec!["ssh".to_owned(), target.clone(), "wsl.exe".to_owned()],
                distro_words(distro),
            ]
            .concat(),
        };
        let words: Vec<&str> = owned.iter().map(String::as_str).collect();
        let typed: Vec<String> = words.into_iter().map(shell_word).collect();
        format!("{} {}", typed.join(" "), self.transport().line("connect"))
    }

    /// Why it cannot be recorded, or `None`.
    fn problem(&self) -> Option<String> {
        if self.name.trim().is_empty() {
            return Some(format!("host {} has no name", self.id));
        }
        if !self.folder.is_absolute() {
            return Some(format!(
                "{}'s client folder, {}, is not a full path",
                self.name,
                self.folder.display()
            ));
        }
        let empty = match &self.transport {
            RecordedTransport::Ssh { target } => target.trim().is_empty(),
            RecordedTransport::Command { program, .. } => program.trim().is_empty(),
            RecordedTransport::Wsl { distro, through } => {
                if let Some(problem) = distro_name_problem(distro) {
                    return Some(format!("{}: {problem}", self.name));
                }
                through
                    .as_ref()
                    .is_some_and(|target| target.trim().is_empty())
            }
        };
        if empty {
            return Some(format!("{} has no ssh target or command", self.name));
        }
        self.floti
            .as_deref()
            .and_then(remote_floti_problem)
            .map(|problem| format!("{}: {problem}", self.name))
    }
}

/// `word` as a terminal would read it back as one word: as it is, or in
/// double quotes when it holds a blank or a quote.
fn shell_word(word: &str) -> String {
    if !word.is_empty() && !word.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        return word.to_owned();
    }
    format!("\"{}\"", word.replace('"', "\\\""))
}

/// What `floti doctor` was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorStep {
    /// Check every host and print one line for each.
    Check,
    /// Record the hosts on standard input.
    Record,
}

/// Runs `floti doctor` for `step` and says how it ended.
pub fn run_doctor(step: DoctorStep) -> DoctorExit {
    let folders = match folders::resolve(&UserEnv::from_process()) {
        Ok(folders) => folders,
        Err(err) => return fail(&err.to_string()),
    };
    match step {
        DoctorStep::Record => {
            let mut input = Vec::new();
            if let Err(err) = std::io::stdin().lock().read_to_end(&mut input) {
                return fail(&format!("could not read standard input: {err}"));
            }
            match record(&folders.data, &input) {
                Ok(()) => DoctorExit::Answered,
                Err(why) => fail(&why),
            }
        }
        DoctorStep::Check => {
            let hosts = match recorded(&folders.data) {
                Ok(hosts) => hosts,
                Err(why) => return fail(&why),
            };
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(err) => return fail(&format!("could not start: {err}")),
            };
            let env = UserEnv::from_process();
            let data = folders.data.clone();
            let here = move || this_computer::findings_here(&env, &data, NativeShell.family());
            let lines = runtime.block_on(check(folders, hosts, here));
            runtime.shutdown_background();
            let mut out = std::io::stdout().lock();
            let mut well = true;
            for line in &lines {
                well &= line.well;
                let _ = writeln!(out, "{}", line.text);
            }
            let _ = out.flush();
            if well {
                DoctorExit::Answered
            } else {
                DoctorExit::Problems
            }
        }
    }
}

/// Writes `input`, the hosts as JSON, to [`HOSTS_FILE`] in `data`,
/// owner-only, or says why not.
pub fn record(data: &Path, input: &[u8]) -> Result<(), String> {
    let hosts: Vec<RecordedHost> = serde_json::from_slice(input)
        .map_err(|err| format!("standard input is not a list of hosts: {err}"))?;
    if let Some(problem) = hosts.iter().find_map(RecordedHost::problem) {
        return Err(problem);
    }
    let text = serde_json::to_vec_pretty(&hosts).map_err(|err| err.to_string())?;
    std::fs::create_dir_all(data)
        .map_err(|err| format!("could not make {}: {err}", data.display()))?;
    NativeFiles
        .write(&data.join(HOSTS_FILE), &text)
        .map_err(|err| err.to_string())
}

/// The hosts recorded in `data`; none before the first record.
pub fn recorded(data: &Path) -> Result<Vec<RecordedHost>, String> {
    let path = data.join(HOSTS_FILE);
    match NativeFiles.read(&path).map_err(|err| err.to_string())? {
        None => Ok(Vec::new()),
        Some(bytes) => serde_json::from_slice(&bytes)
            .map_err(|err| format!("{} does not hold the hosts: {err}", path.display())),
    }
}

/// One line: a host's, or a finding on this computer.
#[derive(Debug, Clone)]
struct Line {
    text: String,
    /// The host answered, or the finding is not a problem.
    well: bool,
}

/// Checks this computer's host, what `here` finds on this computer, and each
/// of `hosts`, all at once, and gives their lines in that order.
async fn check(
    folders: Folders,
    hosts: Vec<RecordedHost>,
    here: impl FnOnce() -> Vec<Finding> + Send + 'static,
) -> Vec<Line> {
    let mut checks = JoinSet::new();
    checks.spawn(async move { (0, check_local(&folders).await) });
    checks.spawn(async move {
        let findings = tokio::task::spawn_blocking(here)
            .await
            .unwrap_or_else(|err| {
                vec![Finding::CouldNotTell {
                    what: "what is wrong on this computer".to_owned(),
                    why: err.to_string(),
                }]
            });
        (1, findings.iter().filter_map(finding_line).collect())
    });
    for (at, host) in hosts.into_iter().enumerate() {
        checks.spawn(async move { (at + 2, vec![check_remote(&host).await]) });
    }
    let mut lines: Vec<(usize, Vec<Line>)> = Vec::new();
    while let Some(done) = checks.join_next().await {
        if let Ok(line) = done {
            lines.push(line);
        }
    }
    lines.sort_by_key(|(at, _)| *at);
    lines.into_iter().flat_map(|(_, lines)| lines).collect()
}

/// `finding`'s line, beside this computer's host, or `None` when nothing is
/// wrong and nothing is listed.
fn finding_line(finding: &Finding) -> Option<Line> {
    let text = match finding {
        Finding::Fine => return None,
        Finding::Listed(what) => format!("{THIS_PC}: {what}"),
        Finding::Problem { problem, fix } => format!("{THIS_PC}: {problem} | fix: {fix}"),
        Finding::CouldNotTell { what, why } => format!("{THIS_PC}: could not tell {what}: {why}"),
    };
    Some(Line {
        text,
        well: !finding.is_problem(),
    })
}

/// This computer's host: whether it answers, then how it stands.
async fn check_local(folders: &Folders) -> Vec<Line> {
    let not_answering = |why: &str| {
        vec![Line {
            text: format!("{THIS_PC}: does not answer: {why}"),
            well: false,
        }]
    };
    let host = match host_public_key(&folders.data) {
        Ok(Some(host)) => host,
        Ok(None) => return not_answering("no Floti host has started on this computer yet."),
        Err(err) => return not_answering(&err.to_string()),
    };
    let device = match KeyPair::generate() {
        Ok(device) => device,
        Err(err) => return not_answering(&err.to_string()),
    };
    let endpoint = local_endpoint(folders);
    let reached = tokio::time::timeout(LOCAL_DEADLINE, async {
        let mut connection = client::connect(&endpoint, &device, &host).await?;
        let (welcome, answer) = timed_ping(&mut connection).await?;
        Ok::<_, ClientError>((connection, welcome, answer))
    })
    .await;
    match reached {
        Ok(Ok((mut connection, welcome, answer))) => {
            // It answered: how it stands is asked apart, and never makes it
            // one that does not.
            let standing = within(STATUS_DEADLINE, ask_status(&mut connection, &welcome)).await;
            let secrets = within(STATUS_DEADLINE, asked::<SecretsList>(&mut connection, 6)).await;
            connection.close().await;
            let mut lines = vec![answer.line(THIS_PC)];
            lines.extend(status_lines(THIS_PC, standing));
            lines.extend(secrets_line(THIS_PC, secrets));
            lines
        }
        Ok(Err(ClientError::Unreachable { .. })) => {
            not_answering("no Floti host is running on this computer.")
        }
        Ok(Err(err)) => not_answering(&err.to_string()),
        Err(_) => not_answering(&format!("it did not answer within {LOCAL_DEADLINE:?}.")),
    }
}

/// How the host on `connection`, which welcomed us with `welcome`, stands,
/// from what it serves every client, or why it could not be asked.
async fn ask_status(connection: &mut Connection, welcome: &Welcome) -> Result<HostStatus, String> {
    let app = asked::<ReadAppInfo>(connection, 2).await?;
    let setup = asked::<ReadSetupStatus>(connection, 3).await?;
    let plugins = asked::<PluginsList>(connection, 4).await?;
    let settings = asked::<ReadSettings>(connection, 5).await?;
    let backend_name = |id: &str| {
        welcome
            .backend(&BackendId::new(id))
            .map(|backend| backend.name.clone())
    };
    let logs = Path::new(&app.log_file)
        .parent()
        .map_or_else(String::new, |logs| logs.display().to_string());
    Ok(status::host_status(&StatusParts {
        version: &welcome.host_version,
        protocol: welcome.protocol.to_string(),
        folders: StatusFolders {
            data: app.data_dir,
            config: None,
            logs,
            host_log: app.log_file,
        },
        setup: &setup,
        backend_name: &backend_name,
        plugins: &plugins,
        settings: &settings,
        tool_families: None,
    }))
}

/// What `asking` answers, or that it did not answer within `deadline`.
async fn within<T>(
    deadline: Duration,
    asking: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    tokio::time::timeout(deadline, asking)
        .await
        .unwrap_or_else(|_| Err(format!("it did not answer within {deadline:?}")))
}

/// `C`'s answer from the host on `connection`, or why there is none.
async fn asked<C: RequestChannel>(
    connection: &mut Connection,
    id: u64,
) -> Result<C::Response, String>
where
    C::Request: Default,
{
    match connection.request::<C>(id, &C::Request::default()).await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(ErrorReply { message, .. })) => Err(format!("{} was refused: {message}", C::NAME)),
        Err(err) => Err(format!("{} was not answered: {err}", C::NAME)),
    }
}

/// `standing` as lines about `name`, none of them a problem: each fact, or
/// that it could not be asked and why.
fn status_lines(name: &str, standing: Result<HostStatus, String>) -> Vec<Line> {
    let texts = match standing {
        Ok(status) => status::lines(&status),
        Err(why) => vec![format!("could not ask how it stands: {why}")],
    };
    texts
        .into_iter()
        .map(|text| Line {
            text: format!("{name}: {text}"),
            well: true,
        })
        .collect()
}

/// The problem with `name`'s plugin secret store, when the host says it
/// has one: it is waiting on this computer's own store, or was refused by it.
/// A list that could not be asked is no line: how it stands says why.
fn secrets_line(name: &str, secrets: Result<SecretsState, String>) -> Option<Line> {
    let notice = secrets.ok()?.notice?;
    Some(Line {
        text: format!("{name}: plugin secrets: {notice}"),
        well: false,
    })
}

async fn check_remote(host: &RecordedHost) -> Line {
    let keys = match ClientKeys::open_pinned(&host.folder) {
        Ok(Some(keys)) => keys,
        Ok(None) => {
            return Line {
                text: format!(
                    "{}: not added yet: this device has not connected to it, so it holds no key to check it by.",
                    host.name
                ),
                well: false,
            };
        }
        Err(err) => {
            return Line {
                text: format!("{}: does not answer: {err}", host.name),
                well: false,
            };
        }
    };
    let not_answering = |said: &str| Line {
        text: format!(
            "{}: does not answer: {said} | try by hand: {}",
            host.name,
            host.line_to_try()
        ),
        well: false,
    };
    let (connection, running) = match reach_through(&keys, &host.transport()).await {
        Ok(reached) => reached,
        Err(said) => return not_answering(&said),
    };
    let answer = tokio::time::timeout(TRANSPORT_HANDSHAKE_DEADLINE, ping(connection)).await;
    running.finish().await;
    match answer {
        Ok(Ok(answer)) => answer.line(&host.name),
        Ok(Err(err)) => not_answering(&err.to_string()),
        Err(_) => not_answering(&format!(
            "it did not answer within {TRANSPORT_HANDSHAKE_DEADLINE:?}."
        )),
    }
}

/// What a host that answered said.
struct Answer {
    version: String,
    round_trip: Duration,
}

impl Answer {
    fn line(&self, name: &str) -> Line {
        Line {
            text: format!(
                "{name}: answers, floti {}, {} ms round trip",
                self.version,
                self.round_trip.as_millis()
            ),
            well: true,
        }
    }
}

/// Says `hello` on `connection`, times one `host:ping`, and closes it.
async fn ping(mut connection: Connection) -> Result<Answer, ClientError> {
    let answered = timed_ping(&mut connection).await;
    connection.close().await;
    answered.map(|(_, answer)| answer)
}

/// Says `hello` on `connection` and times one `host:ping`: the welcome and
/// what the host said.
async fn timed_ping(connection: &mut Connection) -> Result<(Welcome, Answer), ClientError> {
    let welcome = connection.say_hello(CLIENT_NAME, ClientKind::Tui).await?;
    let sent = Instant::now();
    let answered = connection.request::<HostPing>(1, &()).await?;
    let round_trip = sent.elapsed();
    answered.map_err(|refused| ClientError::Refused(refused.message))?;
    let answer = Answer {
        version: welcome.host_version.clone(),
        round_trip,
    };
    Ok((welcome, answer))
}

/// Says `why` on standard error, as one line, and fails.
fn fail(why: &str) -> DoctorExit {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "floti doctor: {}", why.replace(['\r', '\n'], " "))
        .and_then(|()| err.flush());
    DoctorExit::Failed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(transport: RecordedTransport, floti: Option<&str>) -> RecordedHost {
        RecordedHost {
            id: "a1".to_owned(),
            name: "build-box".to_owned(),
            transport,
            floti: floti.map(str::to_owned),
            folder: std::env::temp_dir().join("client"),
        }
    }

    #[test]
    fn the_line_to_try_by_hand_is_the_transport_as_typed_then_the_floti_line() {
        let ssh = host(
            RecordedTransport::Ssh {
                target: "build-box".to_owned(),
            },
            None,
        );
        assert_eq!(ssh.line_to_try(), "ssh build-box floti connect");

        let command = host(
            RecordedTransport::Command {
                program: "wsl".to_owned(),
                args: vec!["-d".to_owned(), "My Distro".to_owned()],
            },
            Some("/opt/floti/floti"),
        );
        assert_eq!(
            command.line_to_try(),
            "wsl -d \"My Distro\" /opt/floti/floti connect"
        );
    }

    #[test]
    fn a_problem_on_this_computer_is_one_line_with_its_fix_and_could_not_tell_is_no_problem() {
        let problem = finding_line(&Finding::Problem {
            problem: "the host has no start-at-sign-in entry".to_owned(),
            fix: "floti setup".to_owned(),
        })
        .unwrap();
        assert_eq!(
            problem.text,
            "This PC: the host has no start-at-sign-in entry | fix: floti setup"
        );
        assert!(!problem.well);

        let unknown = finding_line(&Finding::CouldNotTell {
            what: "whether floti is on your PATH".to_owned(),
            why: "the registry would not say".to_owned(),
        })
        .unwrap();
        assert_eq!(
            unknown.text,
            "This PC: could not tell whether floti is on your PATH: the registry would not say"
        );
        assert!(unknown.well);

        assert!(finding_line(&Finding::Fine).is_none());

        let listed = finding_line(&Finding::Listed(
            "Codex 0.174.0 is installed and signed in".to_owned(),
        ))
        .unwrap();
        assert_eq!(
            listed.text,
            "This PC: Codex 0.174.0 is installed and signed in"
        );
        assert!(listed.well);
    }

    #[tokio::test(start_paused = true)]
    async fn a_host_slow_to_say_how_it_stands_is_said_as_not_asked_and_is_no_problem() {
        let slow = within(
            STATUS_DEADLINE,
            std::future::pending::<Result<HostStatus, String>>(),
        )
        .await;
        let lines = status_lines(THIS_PC, slow);
        assert_eq!(
            lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            ["This PC: could not ask how it stands: it did not answer within 30s"]
        );
        assert!(lines.iter().all(|line| line.well));
        assert_eq!(
            within(STATUS_DEADLINE, async { Ok::<_, String>(3) }).await,
            Ok(3)
        );
    }

    #[test]
    fn a_secret_store_waiting_on_the_keychain_is_a_problem_in_the_hosts_words() {
        let state = |notice: Option<&str>| SecretsState {
            available: true,
            secrets: Vec::new(),
            notice: notice.map(str::to_owned),
        };
        let waiting = secrets_line(
            THIS_PC,
            Ok(state(Some("Floti is waiting for keychain permission."))),
        )
        .expect("a line");
        assert_eq!(
            waiting.text,
            "This PC: plugin secrets: Floti is waiting for keychain permission."
        );
        assert!(!waiting.well);
        assert!(secrets_line(THIS_PC, Ok(state(None))).is_none());
        assert!(secrets_line(THIS_PC, Err("not answered".into())).is_none());
    }

    #[test]
    fn how_the_host_stands_is_said_line_by_line_and_none_is_a_problem() {
        let refused = status_lines(THIS_PC, Err("setup:status was refused: no".to_owned()));
        assert_eq!(refused.len(), 1);
        assert_eq!(
            refused[0].text,
            "This PC: could not ask how it stands: setup:status was refused: no"
        );
        assert!(refused[0].well);
    }

    #[test]
    fn ssh_is_run_in_batch_mode_so_it_never_asks_for_a_password() {
        let ssh = host(
            RecordedTransport::Ssh {
                target: "me@build box".to_owned(),
            },
            None,
        );
        let transport = ssh.transport();
        assert_eq!(transport.program, "ssh");
        assert_eq!(
            transport.args,
            ["-o", "BatchMode=yes", "me@build box"].map(std::ffi::OsString::from)
        );
    }

    #[test]
    fn hosts_are_recorded_as_the_desktop_keeps_them_and_a_bad_one_is_refused() {
        let json = r#"[{"id":"a1","name":"build-box","transport":{"kind":"ssh","target":"build-box"},"folder":"/clients/a1"},
                       {"id":"b2","name":"vm","transport":{"kind":"command","program":"node","args":["carry.mjs"]},"floti":"/opt/floti","folder":"C:\\clients\\b2"}]"#;
        let hosts: Vec<RecordedHost> = serde_json::from_str(json).unwrap();
        assert_eq!(
            hosts[1].transport,
            RecordedTransport::Command {
                program: "node".to_owned(),
                args: vec!["carry.mjs".to_owned()],
            }
        );

        let relative = r#"[{"id":"a1","name":"build-box","transport":{"kind":"ssh","target":"build-box"},"folder":"clients"}]"#;
        let hosts: Vec<RecordedHost> = serde_json::from_str(relative).unwrap();
        assert!(hosts[0].problem().is_some());

        let bad_floti = host(
            RecordedTransport::Ssh {
                target: "build-box".to_owned(),
            },
            Some("floti"),
        );
        assert!(bad_floti.problem().is_some());
    }
}
