//! The pages of plugins that sessions are about: `session:links` and
//! `session:takeLink`, and the `floti.*` calls that leave them.
//!
//! A plugin leaves a link to one of its own tabs in the session whose agent
//! called one of its tools, and may change or remove what it left. A list
//! holds the links of its session and of every session below it
//! ([`family`](super::family)), running or ended, each page once: as it was
//! linked last, with the name of the session below it was linked in.
//!
//! **Kept by the session's `thread`**, so they are there through a restart, a
//! restore and a resume. A session keeps the [`MOST_KEPT`] linked last.
//!
//! **Only what the manifest names now is listed.** A link of a plugin that is
//! off, failed or gone, or to a tab its manifest no longer has, stays in the
//! database and in no list, and is back with it.
//!
//! **Taken away from one list.** [`LinkBook::take`] marks the page in the
//! session it was taken from, so the sessions above and below keep theirs.
//!
//! Nothing of a link is logged. A plugin is told nothing of the sessions that
//! have one, or that none has.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use floti_protocol::channel::Router;
use floti_protocol::channels::agent_desktop::DesktopOpen;
use floti_protocol::channels::plugins::{
    PluginErrorCode, PluginInfo, PluginParamValue, PluginParams, PluginSurfaceKind,
};
use floti_protocol::channels::sessions::{
    HostSessionKey, PluginLink, PluginLinks, PluginLinksEvent, SessionLinks, SessionTakeLink,
};
use floti_protocol::delivery::ClientChannels;
use rusqlite::{Connection, OptionalExtension as _, params};
use serde::{Deserialize, Deserializer};
use tokio::sync::Notify;

use super::blocking::{BlockingRoutes, Ordered};
use super::family::{Family, family};
use super::plugins::{PluginSessions, now_ms};
use super::{Caller, Feature, FeatureContext};
use crate::plugins::call::{
    CallContext, CallOrigin, CallResult, Methods, PluginCallError, argument, nothing,
};
use crate::server::hosted::{off_runtime, session_id};
use crate::server::topics::{Followed, Topics};
use crate::session::ClientId;
use crate::store::Store;

/// How many links of its own a session keeps.
const MOST_KEPT: u32 = 50;
/// How many links one list holds: a session may have hundreds below it.
const MOST_LISTED: usize = 500;

/// The longest title, note and words of a link, in characters. A longer one is cut.
const TITLE_MAX: usize = 120;
const NOTE_MAX: usize = 60;
const TEXT_MAX: usize = 60;

/// The most titles [`LinkBook::titles`] answers.
const TITLES_MOST: u32 = 200;

/// What a tab's parameters may be: as `pluginParamsProblem` in the core says.
const PARAMS_MOST: usize = 16;
const PARAM_KEY_MAX: usize = 64;
const PARAM_VALUE_MAX: usize = 512;

/// The links plugins left in sessions, in the host's database.
pub(crate) struct LinkBook {
    store: Arc<Mutex<Store>>,
    /// The tabs of each plugin whose links are listed now, with a number that
    /// changes whenever they do.
    listed: Mutex<(u64, Arc<Tabs>)>,
    changed: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

type Tabs = HashMap<String, BTreeSet<String>>;

/// A page of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Page {
    plugin: String,
    tab: String,
    /// Its parameters in one spelling.
    params: String,
}

impl Page {
    fn id(&self) -> String {
        let Self {
            plugin,
            tab,
            params,
        } = self;
        format!("{plugin}/{tab}?{params}")
    }
}

/// What `call.link` is given.
#[derive(Debug, Deserialize)]
struct Given {
    tab: String,
    #[serde(default)]
    params: Option<PluginParams>,
    title: String,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    text: Option<String>,
}

/// What `floti.links.update` is given: what is left out stays, and a note of
/// null is taken away.
#[derive(Debug, Default, Deserialize)]
struct Changed {
    #[serde(default)]
    title: Option<String>,
    #[serde(default, deserialize_with = "said")]
    note: Option<Option<String>>,
}

fn said<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(value).map(Some)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn unread(err: rusqlite::Error) -> String {
    format!("Floti could not read or write the session's links: {err}")
}

impl LinkBook {
    pub fn new(store: Arc<Mutex<Store>>) -> Self {
        Self {
            store,
            listed: Mutex::default(),
            changed: OnceLock::new(),
        }
    }

