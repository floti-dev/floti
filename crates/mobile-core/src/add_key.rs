//! Adding the phone's key to a computer, over a login with the password the
//! user typed for it. The password is used for that one login and is kept
//! nowhere.

use std::sync::Arc;
use std::time::Duration;

use floti_route::LastTime;
use tokio::task::JoinSet;

use crate::authorized_keys::{DONE, KeyLine, script};
use crate::connection::{RUNTIME, invalid, parse_pin};
use crate::error::{AddKeyError, ConnectError};
use crate::floti::SYSTEM_LINE;
use crate::heard::Heard;
use crate::keys::ssh_public_key;
use crate::ssh::{Password, SshSession, SshTarget};
use crate::steps::Steps;

/// How long adding the key may take in all. A server may hold a wrong
/// password's answer back for some seconds.
const DEADLINE: Duration = Duration::from_secs(30);

/// Which computer to add the phone's key to, and as whom.
#[derive(Clone, uniffi::Record)]
pub struct AddKeyOptions {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// The key the server proved when it refused the phone's, or the pinned
    /// one. The password goes to no other.
    pub ssh_host_key: String,
    /// The phone's SSH key: its public point, uncompressed.
    pub ssh_public_point: Vec<u8>,
    /// What the key is called there.
    pub comment: String,
}

/// Logs in with `password` and adds the phone's key for that user, unless it
/// is there already. That the server takes the key is for a connection made
/// with it to show.
#[uniffi::export]
pub async fn add_key(options: AddKeyOptions, password: String) -> Result<(), AddKeyError> {
    let password = Password::new(password);
    let at = options.host.clone();
    // Dropped by a caller that gave up, it ends what it runs.
    let mut adding = JoinSet::new();
    let steps = Arc::new(Steps::default());
    let walked = Arc::clone(&steps);
    adding.spawn_on(
        // Made on the runtime: the thread that polls this has none.
        async move { tokio::time::timeout(DEADLINE, add(options, password, &walked)).await },
        RUNTIME.handle(),
    );
    match adding.join_next().await {
        Some(Ok(Ok(added))) => added,
        Some(Ok(Err(_))) => Err(steps.out_of_time(at, "it did not finish in time").into()),
        Some(Err(_)) | None => Err(AddKeyError::NotConnected {
            error: ConnectError::Failed {
                at,
                reason: "adding the key ended early".to_owned(),
            },
        }),
    }
}

async fn add(options: AddKeyOptions, password: Password, steps: &Steps) -> Result<(), AddKeyError> {
    let AddKeyOptions {
        host,
        port,
        user,
        ssh_host_key,
        ssh_public_point,
        comment,
    } = options;
    let key = KeyLine::new(
        ssh_public_key(&ssh_public_point).map_err(invalid)?,
        &comment,
    )
    .map_err(invalid)?;
    let server_key = parse_pin(Some(&ssh_host_key), "SSH host key")?
        .ok_or_else(|| invalid("no SSH host key was given"))?;
    let target = SshTarget {
        host,
        port,
        user,
        route: None,
        route_first: false,
        last: LastTime::default(),
    };
    let ssh =
        SshSession::open_with_password(&target, server_key, password, steps, &Heard::new()).await?;
    let system = ssh.look(SYSTEM_LINE).await?;
    let script = script(system.as_deref(), &key);
    let (said, output) = ssh.run_to_end(&script.line, script.input).await?;
    // A login that runs nothing it is asked to may well end with a 0.
    let added = output.status() == Some(0) && said.lines().any(|line| line.trim() == DONE);
    ssh.close().await;
    if added {
        return Ok(());
    }
    Err(AddKeyError::NotAdded {
        at: target.host,
        reason: match (output.last_words(), output.status()) {
            (Some(said), _) => said,
            (None, Some(status)) => {
                format!("what adds it ended with status {status} and did not say it had")
            }
            (None, None) => "the SSH connection ended".to_owned(),
        },
    })
}
