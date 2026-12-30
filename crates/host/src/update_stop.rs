//! `floti update-stop <client folder> --ask | --stop`: what the desktop's Windows
//! installer runs, from the copy of `floti` it carries, before it replaces
//! anything, when a host from inside the install folder still runs: the
//! old version's uninstaller would force-stop it, ending every session it
//! runs, so the installer asks first. A host running from floti installed on
//! its own (`floti install-self`) is never asked or stopped by an install.
//!
//! It connects as `floti bridge` does, with the keys in the desktop's client folder,
//! so the device key never leaves this process. Unlike the bridge it never
//! pins a host: a folder without a device key and a pinned host key is left
//! as it is, untouched.
//!
//! `floti update-stop --ask | --stop`, with no client folder, is the same
//! run on the host's own computer, as the desktop runs it through ssh or a
//! command before it replaces floti there: it connects as the host itself,
//! proving the key it reads from the host's key file, and never prints it. Its `--ask` prints the number of sessions the
//! host is running, `0` included, on one line, for the desktop to say how
//! many the update ends; its `--stop` is the same stop for an update.
//!
//! - `--ask` counts the sessions the host is running. With one or more it
//!   prints the question to ask, which says how many end, and exits 0; with
//!   none it prints nothing and exits [`NOTHING_TO_END_EXIT`].
//! - `--stop` stops the host for an update ([`HostStopReason::Update`]), so
//!   its sessions end with their rows left running and the next start offers
//!   them back once, then waits until the host has let go of its data folder,
//!   which it holds until it exits.
//!
//! `floti uninstall` stops the host through [`stop_for_uninstall`], the
//! same way as the host itself, but for good ([`HostStopReason::Stop`]):
//! every session ends recorded as stopped, so none is offered back, and the
//! keeper ends with it.
//!
//! Every other ending is the bridge's exit status for it ([`BridgeExit`]):
//! no host answering is [`BridgeExit::Unreachable`]. Every word besides the
//! question goes to standard error as one line, and none holds key material.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use floti_host::bridge::BridgeExit;
use floti_host::client::{self, ClientError, ClientKeys, Connection, is_closed};
use floti_host::keeper::end_left_keeper;
use floti_host::keys::read_key_pair;
use floti_host::platform::folders::{self, Folders, UserEnv};
pub use floti_host::server::host_exited_within;
use floti_host::server::{HOST_KEY_FILE, host_public_key, local_endpoint};
use floti_host::uninstall::HostStop as UninstallHostStop;
use floti_host::update::HostRelaunch;
use floti_protocol::channel::{RequestChannel, from_payload, to_payload};
use floti_protocol::channels::common::SessionStatus;
use floti_protocol::channels::host::{HostStop, HostStopReason, HostStopRequest};
use floti_protocol::channels::sessions::SessionList;
use floti_protocol::channels::update::UpdateInstall;
use floti_protocol::message::{ClientInfo, ClientKind, Hello, Request};
use floti_protocol::noise::KeyPair;
use floti_protocol::{Capability, Message, PROTOCOL_VERSION, ProtocolVersion};

/// `--ask`'s status when the host runs no session: nothing would end, so
/// there is nothing to ask.
pub const NOTHING_TO_END_EXIT: u8 = 7;

/// How long `--stop` waits for the host to exit once it has agreed to stop:
/// it ends every session's process tree first.
pub(crate) const HOST_EXIT_DEADLINE: Duration = Duration::from_secs(60);

/// How long `floti update` waits for the host to answer what it asks: a host
/// that hangs must not hold the update.
const HOST_ANSWER_DEADLINE: Duration = Duration::from_secs(15);

/// Who asks: the desktop's installer with its client folder, or the host's own
/// user on the host's computer, with the host's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asker {
    /// A client that has connected to this host, whose keys are in this folder.
    Client(PathBuf),
    /// The host itself, by its own key.
    Host,
}

/// The step the installer asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Count the running sessions and say what installing would end.
    Ask,
    /// Stop the host for an update and wait until it has exited.
    Stop,
}

