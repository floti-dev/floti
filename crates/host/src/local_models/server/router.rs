//! One run of llama.cpp's server as a router: the process, and what it says of
//! the model it loads.
//!
//! It listens on a loopback port of its own and answers only to a key made for
//! this run, which nothing but Floti is given: it is in the environment of the
//! process, as any user of the computer can read a command line. Neither the key
//! nor a word of a session goes to the port before the OS has said that it is
//! this process that listens there. It ends with the host, however the host
//! ends.
//!
//! What it prints may hold what was said to a model, and the user's paths. It
//! is read for the few words a sentence on a failure is made of
//! ([`Trouble`]), and thrown away.

use std::ffi::OsString;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;

use crate::platform::process_table::{self, ProcessTable};
use crate::plugins::exec::program::{plain, program_env};
use crate::plugins::services::launcher::{EndTree, ServiceCommand, ServiceLauncher, ServiceOutput};

/// How long it may take to listen: its files alone can take 20 seconds to be
/// read from a hard disk.
const PATIENCE: Duration = Duration::from_secs(120);
/// How often it is asked whether it listens.
const POLL: Duration = Duration::from_millis(100);
/// How long one such question may take.
const POLL_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a request waits for what it says of its models to be followed.
const FOLLOWED: Duration = Duration::from_secs(1);
/// How long what it printed of a failure is waited for.
const TROUBLE_COMES: Duration = Duration::from_millis(500);
/// The most of a line it prints that is looked at.
const LINE: u64 = 4096;
const KEY_BYTES: usize = 32;
/// How long it may take to read its preset again, with a model to let go of.
const RELOAD: Duration = Duration::from_secs(60);
/// How many ports are tried, where another program takes each first.
const PORTS: usize = 5;
/// How far up from the process that listens the one started is looked for.
const PARENTS: usize = 16;

/// Finds a port for it to take.
pub type Ports = Arc<dyn Fn() -> std::io::Result<u16> + Send + Sync>;

/// The variable it takes its key from.
const KEY: &str = "LLAMA_API_KEY";

/// What to run it with.
pub struct Start<'a> {
    pub program: &'a Path,
    pub preset: &'a Path,
    pub launcher: &'a dyn ServiceLauncher,
    pub env: Vec<(OsString, OsString)>,
    pub ports: &'a Ports,
}

/// What it said of its models last.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct News {
    pub loading: Option<Loading>,
    pub loaded: Option<String>,
}

impl News {
    /// The model it has in memory, or is bringing there.
    pub fn holds(&self) -> Option<String> {
        let loading = self.loading.as_ref().map(|loading| &loading.model);
        self.loaded.as_ref().or(loading).cloned()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Loading {
    pub model: String,
    /// From 0 to 1, or `None` while it says 0: it says so for minutes of a
    /// model that comes from a hard disk.
    pub progress: Option<f64>,
}

/// Why a model did not run, as far as what was printed tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    NoRoom,
    /// The model is newer than the program.
    Unknown,
    /// An option it does not take.
    Option,
}

/// When it last did something: loaded further, or sent a part of an answer.
#[derive(Debug, Clone)]
struct Moved(Arc<watch::Sender<Instant>>);

impl Moved {
    fn new() -> Self {
        Self(Arc::new(watch::Sender::new(Instant::now())))
    }

    fn moves(&self) {
        self.0.send_replace(Instant::now());
    }

