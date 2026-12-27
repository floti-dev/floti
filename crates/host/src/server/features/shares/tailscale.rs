//! Sharing through the Tailscale on this computer: `tailscale serve`, or
//! `tailscale funnel` for a public link, in the foreground.
//!
//! A foreground share is its command's: Tailscale takes it back as soon as
//! the process is gone, however it went. The process ends with this host
//! ([`ProcessTree::tie_tree`]), so nothing is left shared by a crash. It is
//! never started with `--bg`, which keeps a share past the process and a
//! restart of the computer.
//!
//! The command can exit well having shared nothing, and can wait for the user
//! to turn something on in their account, so a share counts once
//! `serve status --json` lists it. What it lists that is not ours is the
//! user's own and is never touched. This computer's name and the tailnet's
//! are never logged.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{Checked, Held, NotShared, PublicPorts, Reach, Sharer, Target, lock};
use crate::agent::ask::{Answer, Asked, ask};
use crate::platform::folders::UserEnv;
use crate::platform::launcher::{self, ProgramLauncher};
use crate::platform::process_tree::{self, Ending, ProcessTree};

/// The variable that names the `tailscale` a host shares with, in place of
/// the one it finds.
const PROGRAM_VAR: &str = "FLOTI_TAILSCALE";

/// How long a question to Tailscale may take.
const ANSWERS_WITHIN: Duration = Duration::from_secs(5);
/// How long a command that has ended has for its output to close.
const OUTPUT_GRACE: Duration = Duration::from_secs(1);

/// How often what a command printed is read, while a word of it is waited for.
const READ_EVERY: Duration = Duration::from_millis(50);

/// The ports Tailscale makes public links at, in the order they are taken:
/// an address at the first names none.
const PUBLIC_PORTS: [u16; 3] = [443, 8443, 10000];
/// Where the pages stand on which the user allows things for their tailnet.
const ACCOUNT_PAGES: &str = "https://login.tailscale.com/";

const NOT_INSTALLED: &str = "Tailscale is not installed on this computer.";
const NO_ANSWER: &str = "Tailscale did not answer.";
const NOT_RUNNING: &str = "Tailscale is not running on this computer.";
const SIGNED_OUT: &str = "Tailscale is signed out on this computer.";
const OFF: &str = "Tailscale is off on this computer.";
const NO_HTTPS: &str = "HTTPS is off in your tailnet. Turn it on in Tailscale’s DNS settings.";
const NO_PERMISSION: &str =
    "Tailscale does not let Floti share. Run: sudo tailscale set --operator=$USER";

/// The `tailscale` to run, any arguments that go before its own, and
/// variables it runs with besides this process's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TailscaleProgram {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

/// Where a host's Tailscale is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum TailscaleAt {
    /// This host has none: what a test's host has unless it brings a fake.
    #[default]
    Nowhere,
    /// Where it is installed, looked for each time, as the user may install
    /// it while the host runs.
    Installed,
    /// This one.
    Program(TailscaleProgram),
}

impl TailscaleAt {
    /// The one `FLOTI_TAILSCALE` names, else the one installed.
    pub fn from_env(env: &UserEnv) -> Self {
        match env.var(PROGRAM_VAR) {
            Some(program) => Self::Program(TailscaleProgram {
                program: program.clone(),
                args: Vec::new(),
                env: Vec::new(),
            }),
            None => Self::Installed,
        }
    }

    fn find(&self) -> Option<TailscaleProgram> {
        match self {
            Self::Nowhere => None,
            Self::Program(program) => Some(program.clone()),
            Self::Installed => installed().map(|program| TailscaleProgram {
                program: program.into_os_string(),
                args: Vec::new(),
                env: Vec::new(),
            }),
        }
    }
}