/// What follows `update-stop`: the client folder, or nothing for the host
/// itself, then `--ask` or `--stop`.
pub fn parse(args: &[String]) -> Option<(Asker, Step)> {
    let step = |step: &str| match step {
        "--ask" => Some(Step::Ask),
        "--stop" => Some(Step::Stop),
        _ => None,
    };
    match args {
        [only] => Some((Asker::Host, step(only)?)),
        [folder, which] if !folder.is_empty() => {
            Some((Asker::Client(PathBuf::from(folder)), step(which)?))
        }
        _ => None,
    }
}

/// How a step ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Installing would end sessions: the question that says how many.
    Ask(String),
    /// The host runs no session, so installing ends none.
    NothingToEnd,
    /// The host itself asked: how many sessions the host runs.
    Count(usize),
    /// The host stopped for the update and has exited.
    Stopped,
    /// No host could be reached or talked to, with why.
    Failed(BridgeExit, String),
}

impl Outcome {
    /// The process's exit status.
    pub fn code(&self) -> u8 {
        match self {
            Self::Ask(_) | Self::Count(_) | Self::Stopped => 0,
            Self::NothingToEnd => NOTHING_TO_END_EXIT,
            Self::Failed(exit, _) => exit.code(),
        }
    }

    /// What goes to standard output: the question, or the count on its own
    /// line, and nothing else ever.
    pub fn printed(&self) -> Option<String> {
        match self {
            Self::Ask(question) => Some(question.clone()),
            Self::Count(running) => Some(format!("{running}\n")),
            _ => None,
        }
    }
}

/// What `--ask` ends with, given how many sessions the host runs.
pub fn asked(running: usize) -> Outcome {
    if running == 0 {
        Outcome::NothingToEnd
    } else {
        Outcome::Ask(question(running))
    }
}

/// The installer's question when installing would end `running` sessions,
/// one or more.
pub fn question(running: usize) -> String {
    let count = if running == 1 {
        "1 session".to_owned()
    } else {
        format!("{running} sessions")
    };
    format!("Installing this update stops this PC's host, ending {count}.")
}

/// Runs `step` for `asker`, prints what it says, and answers its exit
/// status.
pub fn run(asker: &Asker, step: Step) -> u8 {
    let outcome = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => {
            let outcome = runtime.block_on(perform(UserEnv::from_process(), asker, step));
            // A wait for the host's exit that ran out may still be blocked.
            runtime.shutdown_background();
            outcome
        }
        Err(err) => Outcome::Failed(BridgeExit::Failed, format!("could not start: {err}")),
    };
    if let Some(text) = outcome.printed().as_deref() {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    }
    if let Outcome::Failed(_, why) = &outcome {
        say(why);
    }
    outcome.code()
}

/// Asks the host on this computer, as the host itself, to start the floti
/// now at the path it was started from in its place
/// ([`HostStopReason::Relaunch`]): what `floti update` does once it has
/// replaced floti. The host lets go of its session keeper, so every session
/// runs on, and answers before it stops; one that closes the connection
/// before it answers has taken the request too.
pub fn relaunch_host() -> HostRelaunch {
    relaunched(ask_host(async |folders| {
        let mut connection = as_host(folders).await?;
        let asked = async {
            welcomed(&mut connection, PROTOCOL_VERSION).await?;
            stop_host(&mut connection, HostStopReason::Relaunch).await
        }
        .await;
        connection.close().await;
        asked
    }))
}

/// Asks the host on this computer to follow the `floti update` running here,
/// so its clients hear that it waits for the desktop app. It is
/// `update:install`, which starts nothing while an update runs: the caller's
/// own holds the run file. The host's own key is not served it, so this is a
/// client with a key made for the one run, as `floti phone` is.
pub fn follow_in_host() -> Result<(), String> {
    ask_host(async |folders| {
        let mut connection = as_new_device(folders).await?;
        let asked = follow(&mut connection, PROTOCOL_VERSION, "floti update").await;
        connection.close().await;
        asked
    })
    .map_err(why_of)
}

/// Why an ask of the host failed, as a clause.
pub(crate) fn why_of(failed: Outcome) -> String {
    match failed {
        Outcome::Failed(_, why) => why.trim_end_matches('.').to_owned(),
        other => format!("the host answered {other:?}"),
    }
}