    /// Resolves once it has done nothing for `patience`, from now on.
    async fn stands_still(&self, patience: Duration) {
        let begun = Instant::now();
        let mut moved = self.0.subscribe();
        loop {
            let last = (*moved.borrow_and_update()).max(begun);
            if tokio::time::timeout_at(last + patience, moved.changed())
                .await
                .is_err()
            {
                return;
            }
        }
    }
}

pub struct Router {
    port: u16,
    origin: String,
    key: String,
    /// The file it was started from.
    pub program: PathBuf,
    client: reqwest::Client,
    news: Arc<watch::Sender<News>>,
    moved: Moved,
    ended: watch::Receiver<bool>,
    trouble: Arc<watch::Sender<Option<Trouble>>>,
    end: Mutex<Option<EndTree>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Router {
    /// Starts it, and answers once it listens. The error is a sentence.
    pub async fn start(start: Start<'_>, client: &reqwest::Client) -> Result<Self, String> {
        for _ in 0..PORTS {
            if let Some(router) = Self::start_at_a_port(&start, client).await? {
                return Ok(router);
            }
        }
        Err("llama.cpp did not start: other programs took its port.".to_owned())
    }

    /// `None` where another program listens at the port.
    async fn start_at_a_port(
        start: &Start<'_>,
        client: &reqwest::Client,
    ) -> Result<Option<Self>, String> {
        let not_started = |err: &dyn std::fmt::Display| format!("llama.cpp did not start: {err}.");
        let port = (start.ports)().map_err(|err| not_started(&err))?;
        let mut key = [0; KEY_BYTES];
        crate::agent::fill_random(&mut key);
        let key = crate::agent::hex(&key);
        let program = crate::plugins::exec::program::launch(
            start.program,
            &[
                "--host".to_owned(),
                Ipv4Addr::LOCALHOST.to_string(),
                "--port".to_owned(),
                port.to_string(),
                "--models-preset".to_owned(),
                start.preset.to_string_lossy().into_owned(),
                "--models-max".to_owned(),
                "1".to_owned(),
                "--cors-origins".to_owned(),
                "localhost".to_owned(),
                // Neither its web page, nor its tools and the way out for it.
                "--no-ui".to_owned(),
                "--no-agent".to_owned(),
            ],
        );
        let folder = start.preset.parent().unwrap_or(Path::new("."));
        // Its variables stand for its options, and those are ours alone.
        let inherited = start.env.iter().filter(|(name, _)| {
            let name = name.to_string_lossy().to_ascii_uppercase();
            !["LLAMA_", "MTMD_"].iter().any(|own| name.starts_with(own))
        });
        let child = start
            .launcher
            .launch(&ServiceCommand {
                env: program_env(
                    inherited.cloned(),
                    vec![(KEY.to_owned(), key.clone())],
                    &program,
                ),
                program,
                folder: plain(folder),
            })
            .map_err(|err| not_started(&err))?;
        let trouble = Arc::new(watch::Sender::new(None));
        for (_, output) in child.output {
            tokio::spawn(read(output, Arc::clone(&trouble)));
        }
        let (gone, ended) = watch::channel(false);
        let exited = child.exited;
        tokio::spawn(async move {
            exited.await;
            let _ = gone.send(true);
        });
        let news = Arc::new(watch::Sender::new(News::default()));
        let router = Self {
            port,
            origin: format!("http://127.0.0.1:{port}"),
            key,
            program: start.program.to_owned(),
            client: client.clone(),
            news,
            moved: Moved::new(),
            ended,
            trouble,
            end: Mutex::new(Some(child.end)),
        };
        // Dropped before it listens, it ends.
        if !router.listens(port, child.pid).await? {
            return Ok(None);
        }
        // Followed before it is asked for anything, or how the first load
        // goes would be missed. Without it a model answers all the same.
        let (follows, followed) = oneshot::channel();
        let events = router.get("/models/sse");
        let (news, moved) = (Arc::clone(&router.news), router.moved.clone());
        tokio::spawn(follow(events, news, moved, follows));
        let _ = tokio::time::timeout(FOLLOWED, followed).await;
        Ok(Some(router))
    }

    /// Whether it listens, or another program where it should.
    async fn listens(&self, port: u16, pid: Option<u32>) -> Result<bool, String> {
        let listens = async {
            loop {
                match listener(port, pid).await {
                    Listener::Nobody => {}
                    Listener::It => {
                        // Asked without the key, which it takes for this.
                        let asked = self.client.get(format!("{}/health", self.origin));
                        let asked = asked.timeout(POLL_TIMEOUT).send().await;
                        if asked.is_ok_and(|answer| answer.status().is_success()) {
                            return Ok(true);
                        }
                    }
                    Listener::Another => return Ok(false),
                    Listener::Unknown => {
                        let why = "llama.cpp did not start: this computer does not tell which \
                                   program listens at its port.";
                        return Err(why.to_owned());
                    }
                }
                tokio::time::sleep(POLL).await;
            }
        };
        tokio::select! {
            listened = tokio::time::timeout(PATIENCE, listens) => {
                listened.unwrap_or_else(|_| Err("llama.cpp did not start in time.".to_owned()))
            }
            () = self.ended() => match self.trouble().await {
                // It ends where the port is taken.
                _ if is_taken(port) => Ok(false),
                Some(Trouble::Option) => Err(
                    "llama.cpp did not start: it does not take one of the further options.".to_owned()
                ),
                _ => Err("llama.cpp did not start.".to_owned()),
            },
        }
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        let url = format!("{}{path}", self.origin);
        self.client.get(url).bearer_auth(&self.key)
    }

    /// Asks `path`, one of the few Floti serves, with `body`.
    pub fn post(&self, path: &'static str, body: Bytes) -> reqwest::RequestBuilder {
        let url = format!("{}{path}", self.origin);
        self.client
            .post(url)
            .bearer_auth(&self.key)
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(body)
    }

    /// Has it read its preset file again. A model whose section is as it was
    /// stays loaded.
    pub async fn read_preset(&self) -> bool {
        let asked = self.get("/models?reload=1").timeout(RELOAD).send().await;
        asked.is_ok_and(|answer| answer.status().is_success())
    }

    /// How many tokens the context of `model`, which is loaded, holds.
    pub async fn context_of(&self, model: &str) -> Option<u64> {
        #[derive(Deserialize)]
        struct List {
            data: Vec<Listed>,
        }
        #[derive(Deserialize)]
        struct Listed {
            id: String,
            #[serde(default)]
            meta: Option<Meta>,
        }
        #[derive(Deserialize)]
        struct Meta {
            n_ctx: Option<u64>,
        }
        let answer = self.get("/models").send().await.ok()?;
        let list: List = serde_json::from_slice(&answer.bytes().await.ok()?).ok()?;
        let listed = list.data.into_iter().find(|listed| listed.id == model)?;
        listed.meta?.n_ctx.filter(|tokens| *tokens > 0)
    }

    pub fn news(&self) -> watch::Receiver<News> {
        self.news.subscribe()
    }

    /// Something of an answer came from it.
    pub fn moves(&self) {
        self.moved.moves();
    }

    /// Resolves once it has neither loaded further nor sent anything, to
    /// anybody, for `patience` from now on.
    pub async fn stands_still(&self, patience: Duration) {
        self.moved.stands_still(patience).await;
    }

    /// `model` has answered, so it is loaded whatever was heard of it.
    pub fn has_loaded(&self, model: &str) {
        self.moves();
        self.news.send_if_modified(|news| {
            let loaded = News {
                loading: None,
                loaded: Some(model.to_owned()),
            };
            let changes = *news != loaded;
            *news = loaded;
            changes
        });
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn has_ended(&self) -> bool {
        *self.ended.borrow()
    }

    /// Turns true once its process has ended.
    pub fn end_of_it(&self) -> watch::Receiver<bool> {
        self.ended.clone()
    }

    async fn ended(&self) {
        let _ = self.end_of_it().wait_for(|ended| *ended).await;
    }

    /// What it printed so far is of nothing that comes after.
    pub fn forget_trouble(&self) {
        self.trouble.send_replace(None);
    }

    /// What it printed of a failure, which can be read a little after the
    /// failure itself is known.
    pub async fn trouble(&self) -> Option<Trouble> {
        let mut trouble = self.trouble.subscribe();
        let printed = trouble.wait_for(Option::is_some);
        let printed = tokio::time::timeout(TROUBLE_COMES, printed).await;
        printed.ok()?.ok().and_then(|trouble| *trouble)
    }

    /// Ends it, and the model with it.
    pub fn end(&self) {
        if let Some(end) = lock(&self.end).take() {
            end();
        }
    }
}

impl Drop for Router {
    fn drop(&mut self) {
        self.end();
    }
}

/// A port nothing listens on.
pub fn free_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    Ok(listener.local_addr()?.port())
}

fn is_taken(port: u16) -> bool {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_err()
}

/// Who listens at a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listener {
    Nobody,
    /// The process that was started, or one it started.
    It,
    Another,
    Unknown,
}

async fn listener(port: u16, pid: Option<u32>) -> Listener {
    let connects = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
    if !matches!(
        tokio::time::timeout(POLL_TIMEOUT, connects).await,
        Ok(Ok(_))
    ) {
        return Listener::Nobody;
    }
    let looks = move || listener_in(&process_table::Native, port, pid);
    let looked = tokio::task::spawn_blocking(looks).await;
    looked.unwrap_or(Listener::Unknown)
}

/// Who `table` says answers at `port` of `127.0.0.1`, where somebody does.
fn listener_in(table: &dyn ProcessTable, port: u16, pid: Option<u32>) -> Listener {
    let (Some(pid), Ok(ports)) = (pid, table.listening()) else {
        return Listener::Unknown;
    };
    // The one bound to the address itself is asked before one bound to all.
    let bound = ["127.0.0.1", "0.0.0.0", "::"].iter().find_map(|address| {
        let there = ports.iter().filter(|row| row.port == port);
        let there = there.filter(|row| row.address.as_deref().unwrap_or("127.0.0.1") == *address);
        let there: Vec<u32> = there.map(|row| row.pid).collect();
        (!there.is_empty()).then_some(there)
    });
    // Another user's is not listed everywhere.
    let Some(bound) = bound else {
        return Listener::Another;
    };
    if bound.iter().all(|one| *one == pid) {
        return Listener::It;
    }
    let Ok(processes) = table.processes() else {
        return Listener::Unknown;
    };
    let parent = |of: u32| {
        let row = processes.iter().find(|row| row.pid == of)?;
        (row.parent_pid != 0 && row.parent_pid != of).then_some(row.parent_pid)
    };
    let is_of_it = |one: &u32| {
        std::iter::successors(Some(*one), |of| parent(*of))
            .take(PARENTS)
            .any(|of| of == pid)
    };
    if bound.iter().all(is_of_it) {
        Listener::It
    } else {
        Listener::Another
    }
}

/// Reads what it prints until it ends, for [`Trouble`] alone.
async fn read(output: ServiceOutput, trouble: Arc<watch::Sender<Option<Trouble>>>) {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    loop {
        line.clear();
        // A longer line is looked at in pieces.
        match (&mut output).take(LINE).read_until(b'\n', &mut line).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                if let Some(found) = trouble_in(&String::from_utf8_lossy(&line)) {
                    trouble.send_replace(Some(found));
                }
            }
        }
    }
}