/// The installed `tailscale`: on `PATH`, else where its installers put it,
/// which a host started at sign-in may not have on its `PATH`.
fn installed() -> Option<PathBuf> {
    let name = OsStr::new("tailscale");
    launcher::Native.find(name).or_else(|| {
        let own = std::env::var_os("ProgramFiles")
            .map(|programs| Path::new(&programs).join("Tailscale").join("tailscale.exe"));
        let bins = launcher::Native
            .user_bin_folders(&std::env::home_dir().unwrap_or_default())
            .into_iter()
            .map(|folder| folder.join(name));
        own.into_iter()
            .chain(bins)
            .chain([PathBuf::from(
                "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
            )])
            .find(|path| path.is_file())
    })
}

pub(super) struct Tailscale {
    at: TailscaleAt,
}

impl Tailscale {
    pub fn new(at: TailscaleAt) -> Self {
        Self { at }
    }
}

impl TailscaleProgram {
    fn words(&self, args: &[&str]) -> Vec<OsString> {
        self.args
            .iter()
            .cloned()
            .chain(args.iter().map(OsString::from))
            .collect()
    }

    fn ask(&self, args: &[&str]) -> Asked {
        ask(&self.program, &self.words(args), &self.env, ANSWERS_WITHIN)
    }

    /// What `serve status --json` says, or `None` when it could not be read.
    fn served(&self) -> Option<Value> {
        let answer = self.ask(&["serve", "status", "--json"]).answer()?;
        answer
            .succeeded
            .then(|| serde_json::from_str(&answer.stdout).ok())?
    }

    /// Starts the command that shares `target` at `port`, the root of a tree
    /// that ends with this host.
    fn start(&self, port: u16, target: Target, reach: Reach) -> std::io::Result<Serving> {
        let at = format!("--https={port}");
        let target = target_word(target);
        let words = match reach {
            Reach::Tailnet => self.words(&["serve", &at, &target]),
            Reach::Public => self.words(&["funnel", "--yes", &at, &target]),
        };
        let program = launcher::Native.resolve(&self.program, &words);
        let mut command = Command::new(&program.program);
        command
            .args(&program.args)
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .envs(program.env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        launcher::Native.windowless(&mut command);
        process_tree::Native.prepare_root(&mut command);
        let mut child = command.spawn()?;
        process_tree::Native.tie_tree(child.id());
        let said = Arc::new(Mutex::new(Vec::new()));
        let (reading, read) = mpsc::channel();
        drain(child.stdout.take(), &said, reading.clone());
        drain(child.stderr.take(), &said, reading);
        Ok(Serving {
            child,
            said,
            read,
            ended: false,
            reach,
        })
    }

    /// The page where the user can allow public links, as the command names
    /// it: where they are not allowed it shares nothing, says so and waits.
    fn allow_page(&self) -> Option<String> {
        // Held until the command has ended, which is dropped first.
        let (_held, target) = nowhere().ok()?;
        let mut asked = self.start(PUBLIC_PORTS[0], target, Reach::Public).ok()?;
        let until = Instant::now() + ANSWERS_WITHIN;
        loop {
            let ended = !asked.alive();
            let page = page_in(&String::from_utf8_lossy(&lock(&asked.said)));
            if page.is_some() {
                return page;
            }
            if ended || Instant::now() >= until {
                return page_in(&asked.end());
            }
            std::thread::sleep(READ_EVERY);
        }
    }
}

impl Sharer for Tailscale {
    fn check(&self, ours: &[u16]) -> Checked {
        let Some(program) = self.at.find() else {
            return Checked::Cannot(NOT_INSTALLED.to_owned());
        };
        let status = match program.ask(&["status", "--json", "--peers=false"]) {
            Asked::Answered(answer) => answer,
            Asked::TimedOut => return Checked::NoAnswer(NO_ANSWER.to_owned()),
            Asked::NotStarted => return Checked::Cannot(NOT_INSTALLED.to_owned()),
        };
        let name = match name_in(&status) {
            Ok(name) => name,
            Err(why) => return Checked::Cannot(why.to_owned()),
        };
        match program.served() {
            Some(served) => Checked::Ready {
                name,
                taken: ports_not_ours(&served, ours),
            },
            None => Checked::NoAnswer(NO_ANSWER.to_owned()),
        }
    }

