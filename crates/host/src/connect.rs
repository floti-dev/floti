//! `floti connect`: what a transport runs on the host's computer, such as
//! `ssh <target> floti connect`, so a client on another computer reaches the
//! host there.
//!
//! It finds the host's socket exactly as `floti host` and `floti bridge` do:
//! from the login's environment, `FLOTI_DATA_DIR`, `FLOTI_RUNTIME_DIR` and
//! the other overrides included. It opens the host's relay endpoint, beside
//! its local one, so the host knows the client is on another computer and
//! says so in its list of attached devices. It then copies every byte on
//! its standard input to the socket and every byte from the socket to its
//! standard output, unchanged and in order, both ways at once. It runs
//! no handshake and opens no key or client file: the client's Noise
//! handshake crosses it as it would the socket, so the client holds the host
//! to the key it pinned and proves its own device key exactly as on this
//! computer. The transport is the user's own login on the host's computer,
//! and that login is the access: whatever reaches the socket through it and
//! completes the handshake is served in full.
//!
//! Standard output carries the host's bytes and nothing else. Every other
//! word goes to standard error as one line, starting `floti connect: `. With
//! no host running, this OS's startup rule says what it does
//! ([`startup::on_connect`]). On Windows it starts the host: in the user's
//! desktop session, not elevated, while they are signed in at the PC
//! ([`at_desktop`]), and otherwise from this login. Where none comes up at
//! the desktop, an elevated login says to open Floti on that PC, and any
//! other starts it itself. On macOS and Linux it starts one only where
//! `floti setup` recorded that the host starts on connect
//! ([`START_ON_CONNECT_FILE`], in a WSL distro with no systemd user manager),
//! and otherwise says no host is running. It starts `floti host` detached,
//! outside its own tie, so the host outlives this connection, waits for it
//! to answer, then relays. It also deletes what an earlier connection, cut
//! while it started a host at the desktop, left in Task Scheduler.
//! The host still refuses to start as root or a Windows service account, and
//! on macOS and Linux from an SSH session.
//!
//! `floti connect --host-key` prints the host's public key, as 64 hex
//! digits on one line, for a device that has pinned no host yet to hold the
//! host to the first time it connects, learned through the same login it
//! connects through. Only the public key is printed; the private key it is read from
//! never leaves this process.
//!
//! How it ends is its exit status ([`ConnectExit`]).

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::client::is_closed;
use crate::platform::folders::{self, UserEnv};
use crate::platform::process_tree::{self, ProcessTree};
use crate::platform::socket::{Endpoint, LocalSocket, LocalStream, Native as NativeSocket};
use crate::platform::startup::register::{self, SignInSystem};
use crate::platform::startup::{self, HostStart, HostStartup as _, OnConnect, at_desktop};
use crate::server::{host_public_key, relay_endpoint};

/// How `floti connect` ended, which is its exit status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectExit {
    /// Standard input closed, so it closed the connection; or the host
    /// closed it. Either way, the connection ended as connections do.
    Closed,
    /// Anything not named below: folders that do not resolve, a read or
    /// write that failed.
    Failed,
    /// The command line was not `floti connect [--host-key]`.
    Usage,
    /// No Floti host is running for this user on this computer: nothing
    /// answered on its socket and none was started, or, for `--host-key`,
    /// no host has made a key.
    NoHost,
}

impl ConnectExit {
    /// The process's exit status.
    pub fn code(self) -> u8 {
        match self {
            Self::Closed => 0,
            Self::Failed => 1,
            Self::Usage => 2,
            Self::NoHost => 3,
        }
    }
}

/// The line `floti connect` writes when no host is running.
pub const NO_HOST_LINE: &str = "floti connect: no Floti host is running there.";

/// What `floti connect` was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectStep {
    /// Relay the protocol between standard input and output and the host.
    Relay,
    /// Print the host's public key.
    HostKey,
}

/// Runs `floti connect` for `step` and says how it ended.
pub fn run_connect(step: ConnectStep) -> ConnectExit {
    let env = UserEnv::from_process();
    match step {
        ConnectStep::HostKey => print_host_key(&env),
        ConnectStep::Relay => {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(err) => return fail(ConnectExit::Failed, &format!("could not start: {err}")),
            };
            let exit = runtime.block_on(relay(&env));
            // A read of standard input may still be waiting; it goes with
            // the process.
            runtime.shutdown_background();
            exit
        }
    }
}

