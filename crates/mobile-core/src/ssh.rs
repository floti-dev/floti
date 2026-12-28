//! The SSH half of a connection: reaching the server, holding it to its
//! pinned key, authenticating with a signature the OS keystore makes, or once
//! with a password to add the phone's key, and running `floti connect` there.
//!
//! The server's key is learned at the first connection and held to from then
//! on; nothing skips the check.

use std::borrow::Cow;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use floti_protocol::channels::route::RouteAddress;
use floti_route::{DialError, LastRelay, Trying, Way};
use russh::client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::agent::AgentIdentity;
use russh::keys::ssh_key::Signature;
use russh::keys::{Algorithm, EcdsaCurve, HashAlg, PublicKey, PublicKeyOrCertificate};
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, MethodKind, Preferred};
use tokio::time::Instant;
use zeroize::Zeroizing;

use crate::error::{AddKeyError, ConnectError, SignError};
use crate::heard::Heard;
use crate::reach::reach;
use crate::signature::ssh_blob;
use crate::steps::{Step, Steps};
use crate::stream::{HeldStream, Hold, Line};
use crate::ways::{HEAD_START, NotThrough, first};

/// How long saying goodbye to the server may take. One whose network has gone
/// cannot be told.
const FAREWELL: Duration = Duration::from_secs(1);

/// The most of a program's standard error that is kept, from its start.
const STDERR_LIMIT: usize = 4 * 1024;

/// The most a program run for its answer may write.
const ANSWER_LIMIT: usize = 4 * 1024;

/// The phone's SSH key, held by the OS keystore: the app implements it.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait SshSigner: Send + Sync {
    /// ECDSA on P-256 over the SHA-256 of `data`, as the keystore answers:
    /// DER, X9.62's `SEQUENCE { r, s }`.
    async fn sign(&self, data: Vec<u8>) -> Result<Vec<u8>, SignError>;
}

/// Where the SSH server is and who to be there.
#[derive(Debug, Clone)]
pub struct SshTarget {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Its host's address from anywhere, where the phone was told one.
    pub route: Option<RouteAddress>,
    /// That address led there last, so it is tried at once.
    pub route_first: bool,
    /// The relay it went through then.
    pub last_relay: Option<LastRelay>,
}

impl SshTarget {
    /// The host as errors name it.
    pub fn at(&self) -> &str {
        &self.host
    }
}

/// A password the user typed, wiped once it is let go. It has no `Debug`, so
/// nothing can print it.
pub struct Password(Zeroizing<String>);

impl Password {
    pub fn new(text: String) -> Self {
        Self(Zeroizing::new(text))
    }
}

/// Why the route did not lead to the pinned server.
enum Astray {
    /// It broke off, or nothing answered.
    OnTheWay,
    /// The host does not take the address.
    Refused,
    /// The port the host passes it on to is another SSH server's.
    Elsewhere,
}

impl From<Astray> for NotThrough {
    fn from(astray: Astray) -> Self {
        match astray {
            Astray::OnTheWay => Self::Again,
            Astray::Refused | Astray::Elsewhere => Self::Never,
        }
    }
}

/// A server that proved the key it is held to, and has let nobody in yet.
struct Reached {
    handle: Handle<ServerCheck>,
    server_key: PublicKey,
    at: String,
    hold: Hold,
    way: Option<Way>,
    relay: Option<LastRelay>,
}

