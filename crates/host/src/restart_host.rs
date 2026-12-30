//! What `floti restart` ([`floti_host::restart`]) does on this computer: it
//! talks to the running host as `floti update` does ([`crate::update_stop`]),
//! starts one as `floti connect` does, and finds and opens the desktop app as
//! an update does.
//!
//! The host may be older than this floti, so every hello names the protocol
//! the host said it speaks.

use std::io::{BufRead, IsTerminal, Write};
use std::time::{Duration, Instant};

use floti_host::bridge::BridgeExit;
use floti_host::client::Connection;
use floti_host::platform::folders::{self, Folders, UserEnv};
use floti_host::platform::installs::{self, Installs};
use floti_host::platform::process_table::{self, ProcessRow, ProcessTable};
use floti_host::platform::process_tree::{self, ProcessTree};
use floti_host::platform::terminal_size::{Foreground, Native as NativeTerminal};
use floti_host::restart::{self, Agreed, Ends, Options, Stopped, World};
use floti_host::session::{self, SESSION_ENV};
use floti_host::setup::desktop::can_ask;
use floti_host::{connect, update};
use floti_protocol::channel::{EventChannel, from_payload};
use floti_protocol::channels::common::{SessionRecord, SessionStatus};
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::sessions::{PlainTerminal, PtermList, SessionList};
use floti_protocol::message::{ClientInfo, ClientKind, RestartAsk, RestartState, Subscribe};
use floti_protocol::{Capability, Knowable, Message};
use tokio::runtime::Runtime;

use crate::update_stop::{
    HOST_EXIT_DEADLINE, Outcome, answered, as_host, as_new_device, follow, greet,
    host_exited_within, kind_of, next, request, send, stop_host, welcomed, why_of,
};
/// What this client is called in the host's list of attached devices.
const CLIENT_NAME: &str = "floti restart";

/// How long the host that starts is waited for: it takes the keeper and its
/// sessions back before it answers.
const BACK_WITHIN: Duration = Duration::from_secs(60);

const LOOK_AGAIN: Duration = Duration::from_millis(200);

/// Runs `floti restart` as `options` say, and answers its exit status.
pub fn run(options: &Options) -> u8 {
    let failed = |why: String| {
        eprintln!("floti restart: {why}");
        1
    };
    let env = UserEnv::from_process();
    // SAFETY: this process has only its main thread yet.
    unsafe { session::leave_session() };
    let folders = match folders::resolve(&env) {
        Ok(folders) => folders,
        Err(err) => return failed(err.to_string()),
    };
    if let Err(why) = restart::belongs(options, &env, &folders.data) {
        return failed(why);
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => return failed(format!("could not start: {err}")),
    };
    let mut world = ThisComputer {
        env: &env,
        folders: &folders,
        runtime,
        followed: None,
    };
    let status = restart::run(
        options,
        &env,
        &folders.data,
        &mut world,
        &mut std::io::stdout(),
    );
    // A wait for the host's exit that ran out may still be blocked.
    world.runtime.shutdown_background();
    status
}

struct ThisComputer<'a> {
    env: &'a UserEnv,
    folders: &'a Folders,
    runtime: Runtime,
    /// The connection the host was asked to follow the run file over, kept
    /// open so that a host whose last client was the desktop does not exit.
    followed: Option<Connection>,
}