    /// The registry's list now: the links of each plugin that is on and
    /// loaded are listed, to the tabs it has.
    pub fn installed(&self, list: &[PluginInfo]) {
        let tabs: Tabs = list
            .iter()
            .filter(|plugin| plugin.enabled && plugin.error.is_none())
            .filter_map(|plugin| {
                let id = plugin.id.clone()?;
                Some((id, plugin.tabs.keys().cloned().collect()))
            })
            .collect();
        {
            let mut listed = lock(&self.listed);
            if *listed.1 == tabs {
                return;
            }
            *listed = (listed.0 + 1, Arc::new(tabs));
        }
        self.tell();
    }

    fn tell(&self) {
        if let Some(changed) = self.changed.get() {
            changed();
        }
    }

    /// Links `page` in session `session`, or says anew what it is and lists it
    /// first.
    fn link(
        &self,
        session: u64,
        page: &Page,
        title: &str,
        note: Option<&str>,
        text: Option<&str>,
        now: u64,
    ) -> Result<(), String> {
        {
            let store = lock(&self.store);
            let conn = store.connection();
            let thread = thread_of(conn, session)?;
            let tx = conn.unchecked_transaction().map_err(unread)?;
            tx.prepare_cached(
                "INSERT INTO session_links \
                 (thread, plugin, tab, params, title, note, text, linked_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, \
                         max(?8, (SELECT coalesce(max(linked_at), 0) + 1 FROM session_links))) \
                 ON CONFLICT (thread, plugin, tab, params) DO UPDATE SET \
                 title = excluded.title, note = excluded.note, text = excluded.text, \
                 linked_at = excluded.linked_at",
            )
            .and_then(|mut insert| {
                insert.execute(params![
                    thread,
                    page.plugin,
                    page.tab,
                    page.params,
                    title,
                    note,
                    text,
                    i64::try_from(now).unwrap_or(i64::MAX - 1),
                ])
            })
            .map_err(unread)?;
            tx.prepare_cached(
                "DELETE FROM session_links WHERE thread = ?1 AND linked_at NOT IN \
                 (SELECT linked_at FROM session_links WHERE thread = ?1 \
                  ORDER BY linked_at DESC LIMIT ?2)",
            )
            .and_then(|mut delete| delete.execute(params![thread, MOST_KEPT]))
            .map_err(unread)?;
            tx.commit().map_err(unread)?;
        }
        self.tell();
        Ok(())
    }

    /// Changes what is said of `page` in every session that has it. Where it
    /// stands in their lists stays.
    fn update(
        &self,
        page: &Page,
        title: Option<&str>,
        note: Option<Option<&str>>,
    ) -> Result<(), String> {
        let changed = lock(&self.store)
            .connection()
            .prepare_cached(
                "UPDATE session_links SET title = coalesce(?4, title), \
                 note = CASE WHEN ?5 THEN ?6 ELSE note END \
                 WHERE plugin = ?1 AND tab = ?2 AND params = ?3",
            )
            .and_then(|mut update| {
                update.execute(params![
                    page.plugin,
                    page.tab,
                    page.params,
                    title,
                    note.is_some(),
                    note.flatten(),
                ])
            })
            .map_err(unread)?;
        if changed > 0 {
            self.tell();
        }
        Ok(())
    }

    /// Removes `page` from every session that has it.
    fn remove(&self, page: &Page) -> Result<(), String> {
        let removed = {
            let store = lock(&self.store);
            let conn = store.connection();
            let mut removed = 0;
            for table in ["session_links", "session_links_taken"] {
                removed += conn
                    .prepare_cached(&format!(
                        "DELETE FROM {table} WHERE plugin = ?1 AND tab = ?2 AND params = ?3"
                    ))
                    .and_then(|mut delete| {
                        delete.execute(params![page.plugin, page.tab, page.params])
                    })
                    .map_err(unread)?;
            }
            removed
        };
        if removed > 0 {
            self.tell();
        }
        Ok(())
    }