impl Reached {
    /// Reaches `target`, by whichever of its ways gets there first. A server
    /// that proves another key than `pinned` is refused here, before anything
    /// is authenticated to it. It goes on trying until it is dropped.
    async fn new(
        target: &SshTarget,
        pinned: Option<PublicKey>,
        steps: &Steps,
        heard: &Arc<Heard>,
    ) -> Result<Self, ConnectError> {
        let plain = Self::plainly(target, pinned.clone(), steps, heard);
        let Some(route) = &target.route else {
            return plain.await;
        };
        // The route's steps are its own until it wins, and then the
        // connection's, from its start.
        let (whole, begun) = (steps, Instant::now());
        let head_start = if target.route_first {
            Duration::ZERO
        } else {
            HEAD_START
        };
        let pinned = &pinned;
        let (reached, routed) = first(
            async { plain.await.map(|reached| (reached, None)) },
            head_start,
            |heard| async move {
                let steps = Steps::begun(Step::Tcp, begun);
                let through = Self::through(target, route, pinned.clone(), &steps, &heard).await;
                if let Err(Astray::Elsewhere) = through {
                    whole.led_elsewhere();
                }
                Ok((through?, Some(steps)))
            },
            heard,
        )
        .await
        .map_err(|error| whole.or_elsewhere(error))?;
        if let Some(routed) = routed {
            steps.go_on_from(routed);
        }
        Ok(reached)
    }

    /// Reaches `target` at the address the user gave.
    async fn plainly(
        target: &SshTarget,
        pinned: Option<PublicKey>,
        steps: &Steps,
        heard: &Arc<Heard>,
    ) -> Result<Self, ConnectError> {
        let unreachable = |err: std::io::Error| ConnectError::Unreachable {
            at: target.at().to_owned(),
            reason: err.to_string(),
        };
        let stream = reach(&target.host, target.port, steps)
            .await
            .map_err(unreachable)?;
        heard.note(0);
        // Keystrokes are small and must not wait for one another.
        stream.set_nodelay(true).map_err(unreachable)?;
        Self::on(Line::Tcp(stream), target.at(), pinned, steps, heard).await
    }

    /// Reaches `target` by `route`.
    async fn through(
        target: &SshTarget,
        route: &RouteAddress,
        pinned: Option<PublicKey>,
        steps: &Steps,
        heard: &Arc<Heard>,
    ) -> Result<Self, Astray> {
        let trying = Trying {
            last: target.last_relay.as_ref(),
            heard: Some(&|| heard.note(0)),
        };
        let dialled = floti_route::dial(route, trying).await;
        let stream = dialled.map_err(|err| match err {
            DialError::BadAddress(_) | DialError::Refused => Astray::Refused,
            DialError::NoSsh | DialError::NotReached => Astray::OnTheWay,
        })?;
        let line = Line::Route(Box::new(stream));
        Self::on(line, target.at(), pinned, steps, heard)
            .await
            .map_err(|err| match err {
                ConnectError::Unreachable { .. } | ConnectError::Failed { .. } => Astray::OnTheWay,
                // It proved another key, or has none of the pinned one's kind.
                _ => Astray::Elsewhere,
            })
    }

    /// The key exchange with the server at the end of `line`.
    async fn on(
        line: Line,
        at: &str,
        pinned: Option<PublicKey>,
        steps: &Steps,
        heard: &Arc<Heard>,
    ) -> Result<Self, ConnectError> {
        let at = at.to_owned();
        let unreachable = |reason: String| ConnectError::Unreachable {
            at: at.clone(),
            reason,
        };
        let failed = |reason: String| ConnectError::Failed {
            at: at.clone(),
            reason,
        };
        let (way, relay) = (line.way(), line.relay());
        steps.begin(Step::KeyExchange);
        let offered = Arc::new(Mutex::new(None));
        let check = ServerCheck {
            pinned: pinned.clone(),
            offered: Arc::clone(&offered),
        };
        // Dropped with this attempt, it ends what russh was given.
        let (stream, hold) = HeldStream::new(line, Arc::clone(heard));
        let connected =
            client::connect_stream(Arc::new(config(pinned.as_ref())), stream, check).await;
        let offered = offered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let handle = match (connected, &pinned, &offered) {
            (Ok(handle), _, _) => handle,
            (Err(_), Some(pinned), Some(offered)) if !same_key(pinned, offered) => {
                return Err(ConnectError::SshHostKeyChanged {
                    at,
                    pinned: fingerprint(pinned),
                    offered: fingerprint(offered),
                });
            }
            (Err(russh::Error::NoCommonAlgo { kind, theirs, .. }), _, _) => {
                return Err(ConnectError::NoCommonAlgorithm {
                    at,
                    reason: format!("its {kind:?} algorithms are {}", theirs.join(", ")),
                });
            }
            (Err(err), _, _) if hold.negotiating() => return Err(failed(err.to_string())),
            (Err(err), _, _) => return Err(unreachable(err.to_string())),
        };
        let server_key = offered.ok_or_else(|| failed("it proved no key".to_owned()))?;
        Ok(Self {
            handle,
            server_key,
            at,
            hold,
            way,
            relay,
        })
    }

