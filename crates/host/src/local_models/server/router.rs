//! One run of llama.cpp's server as a router: the process, and what it says of
//! the model it loads.
//!
//! It listens on a loopback port of its own and answers only to a key made for
//! this run, which nothing but Floti is given. It ends with the host, however
//! the host ends.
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
use tokio::sync::{oneshot, watch};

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

/// What to run it with.
pub struct Start<'a> {
    pub program: &'a Path,
    pub preset: &'a Path,
    pub launcher: &'a dyn ServiceLauncher,
    pub env: Vec<(OsString, OsString)>,
}

/// What it said of its models last.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct News {
    pub loading: Option<Loading>,
    pub loaded: Option<String>,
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

pub struct Router {
    origin: String,
    key: String,
    /// The file it was started from.
    pub program: PathBuf,
    client: reqwest::Client,
    news: Arc<watch::Sender<News>>,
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
        let not_started = |err: &dyn std::fmt::Display| format!("llama.cpp did not start: {err}.");
        let port = free_port().map_err(|err| not_started(&err))?;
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
                "--api-key".to_owned(),
                key.clone(),
                "--cors-origins".to_owned(),
                "localhost".to_owned(),
            ],
        );
        let folder = start.preset.parent().unwrap_or(Path::new("."));
        // Its variables stand for its options, and those are ours alone.
        let inherited = start.env.into_iter().filter(|(name, _)| {
            let name = name.to_string_lossy().to_ascii_uppercase();
            !["LLAMA_", "MTMD_"].iter().any(|own| name.starts_with(own))
        });
        let child = start
            .launcher
            .launch(&ServiceCommand {
                env: program_env(inherited, Vec::new(), &program),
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
            origin: format!("http://127.0.0.1:{port}"),
            key,
            program: start.program.to_owned(),
            client: client.clone(),
            news,
            ended,
            trouble,
            end: Mutex::new(Some(child.end)),
        };
        // Dropped before it listens, it ends.
        router.listens().await?;
        // Followed before it is asked for anything, or how the first load
        // goes would be missed. Without it a model answers all the same.
        let (follows, followed) = oneshot::channel();
        let events = router.get("/models/sse");
        tokio::spawn(follow(events, Arc::clone(&router.news), follows));
        let _ = tokio::time::timeout(FOLLOWED, followed).await;
        Ok(router)
    }

    async fn listens(&self) -> Result<(), String> {
        let listens = async {
            loop {
                let asked = self.get("/health").timeout(POLL_TIMEOUT).send().await;
                if asked.is_ok_and(|answer| answer.status().is_success()) {
                    return;
                }
                tokio::time::sleep(POLL).await;
            }
        };
        tokio::select! {
            listened = tokio::time::timeout(PATIENCE, listens) => {
                listened.map_err(|_| "llama.cpp did not start in time.".to_owned())
            }
            () = self.ended() => Err(match self.trouble().await {
                Some(Trouble::Option) => {
                    "llama.cpp did not start: it does not take one of the further options.".to_owned()
                }
                _ => "llama.cpp did not start.".to_owned(),
            }),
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
        let asked = self.get("/models?reload=1").send().await;
        asked.is_ok_and(|answer| answer.status().is_success())
    }

    pub fn news(&self) -> watch::Receiver<News> {
        self.news.subscribe()
    }

    /// `model` has answered, so it is loaded whatever was heard of it.
    pub fn has_loaded(&self, model: &str) {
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

/// A port nothing listens on, for it to take.
fn free_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    Ok(listener.local_addr()?.port())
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
            tell.send_if_modified(|news| event.changes(news));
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

    fn told(news: &mut News, event: &str) -> bool {
        serde_json::from_str::<Event>(event).unwrap().changes(news)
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