fn print_host_key(env: &UserEnv) -> ConnectExit {
    let folders = match folders::resolve(env) {
        Ok(folders) => folders,
        Err(err) => return fail(ConnectExit::Failed, &err.to_string()),
    };
    match host_public_key(&folders.data) {
        Ok(Some(key)) => {
            let mut out = std::io::stdout().lock();
            match writeln!(out, "{}", key.to_hex()).and_then(|()| out.flush()) {
                Ok(()) => ConnectExit::Closed,
                Err(err) => fail(
                    ConnectExit::Failed,
                    &format!("could not write to standard output: {err}"),
                ),
            }
        }
        Ok(None) => no_host(),
        Err(err) => fail(ConnectExit::Failed, &err.to_string()),
    }
}

async fn relay(env: &UserEnv) -> ConnectExit {
    let folders = match folders::resolve(env) {
        Ok(folders) => folders,
        Err(err) => return fail(ConnectExit::Failed, &err.to_string()),
    };
    let endpoint = relay_endpoint(&folders);
    let scheduler = at_desktop::task_scheduler();
    // A task Task Scheduler will not delete runs nothing by itself, and is
    // no reason to refuse the connection.
    let _ = at_desktop::remove_left(&scheduler, &folders.data, &at_desktop::may_run);
    let socket = match NativeSocket.connect(&endpoint).await {
        Ok(socket) => socket,
        Err(_) => match start_where_none(&scheduler, env, &folders.data, &endpoint).await {
            Some(Ok(socket)) => socket,
            Some(Err(why)) => return fail(ConnectExit::NoHost, &why),
            None => return no_host(),
        },
    };
    let (mut from_host, mut to_host) = tokio::io::split(socket);
    // Both directions run at once, so a reader that is slow on one side
    // never holds up the other.
    let up = async {
        let mut stdin = tokio::io::stdin();
        let mut buf = vec![0; CHUNK];
        loop {
            let n = match stdin.read(&mut buf).await {
                Ok(0) => {
                    let _ = to_host.shutdown().await;
                    return ConnectExit::Closed;
                }
                Ok(n) => n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => {
                    return fail(
                        ConnectExit::Failed,
                        &format!("could not read standard input: {err}"),
                    );
                }
            };
            match to_host.write_all(&buf[..n]).await {
                Ok(()) => {}
                Err(err) if is_closed(&err) => return ConnectExit::Closed,
                Err(err) => {
                    return fail(
                        ConnectExit::Failed,
                        &format!("could not write to the host: {err}"),
                    );
                }
            }
        }
    };
    let down = async {
        let mut stdout = tokio::io::stdout();
        let mut buf = vec![0; CHUNK];
        loop {
            let n = match from_host.read(&mut buf).await {
                Ok(0) => return ConnectExit::Closed,
                Ok(n) => n,
                Err(err) if is_closed(&err) => return ConnectExit::Closed,
                Err(err) => {
                    return fail(
                        ConnectExit::Failed,
                        &format!("could not read from the host: {err}"),
                    );
                }
            };
            if let Err(err) = async {
                stdout.write_all(&buf[..n]).await?;
                stdout.flush().await
            }
            .await
            {
                return fail(
                    ConnectExit::Failed,
                    &format!("could not write to standard output: {err}"),
                );
            }
        }
    };
    tokio::select! {
        exit = up => exit,
        exit = down => exit,
    }
}

/// Starts a host where none answers on `endpoint`, as this OS's rule for a
/// connection says ([`startup::on_connect`]), and answers a connection to it,
/// or why none came up; `None` where the rule starts none.
async fn start_where_none(
    scheduler: &dyn SignInSystem,
    env: &UserEnv,
    data: &Path,
    endpoint: &Endpoint,
) -> Option<Result<LocalStream, String>> {
    match startup::on_connect(env, data) {
        OnConnect::Start { env_remove } => {
            Some(start_host(endpoint, env_remove, START_DEADLINE).await)
        }
        OnConnect::StartAtDesktop { or_from_login } => {
            let at_the_desktop = start_at_desktop(scheduler, env, data, endpoint).await;
            Some(match (at_the_desktop, or_from_login) {
                (Ok(socket), _) => Ok(socket),
                (Err(_), Some(env_remove)) => {
                    start_host(endpoint, env_remove, START_DEADLINE).await
                }
                (Err(why), None) => Err(at_desktop::refusal(&why)),
            })
        }
        OnConnect::NoHost => None,
    }
}