    fn logged_in(self) -> SshSession {
        SshSession {
            handle: self.handle,
            server_key: self.server_key,
            at: self.at,
            _hold: self.hold,
            way: self.way,
            relay: self.relay,
        }
    }
}

/// An SSH login on the host's computer. Dropping it ends the connection.
pub struct SshSession {
    handle: Handle<ServerCheck>,
    server_key: PublicKey,
    at: String,
    _hold: Hold,
    way: Option<Way>,
    relay: Option<LastRelay>,
}

impl SshSession {
    /// Logs in to `target` as the holder of `key`, whose signatures `signer`
    /// makes. A server that proves another key than `pinned` is refused
    /// before anything is authenticated to it.
    pub async fn open(
        target: &SshTarget,
        pinned: Option<PublicKey>,
        key: PublicKey,
        signer: Arc<dyn SshSigner>,
        steps: &Steps,
        heard: &Arc<Heard>,
    ) -> Result<Self, ConnectError> {
        let mut server = Reached::new(target, pinned, steps, heard).await?;
        steps.begin(Step::SignIn);
        let signed = server
            .handle
            .authenticate_publickey_with(&target.user, key, None, &mut KeystoreAuth(signer))
            .await;
        match signed {
            Ok(AuthResult::Success) => Ok(server.logged_in()),
            Ok(AuthResult::Failure {
                remaining_methods,
                partial_success,
            }) => Err(not_let_in(
                partial_success,
                remaining_methods.is_empty(),
                server.at,
                &server.server_key,
            )),
            Err(AuthError::Sign(reason)) => Err(ConnectError::SigningFailed { reason }),
            Err(AuthError::Ssh) => Err(login_ended(server.at)),
        }
    }

    /// Logs in to `target` with `password`, which is sent once at most and
    /// only to a server that proves `server_key`.
    pub async fn open_with_password(
        target: &SshTarget,
        server_key: PublicKey,
        password: Password,
        steps: &Steps,
        heard: &Arc<Heard>,
    ) -> Result<Self, AddKeyError> {
        let mut server = Reached::new(target, Some(server_key), steps, heard).await?;
        steps.begin(Step::SignIn);
        let signed_in = sign_in(&mut server.handle, &target.user, &password).await;
        // Its only use is over.
        drop(password);
        let at = server.at.clone();
        match signed_in {
            Ok(()) => Ok(server.logged_in()),
            Err(NotSignedIn::Wrong) => Err(AddKeyError::WrongPassword { at }),
            Err(NotSignedIn::NotTaken) => Err(AddKeyError::NoPassword { at }),
            Err(NotSignedIn::Ended) => Err(login_ended(at).into()),
        }
    }

    /// The key the server proved.
    pub fn server_key(&self) -> &PublicKey {
        &self.server_key
    }

    /// Which way it goes, for one that may go through a relay.
    pub fn way(&self) -> Option<Way> {
        self.way.clone()
    }

    /// The relay that led there, where one did.
    pub fn relay(&self) -> Option<&LastRelay> {
        self.relay.as_ref()
    }