/// A connection to the host on this computer with a device key made for it
/// alone. No host running is [`BridgeExit::Unreachable`].
pub(crate) async fn as_new_device(folders: &Folders) -> Result<Connection, Outcome> {
    let failed = |why: String| Outcome::Failed(BridgeExit::Failed, why);
    let host = host_public_key(&folders.data)
        .map_err(|err| failed(err.to_string()))?
        .ok_or_else(no_host)?;
    let device = KeyPair::generate().map_err(|err| failed(err.to_string()))?;
    client::connect(&local_endpoint(folders), &device, &host)
        .await
        .map_err(not_connected)
}

/// Has the host on `connection`, which speaks `protocol`, follow the run file
/// this process holds, as the client `name`.
pub(crate) async fn follow(
    connection: &mut Connection,
    protocol: ProtocolVersion,
    name: &str,
) -> Result<(), Outcome> {
    greet(connection, protocol, name, ClientKind::Tui, &[]).await?;
    request::<UpdateInstall>(connection, &()).await
}

/// What `ask` ends with, given this computer's folders, within
/// [`HOST_ANSWER_DEADLINE`].
fn ask_host<T>(ask: impl AsyncFnOnce(&Folders) -> Result<T, Outcome>) -> Result<T, Outcome> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| Outcome::Failed(BridgeExit::Failed, format!("could not start: {err}")))?;
    let folders = folders::resolve(&UserEnv::from_process())
        .map_err(|err| Outcome::Failed(BridgeExit::Failed, err.to_string()))?;
    let asked = runtime.block_on(answered(ask(&folders)));
    runtime.shutdown_background();
    asked
}

/// What `asked` ends with, or that the host did not answer, once
/// [`HOST_ANSWER_DEADLINE`] has passed.
pub(crate) async fn answered<T>(
    asked: impl Future<Output = Result<T, Outcome>>,
) -> Result<T, Outcome> {
    tokio::time::timeout(HOST_ANSWER_DEADLINE, asked)
        .await
        .unwrap_or_else(|_| {
            Err(Outcome::Failed(
                BridgeExit::Failed,
                "the host did not answer".to_owned(),
            ))
        })
}

/// What asking the host to relaunch ended with.
fn relaunched(outcome: Result<Outcome, Outcome>) -> HostRelaunch {
    match outcome {
        Ok(_) => HostRelaunch::Relaunched,
        Err(Outcome::Failed(BridgeExit::Unreachable, _)) => HostRelaunch::NoHost,
        Err(Outcome::Failed(_, why)) => HostRelaunch::Failed(why),
        Err(other) => HostRelaunch::Failed(format!("the host answered {other:?}")),
    }
}

async fn perform(env: UserEnv, asker: &Asker, step: Step) -> Outcome {
    let folders = match folders::resolve(&env) {
        Ok(folders) => folders,
        Err(err) => return Outcome::Failed(BridgeExit::Failed, err.to_string()),
    };
    let connected = match asker {
        Asker::Client(client_folder) => as_client(&folders, client_folder).await,
        Asker::Host => as_host(&folders).await,
    };
    let mut connection = match connected {
        Ok(connection) => connection,
        Err(failed) => return failed,
    };
    let outcome = match (step, asker) {
        (Step::Ask, Asker::Client(_)) => count_running(&mut connection).await.map(asked),
        (Step::Ask, Asker::Host) => count_running(&mut connection).await.map(Outcome::Count),
        (Step::Stop, _) => stop_for_update(&mut connection).await,
    };
    connection.close().await;
    match outcome {
        Ok(Outcome::Stopped) => match host_exited(&folders.data).await {
            Ok(()) => Outcome::Stopped,
            Err(why) => Outcome::Failed(BridgeExit::Failed, why),
        },
        Ok(outcome) | Err(outcome) => outcome,
    }
}