    fn start(
        &self,
        port: u16,
        target: Target,
        reach: Reach,
        wanted: &dyn Fn() -> bool,
    ) -> Result<Box<dyn Held>, NotShared> {
        let program = self
            .at
            .find()
            .ok_or_else(|| NotShared::Nothing(NOT_INSTALLED.to_owned()))?;
        // Read just before: Tailscale marks nobody's shares as theirs.
        let before = program
            .served()
            .ok_or_else(|| NotShared::This("what is shared could not be read".to_owned()))?;
        if ports_not_ours(&before, &[]).contains(&port) {
            return Err(NotShared::Taken);
        }
        if !wanted() {
            return Err(NotShared::This("it is not to be any more".to_owned()));
        }
        program
            .start(port, target, reach)
            .map(|serving| Box::new(serving) as Box<dyn Held>)
            .map_err(|err| NotShared::This(err.to_string()))
    }

    fn listed(&self) -> Option<Vec<(u16, Reach)>> {
        Some(foreground_shares(&self.at.find()?.served()?))
    }

    fn public(&self) -> PublicPorts {
        let Some(program) = self.at.find() else {
            return PublicPorts::Unknown(NOT_INSTALLED.to_owned());
        };
        let Some(status) = program.ask(&["status", "--json", "--peers=false"]).answer() else {
            return PublicPorts::Unknown(NO_ANSWER.to_owned());
        };
        if let Err(why) = name_in(&status) {
            return PublicPorts::Unknown(why.to_owned());
        }
        let said = serde_json::from_str(&status.stdout).unwrap_or_default();
        match public_ports_in(&said) {
            Some(ports) => PublicPorts::Allowed(ports),
            None => PublicPorts::NotAllowed(program.allow_page()),
        }
    }
}

/// The name this computer's shares stand under, from what `tailscale status`
/// answered, or why there is none.
fn name_in(status: &Answer) -> Result<String, &'static str> {
    let Ok(said) = serde_json::from_str::<Value>(&status.stdout) else {
        return Err(NOT_RUNNING);
    };
    match said["BackendState"].as_str() {
        Some("Running") => {}
        Some("NeedsLogin" | "NeedsMachineAuth") => return Err(SIGNED_OUT),
        Some("Stopped") => return Err(OFF),
        _ => return Err(NOT_RUNNING),
    }
    // The names it may have a certificate for: none with HTTPS off.
    said["CertDomains"]
        .as_array()
        .and_then(|names| names.first())
        .and_then(Value::as_str)
        .map(|name| name.trim_end_matches('.').to_owned())
        .ok_or(NO_HTTPS)
}

/// The ports the user's tailnet lets this computer make public links at, from
/// what `tailscale status` answered, or `None` when it does not let it. Each
/// is a capability of this computer: `funnel`, and a list of ports and ranges
/// of them under `funnel-ports`.
fn public_ports_in(status: &Value) -> Option<Vec<u16>> {
    let own = &status["Self"];
    let named = own["CapMap"]
        .as_object()
        .into_iter()
        .flat_map(|map| map.keys());
    let listed = own["Capabilities"].as_array().into_iter().flatten();
    let capabilities: Vec<&str> = named
        .map(String::as_str)
        .chain(listed.filter_map(Value::as_str))
        .map(|name| name.rsplit('/').next().unwrap_or_default())
        .collect();
    if !capabilities.contains(&"funnel") {
        return None;
    }
    let within = |part: &str, port: u16| {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let ends = first.parse::<u16>().ok().zip(last.parse::<u16>().ok());
        ends.is_some_and(|(first, last)| (first..=last).contains(&port))
    };
    let parts: Vec<&str> = capabilities
        .iter()
        .filter_map(|name| name.strip_prefix("funnel-ports?ports="))
        .flat_map(|ports| ports.split(','))
        .collect();
    Some(
        PUBLIC_PORTS
            .into_iter()
            .filter(|port| parts.iter().any(|part| within(part, *port)))
            .collect(),
    )
}

