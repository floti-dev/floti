//! OpenCode's own server, started to read past conversations and nothing else.
//!
//! `opencode serve --stdio` answers on a port of loopback for as long as its
//! input is open. It is given a password made for the run, which is in its
//! environment and this process's memory and nowhere else, and is told to
//! leave alone what is the user's: it works in an empty folder with an empty
//! config, loads no plugin and no tool server, runs no automation and takes up
//! no turn.
//!
//! It would answer with every stored key and every header of a provider as
//! well, so [`Server`] asks for sessions and their messages and has no way to
//! ask for anything else. It is ended by closing its input, and by its id where
//! that is not enough.

use std::ffi::OsString;
use std::io::{BufRead as _, BufReader};
use std::net::SocketAddr;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use http_body_util::{BodyExt as _, Empty, Limited};
use hyper::body::Bytes;
use hyper::{Request, StatusCode, header};
use hyper_util::rt::TokioIo;
use serde_json::Value;

use super::CONFIG_ENV;
use crate::platform::launcher::{self, ProgramLauncher};
use crate::platform::process_tree::{self, Ending, ProcessTree};
use crate::{Error, Result};

/// The arguments it is started with.
pub(super) const ARGS: [&str; 4] = ["serve", "--stdio", "--port", "0"];

/// Who asks, by OpenCode's name for the one user its server knows.
const USER: &str = "opencode";

/// How long it may take to say where it listens. The first start of a home
/// takes seconds.
const READY_WITHIN: Duration = Duration::from_secs(20);

/// How long one answer may take.
const ANSWERS_WITHIN: Duration = Duration::from_secs(20);

/// How long it is given to end by itself, and how often it is looked at.
const ENDS_WITHIN: Duration = Duration::from_secs(4);
const POLL: Duration = Duration::from_millis(20);

/// The most of one answer read: pictures in a conversation come in it whole.
const MOST: usize = 256 * 1024 * 1024;

/// How many sessions or messages one answer has.
const PAGE: usize = 200;

/// One page of a list, and where the next one begins.
pub(super) struct Page {
    pub items: Vec<Value>,
    pub next: Option<String>,
}

pub(super) struct Server {
    child: Child,
    input: Option<ChildStdin>,
    address: SocketAddr,
    /// The header that says who asks, with the password in it.
    sign_in: String,
    runtime: tokio::runtime::Runtime,
}

fn unread(why: &str) -> Error {
    Error::Refused(format!(
        "OpenCode's conversations could not be read: {why}."
    ))
}