fn trouble_in(line: &str) -> Option<Trouble> {
    let line = line.to_ascii_lowercase();
    let says = |any: &[&str]| any.iter().any(|words| line.contains(words));
    if says(&[
        "out of memory",
        "outofdevicememory",
        "failed to allocate",
        "unable to allocate",
        "insufficient memory",
    ]) {
        Some(Trouble::NoRoom)
    } else if says(&["unknown model architecture", "unknown pre-tokenizer type"]) {
        Some(Trouble::Unknown)
    } else if says(&["invalid argument", "error while handling argument"]) {
        Some(Trouble::Option)
    } else {
        None
    }
}

/// Follows what it says of its models until it ends.
async fn follow(
    events: reqwest::RequestBuilder,
    tell: Arc<watch::Sender<News>>,
    moved: Moved,
    follows: oneshot::Sender<()>,
) {
    let Ok(mut answer) = events.send().await else {
        return;
    };
    let _ = follows.send(());
    let mut events = super::events::Events::default();
    while let Ok(Some(piece)) = answer.chunk().await {
        for event in events.take(&piece) {
            let Some(event) = super::events::data(&event)
                .and_then(|data| serde_json::from_slice::<Event>(data).ok())
            else {
                continue;
            };
            if tell.send_if_modified(|news| event.changes(news)) {
                moved.moves();
            }
        }
    }
}