/// Where a command leads that is run for its words alone, for as long as the
/// first is held: a port nobody else can have meanwhile, and that answers
/// nothing. So it shares nothing, were it to share after all.
fn nowhere() -> std::io::Result<(TcpListener, Target)> {
    let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let at = held.local_addr()?;
    Ok((held, Target { at, secure: false }))
}

/// The page of the user's account a command named in what it printed.
fn page_in(said: &str) -> Option<String> {
    let page = &said[said.find(ACCOUNT_PAGES)?..];
    // Whole only once something follows it.
    let end = page.find(char::is_whitespace)?;
    Some(page[..end].to_owned())
}

/// How `tailscale serve` is told of `target`. The certificate of a server on
/// this computer's own loopback is taken as it is: it is made for localhost,
/// if for anything.
fn target_word(Target { at, secure }: Target) -> String {
    let scheme = if secure { "https+insecure" } else { "http" };
    format!("{scheme}://{at}")
}

/// The ports a part of `serve status --json` serves at.
fn ports_of(part: &Value) -> impl Iterator<Item = u16> + '_ {
    part["TCP"]
        .as_object()
        .into_iter()
        .flat_map(|ports| ports.keys().filter_map(|port| port.parse().ok()))
}

/// The ports a part of `serve status --json` opens to everybody.
fn public_ports_of(part: &Value) -> impl Iterator<Item = u16> + '_ {
    part["AllowFunnel"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, public)| **public == Value::Bool(true))
        .filter_map(|(at, _)| at.rsplit(':').next()?.parse().ok())
}

/// Where foreground commands serve, and for whom. A port the user has opened
/// to everybody in the background is public for a command at it too.
fn foreground_shares(served: &Value) -> Vec<(u16, Reach)> {
    let everywhere: Vec<u16> = public_ports_of(served).collect();
    served["Foreground"]
        .as_object()
        .into_iter()
        .flat_map(|commands| commands.values())
        .flat_map(|command| {
            let public: Vec<u16> = public_ports_of(command)
                .chain(everywhere.iter().copied())
                .collect();
            ports_of(command).map(move |port| {
                let reach = if public.contains(&port) {
                    Reach::Public
                } else {
                    Reach::Tailnet
                };
                (port, reach)
            })
        })
        .collect()
}

/// The ports served at by anything but the commands of ours: what is served
/// in the background never is, whatever its port.
fn ports_not_ours(served: &Value, ours: &[u16]) -> Vec<u16> {
    ports_of(served)
        .chain(public_ports_of(served))
        .chain(
            foreground_shares(served)
                .into_iter()
                .map(|(port, _)| port)
                .filter(|port| !ours.contains(port)),
        )
        .collect()
}

/// Why a command that ended, or went on without sharing, did not, from what
/// it printed.
fn why_not(said: &str) -> NotShared {
    let said = said.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| said.contains(word));
    if says(&["access denied", "permission denied", "--operator"]) {
        NotShared::Nothing(NO_PERMISSION.to_owned())
    } else if says(&["not enabled on your tailnet", "enable https"]) {
        NotShared::Nothing(NO_HTTPS.to_owned())
    } else if says(&["already exists", "already in use"]) {
        NotShared::Taken
    } else {
        // What it printed may name this computer, so it is not repeated.
        NotShared::This("Tailscale did not list it".to_owned())
    }
}

/// A command that shares, until it is dropped.
struct Serving {
    child: Child,
    said: Arc<Mutex<Vec<u8>>>,
    /// Closes once all it printed has been read.
    read: mpsc::Receiver<()>,
    /// Its process has been waited for: its id may be another's.
    ended: bool,
    reach: Reach,
}