/// A connection to the host on this computer as the client whose
/// keys are in `client_folder`.
async fn as_client(folders: &Folders, client_folder: &Path) -> Result<Connection, Outcome> {
    let keys = match ClientKeys::open_pinned(client_folder) {
        Ok(Some(keys)) => keys,
        Ok(None) => {
            return Err(Outcome::Failed(
                BridgeExit::NotPinned,
                format!(
                    "{} holds no client that has connected to a host, so this PC's host was not asked anything.",
                    client_folder.display()
                ),
            ));
        }
        Err(err) => return Err(Outcome::Failed(BridgeExit::Failed, err.to_string())),
    };
    keys.connect(&local_endpoint(folders))
        .await
        .map_err(|err| Outcome::Failed(BridgeExit::of_connect(&err), err.to_string()))
}

/// A connection to the host on this computer as the host itself, proving the
/// key in its key file, which only its own user can read. The key is held in
/// this process only, and never printed.
pub(crate) async fn as_host(folders: &Folders) -> Result<Connection, Outcome> {
    let host = read_key_pair(&folders.data.join(HOST_KEY_FILE))
        .map_err(|err| Outcome::Failed(BridgeExit::Failed, err.to_string()))?
        .ok_or_else(no_host)?;
    client::connect(&local_endpoint(folders), &host, &host.public())
        .await
        .map_err(not_connected)
}

fn no_host() -> Outcome {
    Outcome::Failed(
        BridgeExit::Unreachable,
        "no host is running on this computer.".to_owned(),
    )
}

fn not_connected(err: ClientError) -> Outcome {
    match err {
        ClientError::Unreachable { .. } => no_host(),
        err => Outcome::Failed(BridgeExit::of_connect(&err), err.to_string()),
    }
}

async fn count_running(connection: &mut Connection) -> Result<usize, Outcome> {
    welcomed(connection, PROTOCOL_VERSION).await?;
    let sessions = request::<SessionList>(connection, &()).await?;
    Ok(sessions
        .iter()
        .filter(|session| session.status == SessionStatus::Running)
        .count())
}

/// Asks the host to stop for an update. A host that closes the connection
/// before it answers has taken the request too: it answers, then closes
/// every connection.
async fn stop_for_update(connection: &mut Connection) -> Result<Outcome, Outcome> {
    welcomed(connection, PROTOCOL_VERSION).await?;
    stop_host(connection, HostStopReason::Update).await
}

/// Asks the host, welcomed already, to stop for `reason`. A host that closes
/// the connection before it answers has taken the request too.
pub(crate) async fn stop_host(
    connection: &mut Connection,
    reason: HostStopReason,
) -> Result<Outcome, Outcome> {
    match request::<HostStop>(connection, &HostStopRequest { reason }).await {
        Ok(()) | Err(Outcome::Failed(BridgeExit::HostClosed, _)) => Ok(Outcome::Stopped),
        Err(failed) => Err(failed),
    }
}

/// Stops the host on this computer for good, as the host itself, for `floti
/// uninstall`: counts the sessions it runs, asks it to stop
/// ([`HostStopReason::Stop`]), which ends every session and plain terminal
/// and its session keeper, recording each session as stopped, and waits
/// until it has exited. With no host answering, a session keeper a host left
/// running is ended with what it holds.
pub fn stop_for_uninstall() -> UninstallHostStop {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => return UninstallHostStop::Failed(format!("could not start: {err}")),
    };
    let folders = match folders::resolve(&UserEnv::from_process()) {
        Ok(folders) => folders,
        Err(err) => return UninstallHostStop::Failed(err.to_string()),
    };
    let stopped = runtime.block_on(async {
        let mut connection = as_host(&folders).await?;
        let asked = async {
            let running = count_running(&mut connection).await?;
            stop_host(&mut connection, HostStopReason::Stop).await?;
            Ok(running)
        }
        .await;
        connection.close().await;
        let running = asked?;
        host_exited(&folders.data)
            .await
            .map_err(|why| Outcome::Failed(BridgeExit::Failed, why))?;
        Ok::<_, Outcome>(running)
    });
    // A wait for the host's exit that ran out may still be blocked.
    runtime.shutdown_background();
    match stopped {
        Ok(running) => UninstallHostStop::Stopped {
            sessions: Some(running),
        },
        Err(Outcome::Failed(BridgeExit::Unreachable, _)) => match end_left_keeper(&folders) {
            Some(left) => UninstallHostStop::Stopped {
                sessions: left.sessions,
            },
            None => UninstallHostStop::NotRunning,
        },
        Err(Outcome::Failed(_, why)) => UninstallHostStop::Failed(why),
        Err(other) => UninstallHostStop::Failed(format!("the host answered {other:?}")),
    }
}