    /// Runs `line` in the login's shell there.
    pub async fn run(&self, line: &str) -> Result<RemoteProgram, ConnectError> {
        let failed = |err: russh::Error| ConnectError::Failed {
            at: self.at.clone(),
            reason: err.to_string(),
        };
        let channel = self.handle.channel_open_session().await.map_err(failed)?;
        channel.exec(true, line).await.map_err(failed)?;
        let (read, write) = channel.split();
        Ok(RemoteProgram {
            output: RemoteOutput {
                read,
                stderr: Vec::new(),
                status: None,
            },
            input: write,
        })
    }

    /// Runs `line` to its end and answers what it wrote on standard output.
    /// One that fails is the error [`RemoteOutput::failure`] makes of it.
    pub async fn answer(&self, line: &str) -> Result<String, ConnectError> {
        let (answer, output) = self.run_to_end(line, String::new()).await?;
        match output.status {
            Some(0) => Ok(answer),
            _ => Err(output.failure(&self.at)),
        }
    }

    /// What `line` wrote on standard output, or `None` when it ended badly,
    /// as a line that looks for something not there does.
    pub async fn look(&self, line: &str) -> Result<Option<String>, ConnectError> {
        let (answer, output) = self.run_to_end(line, String::new()).await?;
        match output.status {
            Some(0) => Ok(Some(answer)),
            Some(_) => Ok(None),
            None => Err(output.failure(&self.at)),
        }
    }

    /// Runs `line`, given `input` to read and nothing after it, and answers
    /// what it wrote on standard output and how it ended.
    pub async fn run_to_end(
        &self,
        line: &str,
        input: String,
    ) -> Result<(String, RemoteOutput), ConnectError> {
        let program = self.run(line).await?;
        let mut output = program.output;
        // A program already gone reads nothing, and how it ended says why.
        if !input.is_empty() {
            let _ = program.input.data_bytes(input).await;
        }
        let _ = program.input.eof().await;
        let mut answer = Vec::new();
        while let Some(data) = output.next().await {
            if answer.len() + data.len() > ANSWER_LIMIT {
                return Err(ConnectError::Failed {
                    at: self.at.clone(),
                    reason: format!("`{line}` answered more than was asked"),
                });
            }
            answer.extend_from_slice(&data);
        }
        Ok((String::from_utf8_lossy(&answer).into_owned(), output))
    }

    /// Says goodbye to the server, and ends the connection.
    pub async fn close(mut self) {
        let goodbye = async {
            // A connection already gone has nobody to say it to.
            let _ = self
                .handle
                .disconnect(russh::Disconnect::ByApplication, "", "")
                .await;
            // Its task ends once that is sent; how is of no use to anyone.
            let _ = (&mut self.handle).await;
        };
        let _ = tokio::time::timeout(FAREWELL, goodbye).await;
    }
}

const LOGIN_ENDED: &str = "the SSH server ended the login";

fn login_ended(at: String) -> ConnectError {
    ConnectError::Failed {
        at,
        reason: LOGIN_ENDED.to_owned(),
    }
}

/// How often a server may ask while it signs one user in. PAM asks once more
/// with no prompt after a right password.
const ROUNDS: usize = 4;

/// Why a password did not let the user in.
#[derive(Debug, PartialEq, Eq)]
enum NotSignedIn {
    Wrong,
    /// The server takes none, or wants something beside it.
    NotTaken,
    /// The server ended the connection.
    Ended,
}