#[derive(Debug, Deserialize)]
struct Event {
    model: String,
    #[serde(default)]
    data: Option<Data>,
}

#[derive(Debug, Deserialize)]
struct Data {
    /// Not on every event, and not always a word.
    #[serde(default)]
    status: Option<serde_json::Value>,
    #[serde(default)]
    progress: Option<Progress>,
}

/// How far the part being loaded is, of all there are.
#[derive(Debug, Deserialize)]
struct Progress {
    #[serde(default)]
    stages: Vec<String>,
    #[serde(default)]
    current: String,
    #[serde(default)]
    value: f64,
}

impl Progress {
    fn of_all(&self) -> Option<f64> {
        let stages = self.stages.len().max(1);
        let at = self.stages.iter().position(|one| *one == self.current);
        #[allow(clippy::cast_precision_loss)]
        let far = (at.unwrap_or(0) as f64 + self.value.clamp(0.0, 1.0)) / stages as f64;
        // In hundredths, so what is told of it is not told more often.
        let far = (far * 100.0).round() / 100.0;
        (far > 0.0).then_some(far)
    }
}

impl Event {
    /// Whether it changes `news`, having changed it.
    fn changes(self, news: &mut News) -> bool {
        let before = news.clone();
        let data = self.data.as_ref();
        let status = data.and_then(|data| data.status.as_ref()?.as_str());
        match status {
            Some("loading") => {
                let progress = data.and_then(|data| data.progress.as_ref()?.of_all());
                if news.loaded.as_ref() == Some(&self.model) {
                    news.loaded = None;
                }
                news.loading = Some(Loading {
                    model: self.model,
                    progress,
                });
            }
            Some("loaded" | "sleeping") => {
                news.loading = None;
                news.loaded = Some(self.model);
            }
            Some("unloaded" | "failed") => {
                if news
                    .loading
                    .as_ref()
                    .is_some_and(|it| it.model == self.model)
                {
                    news.loading = None;
                }
                if news.loaded.as_ref() == Some(&self.model) {
                    news.loaded = None;
                }
            }
            _ => {}
        }
        *news != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::process_table::{PortRow, ProcessRow};

    fn told(news: &mut News, event: &str) -> bool {
        serde_json::from_str::<Event>(event).unwrap().changes(news)
    }

    #[tokio::test(start_paused = true)]
    async fn it_stands_still_once_nothing_moved_for_as_long_as_that() {
        let (moved, patience) = (Moved::new(), Duration::from_secs(600));
        // What it did before it was waited for does not count against it.
        tokio::time::sleep(patience * 2).await;
        let begun = Instant::now();
        let moves = async {
            for _ in 0..3 {
                tokio::time::sleep(patience - Duration::from_secs(1)).await;
                moved.moves();
            }
        };
        tokio::join!(moved.stands_still(patience), moves);
        assert_eq!(
            begun.elapsed(),
            (patience - Duration::from_secs(1)) * 3 + patience
        );
    }

    /// Process 7 runs 8, and 9 is nobody's here.
    struct Table(Vec<(u32, &'static str)>);

    impl ProcessTable for Table {
        fn processes(&self) -> crate::Result<Vec<ProcessRow>> {
            let row = |pid, parent_pid| ProcessRow {
                pid,
                parent_pid,
                name: String::new(),
                command_line: None,
            };
            Ok(vec![row(7, 1), row(8, 7), row(9, 1)])
        }

        fn listening(&self) -> crate::Result<Vec<PortRow>> {
            let rows = self.0.iter().map(|(pid, address)| PortRow {
                pid: *pid,
                port: 80,
                address: Some((*address).to_owned()),
            });
            Ok(rows.collect())
        }
    }

    #[test]
    fn whoever_listens_at_its_port_is_it_or_another() {
        let who = |rows: &[(u32, &'static str)]| listener_in(&Table(rows.to_vec()), 80, Some(7));
        assert_eq!(who(&[(7, "127.0.0.1")]), Listener::It);
        assert_eq!(who(&[(8, "127.0.0.1")]), Listener::It, "a script runs it");
        assert_eq!(who(&[(9, "127.0.0.1")]), Listener::Another);
        assert_eq!(who(&[(9, "0.0.0.0")]), Listener::Another);
        assert_eq!(who(&[(9, "0.0.0.0"), (7, "127.0.0.1")]), Listener::It);
        assert_eq!(
            who(&[(7, "127.0.0.1"), (9, "127.0.0.1")]),
            Listener::Another
        );
        assert_eq!(who(&[(7, "::1")]), Listener::Another);
        assert_eq!(listener_in(&Table(Vec::new()), 80, None), Listener::Unknown);
    }

    #[test]
    fn a_load_is_followed_through_its_parts_and_one_at_nothing_shows_no_number() {
        let mut news = News::default();
        let far = |news: &News| news.loading.as_ref().and_then(|loading| loading.progress);
        told(
            &mut news,
            r#"{"model":"a","event":"model_status","data":{"status":"loading"}}"#,
        );
        assert_eq!(news.loading.as_ref().unwrap().model, "a");
        assert_eq!(far(&news), None);
        let at = |stage: &str, value: f64| {
            format!(
                r#"{{"model":"a","event":"status_change","data":{{"status":"loading","progress":
                {{"stages":["text_model","mmproj_model"],"current":"{stage}","value":{value}}}}}}}"#
            )
        };
        assert!(!told(&mut news, &at("text_model", 0.0)));
        told(&mut news, &at("text_model", 0.5));
        assert_eq!(far(&news), Some(0.25));
        told(&mut news, &at("mmproj_model", 0.5));
        assert_eq!(far(&news), Some(0.75));
        told(
            &mut news,
            r#"{"model":"a","event":"status_change","data":{"status":"loaded","info":{}}}"#,
        );
        assert_eq!((news.loading, news.loaded), (None, Some("a".to_owned())));
    }

    #[test]
    fn a_model_that_goes_as_another_comes_does_not_undo_it() {
        let mut news = News {
            loading: None,
            loaded: Some("a".into()),
        };
        told(&mut news, r#"{"model":"b","data":{"status":"loading"}}"#);
        told(&mut news, r#"{"model":"a","data":{"status":"unloaded"}}"#);
        assert_eq!(news.loading.unwrap().model, "b");
        assert_eq!(news.loaded, None);
        // What is no status changes nothing.
        let mut none = News::default();
        assert!(!told(&mut none, r#"{"model":"*","event":"models_reload"}"#));
        assert!(!told(
            &mut none,
            r#"{"model":"a","data":{"status":{"value":"loaded"}}}"#
        ));
    }

    #[test]
    fn what_it_prints_of_a_failure_is_told_apart() {
        for (line, trouble) in [
            (
                "ggml_backend_cuda_buffer_type_alloc_buffer: failed to allocate CUDA0 buffer",
                Some(Trouble::NoRoom),
            ),
            (
                "error loading model: unknown model architecture: 'next'",
                Some(Trouble::Unknown),
            ),
            ("error: invalid argument: --fast", Some(Trouble::Option)),
            ("srv  update_slots: all slots are idle", None),
        ] {
            assert_eq!(trouble_in(line), trouble, "{line}");
        }
    }
}