pub(crate) async fn welcomed(
    connection: &mut Connection,
    protocol: ProtocolVersion,
) -> Result<(), Outcome> {
    greet(
        connection,
        protocol,
        "Floti installer",
        ClientKind::Desktop,
        &[],
    )
    .await
}

/// Says hello as `name` in `protocol`, which is the host's own where that may
/// be older than this floti's, and is welcomed.
pub(crate) async fn greet(
    connection: &mut Connection,
    protocol: ProtocolVersion,
    name: &str,
    kind: ClientKind,
    capabilities: &[Capability],
) -> Result<(), Outcome> {
    send(
        connection,
        &Message::Hello(Hello {
            protocol,
            client: ClientInfo {
                name: name.to_owned(),
                kind,
                device_name: None,
            },
            capabilities: capabilities
                .iter()
                .map(|capability| capability.name().to_owned())
                .collect(),
        }),
    )
    .await?;
    match next(connection).await? {
        Message::Welcome(_) => Ok(()),
        Message::Refused(refused) => Err(Outcome::Failed(BridgeExit::Failed, refused.message)),
        other => Err(Outcome::Failed(
            BridgeExit::Failed,
            format!("the host answered hello with {}", kind_of(&other)),
        )),
    }
}

/// The one request this connection makes, answered.
pub(crate) async fn request<C: RequestChannel>(
    connection: &mut Connection,
    request: &C::Request,
) -> Result<C::Response, Outcome> {
    const ID: u64 = 1;
    let payload = to_payload(request).map_err(|err| {
        Outcome::Failed(
            BridgeExit::Failed,
            format!("`{}` does not encode: {err}", C::NAME),
        )
    })?;
    send(
        connection,
        &Message::Request(Request {
            id: ID,
            channel: C::NAME.to_owned(),
            payload,
        }),
    )
    .await?;
    loop {
        match next(connection).await? {
            Message::Response(response) if response.id == ID => {
                return from_payload(&response.payload).map_err(|err| {
                    Outcome::Failed(
                        BridgeExit::Failed,
                        format!("the host's answer to `{}` does not decode: {err}", C::NAME),
                    )
                });
            }
            Message::Error(error) if error.id == ID => {
                return Err(Outcome::Failed(BridgeExit::Failed, error.message));
            }
            _ => {}
        }
    }
}

pub(crate) async fn send(connection: &mut Connection, message: &Message) -> Result<(), Outcome> {
    connection.send(message).await.map_err(|err| ended_by(&err))
}

/// The host's next message; its closing the connection is a failure.
pub(crate) async fn next(connection: &mut Connection) -> Result<Message, Outcome> {
    match connection.next().await {
        Ok(Some(message)) => Ok(message),
        Ok(None) => Err(host_closed()),
        Err(err) => Err(ended_by(&err)),
    }
}

fn ended_by(err: &ClientError) -> Outcome {
    match err {
        ClientError::Io(io) if is_closed(io) => host_closed(),
        other => Outcome::Failed(BridgeExit::Failed, other.to_string()),
    }
}

fn host_closed() -> Outcome {
    Outcome::Failed(
        BridgeExit::HostClosed,
        "the host closed the connection.".to_owned(),
    )
}

pub(crate) fn kind_of(message: &Message) -> &'static str {
    match message {
        Message::Response(_) => "a response",
        Message::Error(_) => "an error",
        _ => "another message",
    }
}

/// Waits until the host whose data folder is `data` has let go of its lock,
/// which it holds for as long as it runs, then lets go of it too.
pub async fn host_exited(data: &Path) -> Result<(), String> {
    host_exited_within(data, HOST_EXIT_DEADLINE).await
}