impl Serving {
    /// Ends it, and answers what it had printed.
    fn end(&mut self) -> String {
        if self.alive() {
            let pid = self.child.id();
            // A tree that has already ended is not an error.
            let _ = process_tree::Native.end_tree(pid, Ending::Forced);
            let _ = self.child.kill();
            let _ = self.child.wait();
            self.gone();
        }
        // Its output closes with it; what holds it open is not waited on.
        let _ = self.read.recv_timeout(OUTPUT_GRACE);
        String::from_utf8_lossy(&lock(&self.said)).into_owned()
    }

    fn gone(&mut self) {
        self.ended = true;
        process_tree::Native.untie_tree(self.child.id());
    }
}

impl Held for Serving {
    fn alive(&mut self) -> bool {
        if !self.ended && !matches!(self.child.try_wait(), Ok(None)) {
            self.gone();
        }
        !self.ended
    }

    fn why(&mut self) -> NotShared {
        match why_not(&self.end()) {
            // Public links are allowed apart, so what else is shared stands.
            NotShared::Nothing(why) if self.reach == Reach::Public && why == NO_HTTPS => {
                NotShared::This("public links are not allowed".to_owned())
            }
            why => why,
        }
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        self.end();
    }
}

/// How much of what a command prints is kept: why it did not share is said
/// at its start.
const SAID_MAX: usize = 16 * 1024;