impl World for ThisComputer<'_> {
    fn ask(&mut self) -> Result<Option<RestartState>, String> {
        match self.runtime.block_on(answered(state_of(self.folders))) {
            Ok(state) => Ok(Some(state)),
            Err(Outcome::Failed(BridgeExit::Unreachable, _)) => Ok(None),
            Err(failed) => Err(why_of(failed)),
        }
    }

    fn held(&mut self, host: &RestartState) -> Result<Vec<Ends>, String> {
        self.runtime
            .block_on(answered(held_by(self.folders, host)))
            .map_err(why_of)
    }

    fn left(&mut self) -> Vec<Ends> {
        restart::left_by_a_crash(self.folders, process_table::Native.processes())
    }

    fn confirm(&mut self, question: &str) -> Option<bool> {
        let stdin = std::io::stdin();
        let somebody = can_ask(
            stdin.is_terminal(),
            std::io::stdout().is_terminal(),
            NativeTerminal.owns_standard_input(),
        );
        // A session's shell is its agent's, whatever terminal it has.
        if !somebody || self.env.var(SESSION_ENV).is_some() {
            return None;
        }
        print!("{question}");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = stdin.lock().read_line(&mut answer);
        Some(matches!(
            answer.trim().to_ascii_lowercase().as_str(),
            "y" | "yes"
        ))
    }

    fn in_keeper(&mut self) -> bool {
        // One that cannot be told runs apart, which is right either way.
        self.env.var(SESSION_ENV).is_some()
            || process_table::Native.processes().map_or(true, |rows| {
                restart::in_the_keeper(&rows, std::process::id(), &self.folders.data)
            })
    }

    fn hand_over(&mut self, agreed: &Agreed) -> Result<(), String> {
        let floti = std::env::current_exe()
            .map_err(|err| format!("could not tell where this floti is: {err}"))?;
        let args = restart::apart_args(&self.folders.data, agreed);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        process_tree::Native
            .start_lasting(&floti, &args)
            .map_err(|err| format!("could not run {}: {err}.", floti.display()))
    }

    fn desktop(&mut self) -> Option<Vec<(String, String)>> {
        let app = installs::Native.desktop(self.env)?;
        let rows: Vec<ProcessRow> = process_table::Native.processes().unwrap_or_default();
        rows.iter()
            // Another user of this computer may have the same app open.
            .find(|row| {
                installs::Native.is_desktop_process(&app, row)
                    && process_table::Native.is_mine(row.pid)
            })
            .map(|row| installs::Native.display_env(row.pid))
    }

    fn follow(&mut self, host: &RestartState) -> Result<(), String> {
        let folders = self.folders;
        let followed = self.runtime.block_on(answered(async {
            let mut connection = as_new_device(folders).await?;
            follow(&mut connection, host.protocol, CLIENT_NAME).await?;
            Ok(connection)
        }));
        self.followed = Some(followed.map_err(why_of)?);
        Ok(())
    }

    fn open_desktop(&mut self, display: &[(String, String)]) -> Result<(), String> {
        let app = installs::Native
            .desktop(self.env)
            .ok_or("it is not installed any more")?;
        update::open_native(&app, display)
    }

    fn relaunch(&mut self, host: &RestartState) -> Result<Stopped, String> {
        let folders = self.folders;
        let stopped = self.runtime.block_on(async {
            let mut connection = answered(async {
                let mut connection = as_host(folders).await?;
                welcomed(&mut connection, host.protocol).await?;
                stop_host(&mut connection, HostStopReason::Relaunch).await?;
                Ok(connection)
            })
            .await?;
            // The host keeps this connection open until it has stopped taking
            // new ones, so whoever answers after it has closed is the next
            // host.
            tokio::time::timeout(HOST_EXIT_DEADLINE, async {
                while next(&mut connection).await.is_ok() {}
            })
            .await
            .map_err(|_| {
                Outcome::Failed(
                    BridgeExit::Failed,
                    format!("the host had not stopped within {HOST_EXIT_DEADLINE:?}"),
                )
            })
        });
        self.followed = None;
        match stopped {
            Ok(()) => Ok(Stopped::Relaunching),
            Err(Outcome::Failed(BridgeExit::Unreachable, _)) => Ok(Stopped::NoHost),
            Err(failed) => Err(format!(
                "Floti host could not be restarted: {}.",
                why_of(failed)
            )),
        }
    }

    fn start(&mut self) -> Result<(), String> {
        self.runtime.block_on(async {
            // One that has stopped answering may still be on its way out.
            host_exited_within(&self.folders.data, HOST_EXIT_DEADLINE).await?;
            connect::start_for_restart(self.env, self.folders).await
        })
    }

    fn back(&mut self) -> Result<RestartState, String> {
        let deadline = Instant::now() + BACK_WITHIN;
        loop {
            let why = match self.ask() {
                Ok(Some(state)) => return Ok(state),
                Ok(None) => "nothing answers".to_owned(),
                Err(why) => why,
            };
            if Instant::now() >= deadline {
                return Err(format!(
                    "Floti host did not come back within {BACK_WITHIN:?}: {why}. Its log is in {}.",
                    self.folders.logs.display()
                ));
            }
            std::thread::sleep(LOOK_AGAIN);
        }
    }

    fn is_alive(&self, pid: u32) -> Knowable<bool> {
        process_tree::Native.is_alive(pid)
    }

    fn pause(&mut self, wait: Duration) {
        std::thread::sleep(wait);
    }
}

/// What the host on `folders` says of a restart. It closes the connection
/// after its answer, and changes nothing.
async fn state_of(folders: &Folders) -> Result<RestartState, Outcome> {
    let mut connection = as_new_device(folders).await?;
    send(
        &mut connection,
        &Message::RestartAsk(RestartAsk {
            client: ClientInfo {
                name: CLIENT_NAME.to_owned(),
                kind: ClientKind::Other,
                device_name: None,
            },
        }),
    )
    .await?;
    match next(&mut connection).await? {
        Message::RestartState(state) => Ok(state),
        other => Err(Outcome::Failed(
            BridgeExit::Failed,
            format!("the host answered with {}", kind_of(&other)),
        )),
    }
}

/// Each running session and open plain terminal of the host on `folders`.
async fn held_by(folders: &Folders, host: &RestartState) -> Result<Vec<Ends>, Outcome> {
    const TERMINALS: u64 = 1;
    let mut connection = as_new_device(folders).await?;
    greet(
        &mut connection,
        host.protocol,
        CLIENT_NAME,
        ClientKind::Other,
        &[Capability::Terminal],
    )
    .await?;
    let sessions = request::<SessionList>(&mut connection, &()).await?;
    let mut held: Vec<Ends> = sessions
        .iter()
        .filter(|session| session.status == SessionStatus::Running)
        .map(|session| Ends::session(session.id, called(session)))
        .collect();
    send(
        &mut connection,
        &Message::Subscribe(Subscribe {
            subscription: TERMINALS,
            channel: PtermList::NAME.to_owned(),
            key: None,
        }),
    )
    .await?;
    let terminals: Option<Vec<PlainTerminal>> = loop {
        match next(&mut connection).await? {
            Message::Snapshot(snapshot) if snapshot.subscription == TERMINALS => {
                break from_payload(&snapshot.state).map(Some).map_err(|err| {
                    Outcome::Failed(BridgeExit::Failed, format!("its terminals: {err}"))
                })?;
            }
            Message::SubscriptionError(_) => break None,
            _ => {}
        }
    };
    match terminals {
        Some(terminals) => held.extend(
            terminals
                .iter()
                .map(|terminal| Ends::terminal(terminal.id, &terminal.folder)),
        ),
        None => held.push(Ends::cannot_tell(
            "Any plain terminal in it, which it did not say",
        )),
    }
    connection.close().await;
    Ok(held)
}

/// What a session is called on screen.
fn called(session: &SessionRecord) -> String {
    [&session.label, &session.title]
        .into_iter()
        .flatten()
        .find(|name| !name.trim().is_empty())
        .unwrap_or(&session.name)
        .clone()
}