/// Says `why` on standard error, as one line.
fn say(why: &str) {
    let line = why.replace(['\r', '\n'], " ");
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "floti update-stop: {line}").and_then(|()| err.flush());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn with_no_host_answering_it_asks_nothing_and_says_so_through_its_exit_status() {
        let outcome = Outcome::Failed(BridgeExit::Unreachable, "no host answered".to_owned());
        assert_eq!(outcome.code(), BridgeExit::Unreachable.code());
        assert_eq!(outcome.printed(), None);
    }

    #[test]
    fn s7_the_host_itself_is_told_the_count_on_one_line_zero_included() {
        assert_eq!(Outcome::Count(2).printed().as_deref(), Some("2\n"));
        assert_eq!(Outcome::Count(0).printed().as_deref(), Some("0\n"));
        assert_eq!(Outcome::Count(0).code(), 0);
    }

    #[test]
    fn with_no_session_running_it_asks_nothing_and_exits_with_its_own_status() {
        let outcome = asked(0);
        assert_eq!(outcome, Outcome::NothingToEnd);
        assert_eq!(outcome.code(), NOTHING_TO_END_EXIT);
        assert_eq!(outcome.printed(), None);
    }

    #[test]
    fn with_sessions_running_it_asks_saying_how_many_end() {
        let outcome = asked(3);
        assert_eq!(outcome.code(), 0);
        assert_eq!(
            outcome.printed().as_deref(),
            Some("Installing this update stops this PC's host, ending 3 sessions.")
        );
        assert_eq!(
            asked(1).printed().as_deref(),
            Some("Installing this update stops this PC's host, ending 1 session.")
        );
    }

    #[test]
    fn a_stop_that_finished_exits_0_and_prints_nothing() {
        assert_eq!(Outcome::Stopped.code(), 0);
        assert_eq!(Outcome::Stopped.printed(), None);
    }

    #[test]
    fn every_status_it_can_end_with_is_distinct_from_asking() {
        for exit in [
            BridgeExit::Failed,
            BridgeExit::Unreachable,
            BridgeExit::NotPinned,
            BridgeExit::HostNotProven,
            BridgeExit::HostClosed,
        ] {
            let code = Outcome::Failed(exit, String::new()).code();
            assert_ne!(code, 0, "{exit:?}");
            assert_ne!(code, NOTHING_TO_END_EXIT, "{exit:?}");
        }
    }

    #[test]
    fn floti_update_hears_whether_the_host_relaunches_and_nothing_when_no_host_runs() {
        assert_eq!(relaunched(Ok(Outcome::Stopped)), HostRelaunch::Relaunched);
        assert_eq!(
            relaunched(Err(Outcome::Failed(
                BridgeExit::Unreachable,
                "no host".into()
            ))),
            HostRelaunch::NoHost
        );
        assert_eq!(
            relaunched(Err(Outcome::Failed(BridgeExit::Failed, "refused".into()))),
            HostRelaunch::Failed("refused".to_owned())
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_host_that_never_answers_floti_update_is_given_up_on() {
        assert_eq!(
            answered(std::future::pending::<Result<(), Outcome>>()).await,
            Err(Outcome::Failed(
                BridgeExit::Failed,
                "the host did not answer".to_owned()
            ))
        );
    }

    #[test]
    fn it_takes_a_client_folder_and_one_step() {
        assert_eq!(
            parse(&args(&[
                "C:\\Users\\a user\\Floti\\desktop\\host-client",
                "--ask"
            ])),
            Some((
                Asker::Client(PathBuf::from(
                    "C:\\Users\\a user\\Floti\\desktop\\host-client"
                )),
                Step::Ask
            ))
        );
        assert_eq!(
            parse(&args(&[
                "/home/me/.local/share/floti/desktop/host-client",
                "--stop"
            ])),
            Some((
                Asker::Client(PathBuf::from(
                    "/home/me/.local/share/floti/desktop/host-client"
                )),
                Step::Stop
            ))
        );
        assert_eq!(parse(&args(&["--ask"])), Some((Asker::Host, Step::Ask)));
        assert_eq!(parse(&args(&["--stop"])), Some((Asker::Host, Step::Stop)));
        assert_eq!(parse(&args(&[])), None);
        assert_eq!(parse(&args(&["folder"])), None);
        assert_eq!(parse(&args(&["", "--ask"])), None);
        assert_eq!(parse(&args(&["folder", "--count"])), None);
        assert_eq!(parse(&args(&["folder", "--ask", "--stop"])), None);
    }
}