/// Signs `user` in with `password`, by SSH's `password` where the server
/// offers it, else by `keyboard-interactive` when that asks for one hidden
/// answer. Which it offers is asked first, so a server that takes no password
/// is sent none.
///
/// russh wipes the copy it sends as a `password`. The one that answers
/// `keyboard-interactive`, and the packet either is sent in, it lets go as
/// they are.
async fn sign_in(
    handle: &mut Handle<ServerCheck>,
    user: &str,
    password: &Password,
) -> Result<(), NotSignedIn> {
    let ended = |_: russh::Error| NotSignedIn::Ended;
    let offered = match handle.authenticate_none(user).await.map_err(ended)? {
        AuthResult::Success => return Ok(()),
        AuthResult::Failure {
            remaining_methods, ..
        } => remaining_methods,
    };
    if offered.is_empty() {
        return Err(NotSignedIn::Ended);
    }
    if offered.contains(&MethodKind::Password) {
        let answer = handle
            .authenticate_password(user, password.0.as_str())
            .await
            .map_err(ended)?;
        return match answer {
            AuthResult::Success => Ok(()),
            AuthResult::Failure {
                remaining_methods,
                partial_success,
            } => Err(not_signed_in(partial_success, remaining_methods.is_empty())),
        };
    }
    if !offered.contains(&MethodKind::KeyboardInteractive) {
        return Err(NotSignedIn::NotTaken);
    }
    let mut asked = handle
        .authenticate_keyboard_interactive_start(user, None)
        .await
        .map_err(ended)?;
    let mut answered = false;
    for _ in 0..ROUNDS {
        let answers = match asked {
            KeyboardInteractiveAuthResponse::Success => return Ok(()),
            KeyboardInteractiveAuthResponse::Failure {
                remaining_methods,
                partial_success,
            } => {
                let refused = not_signed_in(partial_success, remaining_methods.is_empty());
                return Err(match refused {
                    NotSignedIn::Wrong if !answered => NotSignedIn::NotTaken,
                    refused => refused,
                });
            }
            KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => match &prompts[..] {
                [] => Vec::new(),
                [prompt] if !prompt.echo && !answered => {
                    answered = true;
                    vec![password.0.as_str().to_owned()]
                }
                _ => return Err(NotSignedIn::NotTaken),
            },
        };
        asked = handle
            .authenticate_keyboard_interactive_respond(answers)
            .await
            .map_err(ended)?;
    }
    Err(NotSignedIn::NotTaken)
}

/// What a server's no to a password means, read as [`not_let_in`] reads one.
fn not_signed_in(partial_success: bool, no_methods: bool) -> NotSignedIn {
    if partial_success {
        NotSignedIn::NotTaken
    } else if no_methods {
        NotSignedIn::Ended
    } else {
        NotSignedIn::Wrong
    }
}

/// Why a login whose signature was made did not let the phone in. russh
/// answers a connection that ended before the server did as a refusal that
/// names no method to go on with, which a server's own always does.
fn not_let_in(
    partial_success: bool,
    no_methods: bool,
    at: String,
    server_key: &PublicKey,
) -> ConnectError {
    if partial_success {
        ConnectError::Failed {
            at,
            reason: "the SSH server accepts this phone's key and asks for a second way to sign in, which the app does not have".to_owned(),
        }
    } else if no_methods {
        login_ended(at)
    } else {
        match server_key.to_openssh() {
            Ok(host_key) => ConnectError::SshKeyRefused {
                at,
                host_key,
                fingerprint: fingerprint(server_key),
            },
            Err(err) => ConnectError::Failed {
                at,
                reason: err.to_string(),
            },
        }
    }
}

/// A program running on the host's computer.
pub struct RemoteProgram {
    pub output: RemoteOutput,
    pub input: ChannelWriteHalf<client::Msg>,
}

/// What a remote program writes, and how it ended.
pub struct RemoteOutput {
    read: ChannelReadHalf,
    stderr: Vec<u8>,
    status: Option<u32>,
}

impl RemoteOutput {
    /// The next bytes of its standard output, or `None` once it has ended.
    /// Its standard error and exit status are kept on the way.
    pub async fn next(&mut self) -> Option<Bytes> {
        loop {
            match self.read.wait().await? {
                ChannelMsg::Data { data } => return Some(data),
                ChannelMsg::ExtendedData { data, .. } => {
                    let room = STDERR_LIMIT.saturating_sub(self.stderr.len());
                    self.stderr.extend_from_slice(&data[..data.len().min(room)]);
                }
                ChannelMsg::ExitStatus { exit_status } => self.status = Some(exit_status),
                // The server would not run it.
                ChannelMsg::Failure | ChannelMsg::Close => return None,
                // An exit status may follow the end of its output.
                _ => {}
            }
        }
    }