/// Starts a host on `folders`, on which none answers, for `floti restart`, and
/// waits until it does: by the rule a connection starts one by, else through
/// the service `floti setup` registered, else, where nothing is registered,
/// detached from this login where a host may start from it.
///
/// # Errors
///
/// Why no host came up.
pub async fn start_for_restart(env: &UserEnv, folders: &folders::Folders) -> Result<(), String> {
    let endpoint = relay_endpoint(folders);
    let scheduler = at_desktop::task_scheduler();
    let by_rule = start_where_none(&scheduler, env, &folders.data, &endpoint);
    if let Some(started) = by_rule.await {
        return started.map(drop);
    }
    let exe = std::env::current_exe()
        .map_err(|err| format!("could not tell where this floti is: {err}"))?;
    let registered = startup::Native
        .host_start(&exe)
        .map_err(|err| err.to_string())?;
    if let (HostStart::AtSignIn(definition), Some(home)) = (registered, &env.home)
        && register::start_registered(&register::NativeSystem, &definition, home)?
    {
        return answering(&endpoint, START_DEADLINE).await;
    }
    match startup::launch_refusal(env, startup::account()) {
        Some(why) => Err(why),
        None => start_host(&endpoint, &[], START_DEADLINE).await.map(drop),
    }
}

/// Waits up to `within` for a host to answer on `endpoint`.
async fn answering(endpoint: &Endpoint, within: Duration) -> Result<(), String> {
    let deadline = Instant::now() + within;
    while NativeSocket.connect(endpoint).await.is_err() {
        if Instant::now() >= deadline {
            return Err(format!(
                "the Floti host the service manager started did not answer within {within:?}."
            ));
        }
        tokio::time::sleep(LOOK_AGAIN).await;
    }
    Ok(())
}

const CHUNK: usize = 64 * 1024;

pub use crate::platform::startup::START_ON_CONNECT_FILE;

/// Why `floti connect` started no host that outlives the connection: the job
/// its login runs in would let the host start only inside that job, which
/// ends what it holds when the connection closes.
pub const ENDS_WITH_LOGIN: &str = "this login cannot start a Floti host that outlives it, because the job it runs in would end the host when the connection closes.";

/// How long `floti connect` waits for a host it started to answer.
pub const START_DEADLINE: Duration = Duration::from_secs(60);

/// How long it waits for one it started at the desktop: less than a client
/// waits for `floti connect` (the phone app 30 s), so its user sees why.
pub const DESKTOP_START_DEADLINE: Duration = Duration::from_secs(20);

/// How often it looks.
const LOOK_AGAIN: Duration = Duration::from_millis(100);

/// Starts `floti host`, this executable, in the user's desktop session
/// ([`at_desktop::start`]), and waits up to [`DESKTOP_START_DEADLINE`] for it
/// to answer on `endpoint`.
async fn start_at_desktop(
    scheduler: &dyn SignInSystem,
    env: &UserEnv,
    data: &Path,
    endpoint: &Endpoint,
) -> Result<LocalStream, String> {
    let exe = std::env::current_exe()
        .map_err(|err| format!("could not tell where this floti is: {err}"))?;
    let answered = async {
        let deadline = Instant::now() + DESKTOP_START_DEADLINE;
        loop {
            match NativeSocket.connect(endpoint).await {
                Ok(socket) => return Some(socket),
                Err(_) if Instant::now() >= deadline => return None,
                Err(_) => tokio::time::sleep(LOOK_AGAIN).await,
            }
        }
    };
    at_desktop::start(scheduler, env, &exe, data, answered).await
}