/// Reads `pipe` to its end on a thread of its own, keeping its start.
/// `reading` is let go of at its end.
fn drain(
    pipe: Option<impl Read + Send + 'static>,
    said: &Arc<Mutex<Vec<u8>>>,
    reading: mpsc::Sender<()>,
) {
    let Some(mut pipe) = pipe else { return };
    let said = Arc::clone(said);
    std::thread::spawn(move || {
        let mut part = [0u8; 1024];
        while let Ok(read @ 1..) = pipe.read(&mut part) {
            let mut said = lock(&said);
            let room = SAID_MAX.saturating_sub(said.len());
            said.extend_from_slice(&part[..read.min(room)]);
        }
        drop(reading);
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn name(status: &Value) -> Result<String, &'static str> {
        name_in(&Answer {
            succeeded: true,
            code: Some(0),
            stdout: status.to_string(),
            stderr: String::new(),
        })
    }

    #[test]
    fn each_way_it_cannot_share_is_told_from_the_others() {
        let running = |names: Value| json!({ "BackendState": "Running", "CertDomains": names });
        assert_eq!(
            name(&running(json!(["computer.example.ts.net"]))).as_deref(),
            Ok("computer.example.ts.net")
        );
        assert_eq!(name(&running(Value::Null)), Err(NO_HTTPS));
        assert_eq!(name(&running(json!([]))), Err(NO_HTTPS));
        assert_eq!(
            name(&json!({ "BackendState": "NeedsLogin" })),
            Err(SIGNED_OUT)
        );
        assert_eq!(name(&json!({ "BackendState": "Stopped" })), Err(OFF));
        assert_eq!(
            name(&json!({ "BackendState": "NoState" })),
            Err(NOT_RUNNING)
        );
        // No service to ask: a sentence on standard error alone.
        assert_eq!(name(&json!("not a status")), Err(NOT_RUNNING));

        assert_eq!(
            why_not("error: Access denied: serve config denied\nUse 'sudo tailscale serve'"),
            NotShared::Nothing(NO_PERMISSION.to_owned())
        );
        assert_eq!(
            why_not("Serve is not enabled on your tailnet.\nTo enable, visit: https://login"),
            NotShared::Nothing(NO_HTTPS.to_owned())
        );
        assert_eq!(
            why_not("foreground listener already exists for port 5173"),
            NotShared::Taken
        );
        assert!(matches!(why_not(""), NotShared::This(_)));
    }

    #[test]
    fn a_server_that_speaks_tls_is_named_as_one_whatever_its_certificate() {
        let at = "[::1]:5173".parse().unwrap();
        let word = |secure| target_word(Target { at, secure });
        assert_eq!(word(false), "http://[::1]:5173");
        assert_eq!(word(true), "https+insecure://[::1]:5173");
    }

    #[test]
    fn what_is_served_and_not_ours_is_the_users_in_the_background_at_our_port_too() {
        let tcp = |port: &str| json!({ port: { "HTTPS": true } });
        let served = json!({
            "TCP": tcp("443"),
            "Foreground": {
                "a": { "TCP": tcp("5173") },
                "b": { "TCP": tcp("8080") },
            }
        });
        assert_eq!(ports_not_ours(&served, &[5173, 443]), [443, 8080]);
        assert_eq!(
            foreground_shares(&served),
            [(5173, Reach::Tailnet), (8080, Reach::Tailnet)]
        );
        assert!(ports_not_ours(&json!({}), &[]).is_empty());
    }

    #[test]
    fn what_is_open_to_everybody_is_told_from_what_is_on_the_tailnet() {
        let command = |port: &str, public: Value| {
            json!({
                "TCP": { port: { "HTTPS": true } },
                "AllowFunnel": { format!("computer.example.ts.net:{port}"): public },
            })
        };
        let mut served = json!({
            "Foreground": {
                "a": command("443", json!(true)),
                "b": command("5173", json!(false)),
                "c": { "TCP": { "8080": { "HTTPS": true } } },
            }
        });
        assert_eq!(
            foreground_shares(&served),
            [
                (443, Reach::Public),
                (5173, Reach::Tailnet),
                (8080, Reach::Tailnet)
            ]
        );
        // The user opened this one to everybody themselves, and it is theirs.
        served["AllowFunnel"] = json!({ "computer.example.ts.net:8080": true });
        assert_eq!(foreground_shares(&served)[2], (8080, Reach::Public));
        assert_eq!(ports_not_ours(&served, &[443, 5173, 8080]), [8080]);
    }

    #[test]
    fn where_public_links_may_be_made_is_read_from_this_computers_capabilities() {
        let with = |names: &[&str]| {
            let map: serde_json::Map<String, Value> = names
                .iter()
                .map(|name| ((*name).to_owned(), Value::Null))
                .collect();
            public_ports_in(&json!({ "Self": { "CapMap": map } }))
        };
        assert_eq!(
            with(&[
                "funnel",
                "https",
                "https://tailscale.com/cap/funnel-ports?ports=443,8443,10000"
            ]),
            Some(vec![443, 8443, 10000])
        );
        assert_eq!(
            with(&["funnel", "funnel-ports?ports=443,8000-9000"]),
            Some(vec![443, 8443])
        );
        assert_eq!(with(&["https", "funnel-ports?ports=443"]), None);
        assert_eq!(public_ports_in(&json!({})), None);
        let older = json!({ "Self": { "Capabilities": ["funnel", "funnel-ports?ports=443"] } });
        assert_eq!(public_ports_in(&older), Some(vec![443]));
    }

    #[test]
    fn a_command_run_for_its_words_leads_to_a_port_that_is_held_and_answers_nothing() {
        let (held, target) = nowhere().unwrap();
        assert!(target.at.ip().is_loopback());
        assert!(TcpListener::bind(target.at).is_err(), "it is held");
        let mut asking = std::net::TcpStream::connect(target.at).unwrap();
        std::io::Write::write_all(&mut asking, b"GET / HTTP/1.0\r\n\r\n").unwrap();
        // It ends with nothing said.
        drop(held);
        assert!(!matches!(asking.read(&mut [0; 1]), Ok(1..)));
    }

    #[test]
    fn the_page_that_allows_public_links_is_the_one_the_command_names() {
        let said = "Funnel is not enabled on your tailnet.\nTo enable, visit:\n\n         https://login.tailscale.com/f/funnel?node=n1\n\n";
        assert_eq!(
            page_in(said).as_deref(),
            Some("https://login.tailscale.com/f/funnel?node=n1")
        );
        assert_eq!(
            page_in("https://login.tailscale.com/f/fun"),
            None,
            "half read"
        );
        assert_eq!(page_in("visit https://example.com/ now"), None);
    }
}