    /// Takes the link `id` away from the list of session `session`.
    ///
    /// # Errors
    ///
    /// A sentence when there is no such session, or it cannot be written. A
    /// link that is not in the list is no error: it is gone already.
    pub fn take(&self, session: u64, id: &str) -> Result<(), String> {
        let tabs = Arc::clone(&lock(&self.listed).1);
        {
            let store = lock(&self.store);
            let conn = store.connection();
            let thread = thread_of(conn, session)?;
            let family = family_of(conn, session)?;
            let found = links_of(conn, &family, &tabs)
                .map_err(unread)?
                .into_iter()
                .find(|(_, link)| link.id == id);
            let Some((page, link)) = found else {
                return Ok(());
            };
            conn.prepare_cached(
                "INSERT INTO session_links_taken (thread, plugin, tab, params, until) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT (thread, plugin, tab, params) DO UPDATE SET until = excluded.until",
            )
            .and_then(|mut insert| {
                insert.execute(params![
                    thread,
                    page.plugin,
                    page.tab,
                    page.params,
                    i64::try_from(link.at).unwrap_or(i64::MAX),
                ])
            })
            .map_err(unread)?;
        }
        self.tell();
        Ok(())
    }

    /// What the pages linked in the running sessions are called, the newest
    /// first, at most [`TITLES_MOST`]. None where they cannot be read.
    pub fn titles(&self) -> Vec<String> {
        titles_in(lock(&self.store).connection()).unwrap_or_default()
    }

    /// What `desktop_open` opens for the link of session `session` that
    /// `named` calls by its words or its title.
    ///
    /// # Errors
    ///
    /// A sentence when it has none so called, naming some that it has.
    pub fn opening(&self, session: u64, named: &str) -> Result<DesktopOpen, String> {
        let tabs = Arc::clone(&lock(&self.listed).1);
        let links = {
            let store = lock(&self.store);
            let conn = store.connection();
            links_of(conn, &family_of(conn, session)?, &tabs).map_err(unread)?
        };
        let is_named = |said: &str| said.to_lowercase() == named.to_lowercase();
        let by_words = (links.iter())
            .find(|(_, link)| link.text.as_deref().is_some_and(is_named))
            .or_else(|| links.iter().find(|(_, link)| is_named(&link.title)));
        if let Some((_, link)) = by_words {
            return Ok(DesktopOpen::Plugin {
                plugin: link.plugin.clone(),
                tab: link.tab.clone(),
                params: link.params.clone(),
                title: link.title.clone(),
            });
        }
        if links.is_empty() {
            return Err(
                "Your session has no plugin pages: a plugin's tool leaves one as it is used."
                    .to_owned(),
            );
        }
        let mut has = String::new();
        for (n, (_, link)) in links.iter().take(10).enumerate() {
            let comma = if n == 0 { "" } else { ", " };
            let _ = write!(has, "{comma}{}", link.text.as_ref().unwrap_or(&link.title));
        }
        Err(format!(
            "Your session has no plugin page called {named}. Its latest are: {has}."
        ))
    }
}

fn titles_in(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    conn.prepare_cached(
        "SELECT title FROM session_links \
         WHERE thread IN (SELECT thread FROM sessions WHERE status = 'running') \
         GROUP BY title ORDER BY max(linked_at) DESC LIMIT ?1",
    )?
    .query_map([TITLES_MOST], |row| row.get(0))?
    .collect()
}

/// The lasting id of session `session`.
fn thread_of(conn: &Connection, session: u64) -> Result<String, String> {
    // A plugin is told this, and never the session's number.
    let none = || "The session is not there any more.".to_owned();
    let id = session_id(session).ok_or_else(none)?;
    conn.prepare_cached("SELECT thread FROM sessions WHERE id = ?1")
        .and_then(|mut select| {
            select
                .query_row([id.0], |row| row.get::<_, Option<String>>(0))
                .optional()
        })
        .map_err(unread)?
        .flatten()
        .ok_or_else(none)
}

fn family_of(conn: &Connection, session: u64) -> Result<Family, String> {
    family(conn, session)
        .map_err(unread)?
        .ok_or_else(|| format!("There is no session {session}."))
}

/// Whether any session has a link.
fn has_links(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT EXISTS (SELECT 1 FROM session_links)")?
        .query_row([], |row| row.get(0))
}