impl Server {
    /// Starts `program` with `env` and what keeps it to itself, in two empty
    /// folders of Floti's own under `folder`. It is not for a thread that runs
    /// async work.
    ///
    /// # Errors
    ///
    /// It does not start, or does not say in time where it listens.
    pub fn start(program: &OsString, env: &[(OsString, OsString)], folder: &Path) -> Result<Self> {
        let (works_in, config) = (folder.join("empty"), folder.join("empty-config"));
        for folder in [&works_in, &config] {
            std::fs::create_dir_all(folder)
                .map_err(|source| Error::path("create", folder, source))?;
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| unread("Floti could not ask it"))?;
        let mut secret = [0u8; 32];
        crate::agent::fill_random(&mut secret);
        let password = crate::agent::hex(&secret);

        let args = ARGS.map(OsString::from);
        let resolved = launcher::Native.resolve(program, &args);
        let mut command = Command::new(&resolved.program);
        command
            .args(&resolved.args)
            .current_dir(&works_in)
            .envs(env.iter().map(|(name, value)| (name, value)))
            .envs(resolved.env)
            // A config the user names in it would be read beside this one.
            .env_remove("OPENCODE_CONFIG")
            .env("OPENCODE_CONFIG_DIR", &config)
            .env(CONFIG_ENV, r#"{"automations":false}"#)
            .env("OPENCODE_CONFIG_PROJECT_DISABLE", "1")
            .env("OPENCODE_DISABLE_CLAUDE_CODE", "1")
            .env("OPENCODE_DISABLE_MODELS_FETCH", "1")
            .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
            .env("OPENCODE_PASSWORD", &password)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        launcher::Native.windowless(&mut command);
        process_tree::Native.prepare_root(&mut command);
        let mut child = command.spawn().map_err(|_| unread("it did not start"))?;
        let input = child.stdin.take();
        let output = child.stdout.take();
        let mut server = Self {
            child,
            input,
            address: SocketAddr::from(([127, 0, 0, 1], 0)),
            sign_in: format!(
                "Basic {}",
                BASE64_STANDARD.encode(format!("{USER}:{password}"))
            ),
            runtime,
        };
        // Read to its end, so that nothing it prints later holds it up.
        let (said, heard) = mpsc::channel();
        std::thread::spawn(move || {
            for line in output
                .map(BufReader::new)
                .into_iter()
                .flat_map(|out| out.lines())
            {
                let Ok(line) = line else { return };
                if let Some(address) = address_in(&line) {
                    let _ = said.send(address);
                }
            }
        });
        // One that failed is ended as it is dropped.
        server.address = heard
            .recv_timeout(READY_WITHIN)
            .map_err(|_| unread("it did not say where it listens"))?;
        Ok(server)
    }

    /// One page of the sessions of every project, from `cursor` on.
    pub fn sessions(&self, cursor: Option<&str>) -> Result<Page> {
        let page = self.page("/api/session", "", cursor)?;
        page.ok_or_else(|| unread("it has no list of them"))
    }

    /// The session `id`, or `None` where there is none.
    pub fn session(&self, id: &str) -> Result<Option<Value>> {
        let found = self.get(&format!("/api/session/{}", encoded(id)))?;
        Ok(found.map(|mut found| match found.get_mut("data") {
            Some(data) => data.take(),
            None => found,
        }))
    }

    /// One page of the messages of session `id`, the oldest first, from
    /// `cursor` on; `None` where there is no such session.
    pub fn messages(&self, id: &str, cursor: Option<&str>) -> Result<Option<Page>> {
        let path = format!("/api/session/{}/message", encoded(id));
        // A cursor has the order in it.
        self.page(&path, "&order=asc", cursor)
    }

    fn page(&self, path: &str, first: &str, cursor: Option<&str>) -> Result<Option<Page>> {
        let from = cursor.map_or_else(
            || first.to_owned(),
            |cursor| format!("&cursor={}", encoded(cursor)),
        );
        let Some(mut answer) = self.get(&format!("{path}?limit={PAGE}{from}"))? else {
            return Ok(None);
        };
        let Some(Value::Array(items)) = answer.get_mut("data").map(Value::take) else {
            return Err(unread("it answered in a way Floti does not know"));
        };
        let next = answer.pointer("/cursor/next").and_then(Value::as_str);
        // An empty page is the end, whatever comes after it.
        let next = next.filter(|_| !items.is_empty()).map(str::to_owned);
        Ok(Some(Page { items, next }))
    }

    /// What it answers for `path`, or `None` where there is no such thing.
    fn get(&self, path: &str) -> Result<Option<Value>> {
        let asked = async {
            let socket = tokio::net::TcpStream::connect(self.address).await.ok()?;
            let (mut sender, connection) =
                hyper::client::conn::http1::handshake(TokioIo::new(socket))
                    .await
                    .ok()?;
            let request = Request::get(path)
                .header(header::HOST, self.address.to_string())
                .header(header::AUTHORIZATION, &self.sign_in)
                .header(header::CONNECTION, "close")
                .body(Empty::<Bytes>::new())
                .ok()?;
            let answer = async {
                let response = sender.send_request(request).await.ok()?;
                let status = response.status();
                let body = Limited::new(response.into_body(), MOST);
                Some((status, body.collect().await.ok()?.to_bytes()))
            };
            // The connection carries the answer, and may be over before it.
            let mut answer = std::pin::pin!(answer);
            tokio::select! {
                answer = &mut answer => answer,
                _ = connection => answer.await,
            }
        };
        let asked = async { tokio::time::timeout(ANSWERS_WITHIN, asked).await };
        match self.runtime.block_on(asked).ok().flatten() {
            Some((StatusCode::NOT_FOUND, _)) => Ok(None),
            Some((status, body)) if status.is_success() => serde_json::from_slice(&body)
                .map(Some)
                .map_err(|_| unread("it answered in a way Floti does not know")),
            Some((status, _)) => Err(unread(&format!("it answered {}", status.as_u16()))),
            None => Err(unread("it did not answer")),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.input.take());
        let until = Instant::now() + ENDS_WITHIN;
        while Instant::now() < until {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(POLL),
                Err(_) => break,
            }
        }
        let _ = process_tree::Native.end_tree(self.child.id(), Ending::Forced);
        let _ = self.child.wait();
    }
}

/// Where the server says it listens, in the line that says so. An address
/// that is not this computer's own is none.
fn address_in(line: &str) -> Option<SocketAddr> {
    let said: Value = serde_json::from_str(line.trim()).ok()?;
    let url = url::Url::parse(said.get("url")?.as_str()?).ok()?;
    let port = url.port()?;
    match url.host()? {
        url::Host::Ipv4(ip) if ip.is_loopback() => Some((ip, port).into()),
        url::Host::Ipv6(ip) if ip.is_loopback() => Some((ip, port).into()),
        url::Host::Domain("localhost") => Some(([127, 0, 0, 1], port).into()),
        _ => None,
    }
}

/// `text` as a part of an address.
fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_asked_on_this_computer_alone() {
        let at = |url: &str| address_in(&format!(r#"{{"url":"{url}"}}"#));
        assert_eq!(
            at("http://127.0.0.1:4096").unwrap().to_string(),
            "127.0.0.1:4096"
        );
        assert_eq!(at("http://localhost:1/").unwrap().port(), 1);
        for other in ["http://192.0.2.1:4096", "http://example.com:80", "none"] {
            assert_eq!(at(other), None, "{other}");
        }
        assert_eq!(address_in("server listening"), None);
    }
}