    /// Its exit status, once the server has said it.
    pub fn status(&self) -> Option<u32> {
        self.status
    }

    /// Why a `floti connect` that ended early did, from its status and what
    /// it said.
    pub fn failure(&self, at: &str) -> ConnectError {
        remote_failure(self.status, &String::from_utf8_lossy(&self.stderr), at)
    }

    /// The last line it wrote on standard error, which says why it failed.
    pub fn last_words(&self) -> Option<String> {
        last_line(&String::from_utf8_lossy(&self.stderr)).map(str::to_owned)
    }
}

/// `floti connect`'s status when no host is running (`ConnectExit::NoHost`).
const NO_HOST: u32 = 3;

/// A POSIX shell's status for a program it does not find, and `cmd`'s.
const NOT_FOUND: [u32; 2] = [127, 9009];

/// What `cmd` and PowerShell say of a program they do not find, which they
/// can also end with a plain 1.
const NOT_RECOGNIZED: &str = "is not recognized";

/// The whole of what `cmd` says of a full path whose folder is gone.
const NO_SUCH_PATH: &str = "The system cannot find the path specified.";

fn last_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).rfind(|line| !line.is_empty())
}

fn remote_failure(status: Option<u32>, stderr: &str, at: &str) -> ConnectError {
    let at = at.to_owned();
    match status {
        Some(NO_HOST) => ConnectError::NoHostRunning { at },
        Some(status)
            if NOT_FOUND.contains(&status)
                || stderr.contains(NOT_RECOGNIZED)
                || stderr.trim() == NO_SUCH_PATH =>
        {
            ConnectError::FlotiNotFound { at }
        }
        _ => {
            let reason = match (last_line(stderr), status) {
                (Some(said), _) => said.to_owned(),
                (None, Some(status)) => format!("`floti connect` ended with status {status}"),
                (None, None) => "the SSH connection ended".to_owned(),
            };
            ConnectError::Failed { at, reason }
        }
    }
}

/// The client's settings: russh's own safe algorithms, asking first for the
/// kind of key the server is pinned by, so a server with several still
/// proves the one that was learned.
fn config(pinned: Option<&PublicKey>) -> client::Config {
    let mut preferred = Preferred::DEFAULT;
    if let Some(pinned) = pinned {
        let kind = pinned.algorithm();
        let mut kinds: Vec<Algorithm> = preferred.key.to_vec();
        kinds.sort_by_key(|other| *other != kind);
        preferred.key = Cow::Owned(kinds);
    }
    client::Config {
        preferred,
        nodelay: true,
        ..client::Config::default()
    }
}

/// Holds the server to the pinned key, and says which one it proved.
struct ServerCheck {
    pinned: Option<PublicKey>,
    offered: Arc<Mutex<Option<PublicKey>>>,
}

impl client::Handler for ServerCheck {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // No certificate kind is offered, so none is ever proven.
        let PublicKeyOrCertificate::PublicKey { key, .. } = server else {
            return Ok(false);
        };
        let accepted = self
            .pinned
            .as_ref()
            .is_none_or(|pinned| same_key(pinned, key));
        *self.offered.lock().unwrap_or_else(PoisonError::into_inner) = Some(key.clone());
        Ok(accepted)
    }
}

/// Whether two keys are the same key, whatever their comments say.
fn same_key(one: &PublicKey, other: &PublicKey) -> bool {
    one.key_data() == other.key_data()
}

/// `key` as `ssh-keygen -l` names it.
pub(crate) fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