/// The links of `family`, each page once, the latest linked first: those to
/// `tabs`, and not taken away from the list of the session at its top.
fn links_of(
    conn: &Connection,
    family: &Family,
    tabs: &Tabs,
) -> rusqlite::Result<Vec<(Page, PluginLink)>> {
    // The name of the session of each thread, or none for the one at the top.
    let mut threads: HashMap<&str, Option<&str>> = HashMap::new();
    for member in family.members.iter().rev() {
        if let Some(thread) = &member.thread {
            let name = member.is_below.then_some(member.name.as_str());
            let held = threads.entry(thread).or_insert(name);
            if !member.is_below {
                *held = None;
            }
        }
    }
    let own: Vec<&str> = threads
        .iter()
        .filter(|(_, name)| name.is_none())
        .map(|(thread, _)| *thread)
        .collect();
    let taken: HashMap<Page, u64> = conn
        .prepare_cached(
            "SELECT plugin, tab, params, until FROM session_links_taken \
             WHERE thread IN (SELECT value FROM json_each(?1))",
        )?
        .query_map([serde_json::json!(own).to_string()], |row| {
            Ok((page_in(row)?, row.get::<_, i64>(3)?.unsigned_abs()))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let all: Vec<&&str> = threads.keys().collect();
    let mut select = conn.prepare_cached(
        "SELECT plugin, tab, params, title, note, text, linked_at, thread FROM session_links \
         WHERE thread IN (SELECT value FROM json_each(?1)) ORDER BY linked_at DESC",
    )?;
    let mut rows = select.query([serde_json::json!(all).to_string()])?;
    let mut seen: HashSet<Page> = HashSet::new();
    let mut links = Vec::new();
    while let Some(row) = rows.next()? {
        let page = page_in(row)?;
        let at = row.get::<_, i64>(6)?.unsigned_abs();
        let is_listed = tabs
            .get(&page.plugin)
            .is_some_and(|tabs| tabs.contains(&page.tab));
        if !is_listed || !seen.insert(page.clone()) {
            continue;
        }
        if taken.get(&page).is_some_and(|until| at <= *until) {
            continue;
        }
        let Ok(params) = serde_json::from_str(&page.params) else {
            continue;
        };
        let thread: String = row.get(7)?;
        let link = PluginLink {
            id: page.id(),
            plugin: page.plugin.clone(),
            tab: page.tab.clone(),
            params,
            title: row.get(3)?,
            note: row.get(4)?,
            text: row.get(5)?,
            at,
            child: threads
                .get(thread.as_str())
                .copied()
                .flatten()
                .map(str::to_owned),
        };
        links.push((page, link));
        if links.len() == MOST_LISTED {
            break;
        }
    }
    Ok(links)
}

fn page_in(row: &rusqlite::Row<'_>) -> rusqlite::Result<Page> {
    Ok(Page {
        plugin: row.get(0)?,
        tab: row.get(1)?,
        params: row.get(2)?,
    })
}

/// `params` in one spelling: its keys in order, and a whole number without
/// a fraction. Or why they are not a tab's.
fn spelled(params: &PluginParams) -> Result<String, String> {
    if params.0.len() > PARAMS_MOST {
        return Err(format!(
            "expected at most {PARAMS_MOST} parameters, got {}",
            params.0.len()
        ));
    }
    let mut spelled = serde_json::Map::new();
    for (key, value) in &params.0 {
        let is_named = key
            .chars()
            .all(|each| each.is_ascii_alphanumeric() || "_.-".contains(each));
        if key.is_empty() || key.len() > PARAM_KEY_MAX || !is_named {
            return Err(format!(
                "parameter name {key:?} must be letters, digits, dots, dashes and underscores"
            ));
        }
        let value = match value {
            PluginParamValue::Flag(flag) => serde_json::json!(flag),
            PluginParamValue::Text(text) if text.encode_utf16().count() > PARAM_VALUE_MAX => {
                return Err(format!(
                    "parameter {key} is longer than {PARAM_VALUE_MAX} characters"
                ));
            }
            PluginParamValue::Text(text) => serde_json::json!(text),
            PluginParamValue::Number(number) if !number.is_finite() => {
                return Err(format!("parameter {key} must be a finite number"));
            }
            #[expect(clippy::cast_possible_truncation, reason = "a whole number in range")]
            PluginParamValue::Number(number) => {
                if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
                    serde_json::json!(*number as i64)
                } else {
                    serde_json::json!(number)
                }
            }
        };
        spelled.insert(key.clone(), value);
    }
    Ok(serde_json::Value::Object(spelled).to_string())
}

/// `text` as one line of at most `most` characters, or `None` for one that
/// says nothing.
fn line(text: &str, most: usize) -> Option<String> {
    let line: Vec<&str> = text.split_whitespace().collect();
    let line = line.join(" ");
    let cut: String = line.chars().take(most).collect();
    Some(cut.trim_end().to_owned()).filter(|line| !line.is_empty())
}

/// The page of the plugin that calls: one of the tabs its manifest declares.
fn page_of(
    context: &CallContext,
    tab: &str,
    params: Option<&PluginParams>,
) -> Result<Page, PluginCallError> {
    if !context.manifest.tabs.contains_key(tab) {
        return Err(PluginCallError::not_declared(format!(
            "{tab:?} is not one of the tabs the manifest declares"
        )));
    }
    let params = params.map_or_else(|| Ok("{}".to_owned()), spelled);
    Ok(Page {
        plugin: context.plugin.clone(),
        tab: tab.to_owned(),
        params: params.map_err(PluginCallError::invalid)?,
    })
}

const A_TITLE: &str = "a link needs a title";
const A_PAGE: &str = "links take the name of a tab, then its parameters";

/// Registers `links.add`, which only a tool call's own `link` makes, and
/// `links.update` and `links.remove`, for the plugin's pages and its
/// background alike.
pub(super) fn register_methods(
    methods: &Methods,
    book: &Arc<LinkBook>,
    sessions: Arc<PluginSessions>,
) {
    let linking = Arc::clone(book);
    methods.register("links.add", move |context, args| {
        let book = Arc::clone(&linking);
        let sessions = Arc::clone(&sessions);
        async move {
            // A page would be naming a session it saw in a list.
            let is_background = context.origin == CallOrigin::Host
                && context.surface == PluginSurfaceKind::Background;
            if !is_background {
                return Err(PluginCallError::new(
                    PluginErrorCode::NotAllowed,
                    "only the handler of a tool call can leave a link in its session",
                ));
            }
            let session: String = argument(&args, 0, "a link is left by a tool call")?;
            let given: Given =
                argument(&args, 1, "a link is { tab, params?, title, note?, text? }")?;
            let page = page_of(&context, &given.tab, given.params.as_ref())?;
            let title =
                line(&given.title, TITLE_MAX).ok_or_else(|| PluginCallError::invalid(A_TITLE))?;
            let note = given.note.and_then(|note| line(&note, NOTE_MAX));
            let text = given.text.and_then(|text| line(&text, TEXT_MAX));
            let row = sessions
                .row_of(&session)
                .ok_or_else(|| PluginCallError::unavailable("the session of the call is gone"))?;
            written(move || {
                book.link(
                    row,
                    &page,
                    &title,
                    note.as_deref(),
                    text.as_deref(),
                    now_ms(),
                )
            })
            .await
        }
    });
    let updating = Arc::clone(book);
    methods.register("links.update", move |context, args| {
        let book = Arc::clone(&updating);
        async move {
            let page = named_page(&context, &args)?;
            let changed: Option<Changed> =
                argument(&args, 2, "a link's change is { title?, note? }")?;
            let changed = changed.unwrap_or_default();
            let title = match changed.title {
                None => None,
                Some(title) => {
                    Some(line(&title, TITLE_MAX).ok_or_else(|| PluginCallError::invalid(A_TITLE))?)
                }
            };
            let note = changed
                .note
                .map(|note| note.and_then(|note| line(&note, NOTE_MAX)));
            written(move || {
                let note = note.as_ref().map(Option::as_deref);
                book.update(&page, title.as_deref(), note)
            })
            .await
        }
    });
    let removing = Arc::clone(book);
    methods.register("links.remove", move |context, args| {
        let book = Arc::clone(&removing);
        async move {
            let page = named_page(&context, &args)?;
            written(move || book.remove(&page)).await
        }
    });
}

fn named_page(
    context: &CallContext,
    args: &[floti_protocol::Payload],
) -> Result<Page, PluginCallError> {
    let tab: String = argument(args, 0, A_PAGE)?;
    let params: Option<PluginParams> = argument(args, 1, A_PAGE)?;
    page_of(context, &tab, params.as_ref())
}

/// Does `work` off the runtime: it writes to the database.
async fn written(work: impl FnOnce() -> Result<(), String> + Send + 'static) -> CallResult {
    off_runtime(work)
        .await
        .map(|()| nothing())
        .map_err(PluginCallError::unavailable)
}

/// The links of each session followed.
struct LinksOf(Arc<LinkBook>);

/// One session's links, as they were at the last look.
struct Listing {
    session: u64,
    /// How many changes the database had taken, and which tabs were listed,
    /// when they were read.
    read_at: Option<(u64, u64)>,
    told: Vec<PluginLink>,
}

impl Followed for LinksOf {
    type Channel = SessionLinks;
    type Topic = Listing;

    fn open(&self, session: u64, _wake: &Arc<Notify>) -> Result<Listing, String> {
        family_of(lock(&self.0.store).connection(), session)?;
        Ok(Listing {
            session,
            read_at: None,
            told: Vec::new(),
        })
    }

    fn look(&self, topic: &mut Listing) -> Result<Vec<PluginLinksEvent>, String> {
        let (number, tabs) = {
            let listed = lock(&self.0.listed);
            (listed.0, Arc::clone(&listed.1))
        };
        let now: Vec<PluginLink> = {
            let store = lock(&self.0.store);
            let conn = store.connection();
            let read_at = Some((conn.total_changes(), number));
            if topic.read_at == read_at {
                return Ok(Vec::new());
            }
            // Every write to the database leads here, so while no session has
            // a link none looks for the sessions below it.
            let links = if has_links(conn).map_err(unread)? {
                match family(conn, topic.session).map_err(unread)? {
                    Some(family) => links_of(conn, &family, &tabs).map_err(unread)?,
                    // One that was deleted leaves the list as it was.
                    None => return Ok(Vec::new()),
                }
            } else {
                Vec::new()
            };
            topic.read_at = read_at;
            links.into_iter().map(|(_, link)| link).collect()
        };
        let event = difference(&topic.told, &now);
        topic.told = now;
        Ok(event.into_iter().collect())
    }

    fn snapshot(&self, topic: &Listing) -> PluginLinks {
        PluginLinks {
            links: topic.told.clone(),
        }
    }
}

/// What leads from `before` to `now`, or `None` where they are the same.
fn difference(before: &[PluginLink], now: &[PluginLink]) -> Option<PluginLinksEvent> {
    let held: HashMap<&str, &PluginLink> =
        before.iter().map(|link| (link.id.as_str(), link)).collect();
    let there: HashSet<&str> = now.iter().map(|link| link.id.as_str()).collect();
    let event = PluginLinksEvent {
        links: now
            .iter()
            .filter(|link| held.get(link.id.as_str()) != Some(link))
            .cloned()
            .collect(),
        gone: before
            .iter()
            .filter(|link| !there.contains(link.id.as_str()))
            .map(|link| link.id.clone())
            .collect(),
    };
    (!event.links.is_empty() || !event.gone.is_empty()).then_some(event)
}

/// Serves the links to the user's own clients.
pub(super) struct Links {
    book: Arc<LinkBook>,
    followed: Arc<Topics<LinksOf>>,
    taken: Ordered,
}

impl Links {
    pub fn new(context: &FeatureContext) -> Self {
        let book = Arc::new(LinkBook::new(context.hosted.ledger().shared_store()));
        let followed = Topics::serve(&context.events, LinksOf(Arc::clone(&book)));
        let waking = Arc::downgrade(&followed);
        let _ = book.changed.set(Box::new(move || {
            if let Some(followed) = waking.upgrade() {
                followed.wake_all();
            }
        }));
        Self {
            book,
            followed,
            taken: Ordered::default(),
        }
    }

    pub fn book(&self) -> &Arc<LinkBook> {
        &self.book
    }
}

impl Feature for Links {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        router.handle_ordered::<SessionTakeLink, _>(&self.taken, move |request| {
            let book = Arc::clone(&self.book);
            move || book.take(request.host_session_id, &request.id)
        });
    }

    fn subscriptions_changed(&self, client: ClientId, channels: &ClientChannels<'_>) {
        let sessions = channels.keys::<SessionLinks>().into_iter();
        let sessions = sessions.map(|HostSessionKey { host_session_id }| host_session_id);
        self.followed.follow(client, sessions.collect());
    }

    fn client_left(&self, client: ClientId) {
        self.followed.follow(client, BTreeSet::new());
    }
}

#[cfg(test)]
mod tests;