/// Starts `floti host`, this executable, detached
/// ([`ProcessTree::start_detached`](crate::platform::process_tree::ProcessTree::start_detached)):
/// outside this process's tie, so it outlives the connection that started
/// it, holding none of the connection's pipes, so the connection ends when
/// its transport does, and with no console on Windows, without the
/// variables `env_remove` names. A host that could start only in a job that
/// ends it with this connection is a failure ([`ENDS_WITH_LOGIN`]). Waits up
/// to `within` for it to answer on `endpoint`. A host that cannot start says
/// why in its own log; this says that it did not answer, with how it exited
/// when it did.
async fn start_host(
    endpoint: &Endpoint,
    env_remove: &[&str],
    within: Duration,
) -> Result<LocalStream, String> {
    let exe = std::env::current_exe()
        .map_err(|err| format!("could not tell where this floti is: {err}"))?;
    let detached = process_tree::Native
        .start_detached(&exe, &["host"], env_remove)
        .map_err(|err| format!("could not start the Floti host: {err}"))?;
    let mut child = outliving_or_ended(detached)?;
    let deadline = Instant::now() + within;
    loop {
        if let Ok(socket) = NativeSocket.connect(endpoint).await {
            return Ok(socket);
        }
        // A second connect may have started one first: that one answers.
        if let Some(code) = child.exited()
            && code != Some(0)
            && NativeSocket.connect(endpoint).await.is_err()
            && code != Some(i32::from(crate::ALREADY_RUNNING_EXIT))
        {
            let how = code.map_or_else(|| "killed".to_owned(), |code| format!("exit code {code}"));
            return Err(format!(
                "the Floti host it started there exited ({how}) before it answered."
            ));
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "the Floti host it started there did not answer within {within:?}."
            ));
        }
        tokio::time::sleep(LOOK_AGAIN).await;
    }
}

/// The host `detached` started, when it outlives this connection. One that
/// could start only inside a job that ends with this connection is ended at
/// once, before it starts a session keeper of its own in that job, and the
/// connection fails with [`ENDS_WITH_LOGIN`]: no host is left starting.
fn outliving_or_ended(
    mut detached: process_tree::Detached,
) -> Result<Box<dyn process_tree::Started>, String> {
    if detached.outlives_this_process() {
        Ok(detached.process)
    } else {
        detached.process.end();
        Err(ENDS_WITH_LOGIN.to_owned())
    }
}

fn no_host() -> ConnectExit {
    say(NO_HOST_LINE);
    ConnectExit::NoHost
}

/// Says `why` on standard error, as one line, and ends with `exit`.
fn fail(exit: ConnectExit, why: &str) -> ConnectExit {
    say(&format!(
        "floti connect: {}",
        why.replace(['\r', '\n'], " ")
    ));
    exit
}

fn say(line: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{line}").and_then(|()| err.flush());
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::{ENDS_WITH_LOGIN, outliving_or_ended};
    use crate::platform::process_tree::{Detached, Outliving, Started};

    /// A host that runs until it is ended, which it records.
    struct Running(Arc<AtomicBool>);

    impl Started for Running {
        fn exited(&mut self) -> Option<Option<i32>> {
            None
        }

        fn end(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    fn started(outliving: Outliving) -> (Detached, Arc<AtomicBool>) {
        let ended = Arc::new(AtomicBool::new(false));
        let detached = Detached {
            process: Box::new(Running(Arc::clone(&ended))),
            outliving,
        };
        (detached, ended)
    }

    #[test]
    fn a_host_that_could_start_only_in_a_job_ending_with_the_connection_is_ended_and_the_connection_says_so()
     {
        let (detached, ended) = started(Outliving::InJob {
            ends_with_job: true,
        });
        let Err(why) = outliving_or_ended(detached) else {
            panic!("a host in a job that ends with the connection was kept");
        };
        assert_eq!(why, ENDS_WITH_LOGIN);
        assert!(ended.load(Ordering::SeqCst), "the host was left starting");
        assert_eq!(why.matches(". ").count(), 0, "one sentence: {why}");
    }

    #[test]
    fn a_host_that_outlives_the_connection_is_kept_running() {
        for outliving in [
            Outliving::Apart,
            Outliving::InJob {
                ends_with_job: false,
            },
        ] {
            let (detached, ended) = started(outliving);
            assert!(outliving_or_ended(detached).is_ok(), "{outliving:?}");
            assert!(!ended.load(Ordering::SeqCst), "{outliving:?}: ended");
        }
    }
}