/// The keystore as russh asks it to sign.
struct KeystoreAuth(Arc<dyn SshSigner>);

enum AuthError {
    /// The connection ended while authenticating.
    Ssh,
    /// The keystore did not sign, or not with a signature.
    Sign(String),
}

impl From<russh::SendError> for AuthError {
    fn from(_: russh::SendError) -> Self {
        Self::Ssh
    }
}

impl russh::Signer for KeystoreAuth {
    type Error = AuthError;

    /// `to_sign` with the signature appended: russh sends all of it but the
    /// session id it starts with.
    async fn auth_sign(
        &mut self,
        _key: &AgentIdentity,
        _hash: Option<HashAlg>,
        mut to_sign: Vec<u8>,
    ) -> Result<Vec<u8>, Self::Error> {
        let der = self
            .0
            .sign(to_sign.clone())
            .await
            .map_err(|err| AuthError::Sign(err.to_string()))?;
        let blob = ssh_blob(&der).map_err(|err| AuthError::Sign(err.to_string()))?;
        let signature = Signature::new(
            Algorithm::Ecdsa {
                curve: EcdsaCurve::NistP256,
            },
            blob,
        )
        .and_then(Vec::try_from)
        .map_err(|err| AuthError::Sign(err.to_string()))?;
        let len = u32::try_from(signature.len())
            .map_err(|_| AuthError::Sign("the signature is too long".to_owned()))?;
        to_sign.extend_from_slice(&len.to_be_bytes());
        to_sign.extend_from_slice(&signature);
        Ok(to_sign)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "studio";

    fn server_key() -> PublicKey {
        "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBGsX0fLhLEJH+Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT+NC4v4af5uO5+tKfA+eFivOM1drMV7Oy7ZAaDe/UfU="
            .parse()
            .unwrap()
    }

    #[test]
    fn how_floti_connect_ended_is_a_typed_error() {
        let at = || AT.to_owned();
        let failed = |reason: &str| ConnectError::Failed {
            at: at(),
            reason: reason.to_owned(),
        };
        let cases = [
            (
                Some(3),
                "floti connect: no Floti host is running there.",
                ConnectError::NoHostRunning { at: at() },
            ),
            (
                Some(127),
                "sh: 1: floti: not found",
                ConnectError::FlotiNotFound { at: at() },
            ),
            (
                Some(1),
                "'floti' is not recognized as an internal or external command,\r\noperable program or batch file.\r\n",
                ConnectError::FlotiNotFound { at: at() },
            ),
            (
                Some(1),
                "The system cannot find the path specified.\r\n",
                ConnectError::FlotiNotFound { at: at() },
            ),
            (
                Some(1),
                "first\nthe disk is full\n\n",
                failed("the disk is full"),
            ),
            (Some(1), "", failed("`floti connect` ended with status 1")),
            (None, "", failed("the SSH connection ended")),
        ];
        for (status, stderr, expected) in cases {
            assert_eq!(remote_failure(status, stderr, AT), expected);
        }
    }

    #[test]
    fn only_a_server_that_answered_no_refuses_the_key() {
        let reason = |partial_success, no_methods| match not_let_in(
            partial_success,
            no_methods,
            AT.to_owned(),
            &server_key(),
        ) {
            ConnectError::Failed { reason, .. } => Some(reason),
            ConnectError::SshKeyRefused { .. } => None,
            other => panic!("{other:?}"),
        };
        assert_eq!(reason(false, false), None);
        assert_eq!(reason(false, true).as_deref(), Some(LOGIN_ENDED));
        assert!(reason(true, false).unwrap().contains("second way"));
    }

    #[test]
    fn a_pinned_servers_kind_of_key_is_asked_for_first() {
        let pinned = server_key();
        assert_eq!(config(Some(&pinned)).preferred.key[0], pinned.algorithm());
        assert_eq!(config(None).preferred.key[0], Algorithm::Ed25519);
    }
}
