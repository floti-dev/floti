//! floti-artifacts: the pages agents make, kept by the host for the user and
//! for every session, served on the agent tools listener at `/mcp/artifacts`.
//!
//! The name, route, instructions and every tool's description and input
//! schema come from `artifact_tools.json`. The tools are thin over the host's
//! [`ArtifactBook`], which every session shares: one session changes what
//! another made, whichever agent either runs. How to make a page is in the
//! skill a session with this family is given ([`crate::agent::shipped_skills`]).
//!
//! **An answer costs the agent that reads it.** Each is plain text with only
//! what the next call needs. A long page answers its outline, then one section
//! at a time, and its source only when asked for, in parts.
//!
//! **What is published opens beside its session**, in the window the desktop
//! relay chooses for it, unless `desktopMcp` is off: that setting is whether
//! sessions open views at all. The agent does not wait for the window, and is
//! not told when there is none.
//!
//! `artifact_publish` takes no file the session's rules deny it to read: what
//! is published can be read by every session.
//!
//! `artifact_edit` writes into the session's folder, so it is refused where
//! the session's mode or its rules forbid a write there. The mode is the one
//! the agent last said it runs in, or else the one it was launched in.
//!
//! Sessions keep their pages under `.floti/artifacts` of their own folder, so
//! a publish from there and an edit keep `.floti/` out of `git status`, as
//! making a worktree does.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock, Weak};

use floti_protocol::channel::to_payload;
use floti_protocol::channels::agent_desktop::DesktopOpen;
use floti_protocol::channels::common::PermissionMode;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::desktop_tools::{
    DESKTOP_OPEN, DesktopWorld, NO_RECORD, NO_SESSION_YET, STILL_STARTING, caller_for, path_from,
};
use super::features::{
    ArtifactBook, DesktopCaller, DesktopRelay, Found, Maker, Problems, Publish, Published, Read,
    ReadAsk, Reading, SectionLine,
};
use super::hosted::{AgentDid, Hosted, session_id};
use crate::agent::hook::Rules;
use crate::agent::launch_folder::read_status;
use crate::agent::live::{ARTIFACT_PUBLISH, published};
use crate::agent::rules::{Action, Cause, Decision, LaunchRules, RULES_FILE};
use crate::agent::transcript::parse_instant;
use crate::agent_tools::{
    CallToolResult, Caller, ContentBlock, JsonObject, Tool, ToolAnnotations, ToolFamily, ToolFuture,
};
use crate::session::epoch_ms;
use crate::workspace::files::paths::real_path;
use crate::workspace::worktrees::{FLOTI_FOLDER, hide_floti_folder};

#[derive(Debug, Deserialize)]
struct Table {
    name: String,
    path: String,
    instructions: String,
    tools: Vec<Spec>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spec {
    name: String,
    description: String,
    input_schema: JsonObject,
    /// It changes nothing: listed with `readOnlyHint`.
    #[serde(default)]
    read_only: bool,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("artifact_tools.json"))
        .expect("artifact_tools.json is the artifact tools' table")
});

const ARTIFACT_FIND: &str = "artifact_find";
const ARTIFACT_READ: &str = "artifact_read";
const ARTIFACT_EDIT: &str = "artifact_edit";
const ARTIFACT_DELETE: &str = "artifact_delete";

/// The answer once the host has let go of what the tools read.
const STOPPING: &str = "Floti's host is stopping, so its artifacts cannot be reached now.";

/// The most sections one outline lists.
const OUTLINE_MAX: usize = 60;

/// The most problems of one kind an answer names.
const PROBLEMS_MAX: usize = 10;

/// What the tools reach.
pub(crate) trait ArtifactWorld: Send + Sync + 'static {
    /// The artifacts, or the sentence saying why they cannot be had.
    fn book(&self) -> Result<Arc<ArtifactBook>, String>;

    /// Session `id`'s folder, and it as the maker of a version, or the
    /// sentence saying why the host cannot tell. Blocking: it reads the store.
    fn session(&self, id: u64) -> Result<(PathBuf, Maker), String>;

    /// Who session `id` is to the desktop relay. Blocking: it reads the store.
    fn opens_as(&self, id: u64) -> Result<DesktopCaller, String>;

    /// Whether session `id`'s mode and rules let it write `path`, asked about
    /// or not. Blocking: it reads the session's launch folder.
    fn may_write(&self, id: u64, path: &Path) -> bool;

    /// Deletes the artifact `artifact` for the agent of session `id`, once the
    /// user's window shows it with its Undo, and answers its title. Blocking.
    fn delete(&self, id: u64, artifact: &str) -> Result<String, String>;

    /// What the rules of session `id`, which runs in `folder`, keep it from
    /// reading, or the sentence saying why the host cannot tell. Blocking: it
    /// reads the session's launch folder.
    fn unread(&self, id: u64, folder: &Path) -> Result<Unread, String>;
}

/// What a session's rules keep it from reading, whatever its mode: the mode
/// decides what is asked about, and a rule what is not read at all.
pub(crate) struct Unread {
    /// `None` for a session whose agent Floti's hook applies no rules to.
    rules: Option<Box<LaunchRules>>,
    /// The session's folder, as spelled and as resolved.
    folder: PathBuf,
    real_folder: PathBuf,
}

impl Unread {
    fn new(rules: Option<Box<LaunchRules>>, folder: &Path) -> Self {
        Self {
            rules,
            folder: folder.to_path_buf(),
            real_folder: real_path(folder),
        }
    }

    /// Why the file at `path`, which resolves to `real`, is not read. Each is
    /// judged, and what is in the session's folder from there: a rule is
    /// about a path as written, and a link or a short name writes another.
    fn refuses(&self, path: &Path, real: &Path) -> Option<String> {
        let rules = self.rules.as_deref()?;
        let below = |path: &Path, folder: &Path| {
            // After `./`, a name that starts with `~` is not the home folder.
            let below = path.strip_prefix(folder).ok()?;
            Some(Path::new(".").join(below))
        };
        [
            Some(path.to_path_buf()),
            Some(real.to_path_buf()),
            below(path, &self.folder),
            below(real, &self.real_folder),
        ]
        .into_iter()
        .flatten()
        .find_map(|spelled| {
            let action = Action::Read {
                path: spelled.display().to_string(),
            };
            let verdict = rules.judge_by_rules(&action);
            match verdict.reason?.cause {
                Cause::Rule(rule) if verdict.decision == Decision::Deny => Some(format!(
                    "{} was not published: this session's rule {rule} denies reading it.",
                    path.display()
                )),
                _ => None,
            }
        })
    }
}

/// The family: its switch, the relay a published artifact is opened through,
/// and the world, once the host has built it.
pub(crate) struct ArtifactTools {
    on: AtomicBool,
    /// Whether sessions may open views: the `desktopMcp` setting.
    opens: AtomicBool,
    relay: Arc<DesktopRelay>,
    world: OnceLock<Arc<dyn ArtifactWorld>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindArguments {
    text: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArguments {
    id: String,
    /// A title, or a number as text or as itself.
    section: Option<Value>,
    source: Option<usize>,
    version: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishArguments {
    path: String,
    title: Option<String>,
    summary: Option<String>,
    id: Option<String>,
    from: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdArguments {
    id: String,
}

impl ArtifactTools {
    /// The family, off until it is switched on, opening what is published
    /// through `relay`.
    pub fn new(relay: Arc<DesktopRelay>) -> Self {
        Self {
            on: AtomicBool::new(false),
            opens: AtomicBool::new(false),
            relay,
            world: OnceLock::new(),
        }
    }

    /// Switches the family, and whether what is published opens.
    pub fn switch(&self, on: bool, opens: bool) {
        self.on.store(on, Ordering::SeqCst);
        self.opens.store(opens, Ordering::SeqCst);
    }

    /// What the tools reach from now on. Only the first call counts.
    pub fn answer_from(&self, world: Arc<dyn ArtifactWorld>) {
        let _ = self.world.set(world);
    }

    /// What `look` answers from the world, off the host's runtime.
    async fn ask_world<T: Send + 'static>(
        &self,
        look: impl FnOnce(&dyn ArtifactWorld) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let world = self
            .world
            .get()
            .cloned()
            .ok_or_else(|| STILL_STARTING.to_owned())?;
        tokio::task::spawn_blocking(move || look(world.as_ref()))
            .await
            .unwrap_or_else(|_| Err("Floti could not do that: it failed inside Floti.".to_owned()))
    }

    async fn find(&self, arguments: JsonObject) -> Result<String, String> {
        let FindArguments { text } = read_arguments(ARTIFACT_FIND, arguments)?;
        self.ask_world(move |world| {
            let found = world.book()?.find(text.as_deref())?;
            Ok(found_answer(&found, epoch_ms()))
        })
        .await
    }

    async fn read(&self, arguments: JsonObject) -> Result<String, String> {
        let asked: ReadArguments = read_arguments(ARTIFACT_READ, arguments)?;
        let section = match asked.section {
            None | Some(Value::Null) => None,
            Some(Value::String(section)) => Some(section).filter(|text| !text.trim().is_empty()),
            Some(Value::Number(number)) => Some(number.to_string()),
            Some(_) => return Err("section is a section's number or its title.".to_owned()),
        };
        self.ask_world(move |world| {
            let reading = world.book()?.read(&ReadAsk {
                id: asked.id.trim(),
                version: asked.version,
                section: section.as_deref(),
                source: asked.source,
            })?;
            Ok(read_answer(&reading))
        })
        .await
    }

    async fn publish(&self, session: u64, arguments: JsonObject) -> Result<String, String> {
        let asked: PublishArguments = read_arguments(ARTIFACT_PUBLISH, arguments)?;
        if asked.from.is_some() && asked.id.is_none() {
            return Err("from goes with the id of the artifact it is a version of.".to_owned());
        }
        let opens = self.opens.load(Ordering::SeqCst) && self.relay.has_window();
        let (made, is_public, window) = self
            .ask_world(move |world| {
                let (folder, by) = world.session(session)?;
                let path = path_from(asked.path.trim(), &folder);
                let unread = world.unread(session, &folder)?;
                let publish = Publish {
                    path: &path,
                    title: asked.title.as_deref(),
                    summary: asked.summary.as_deref(),
                    id: asked
                        .id
                        .as_deref()
                        .map(str::trim)
                        .filter(|id| !id.is_empty()),
                    from: asked.from,
                    by,
                };
                let book = world.book()?;
                let made = book.publish(&publish, &|path, real| unread.refuses(path, real))?;
                let is_public = book.is_public(&made.id);
                if path.starts_with(folder.join(FLOTI_FOLDER)) {
                    // The page is published whether or not git could be told.
                    let _ = hide_floti_folder(&folder);
                }
                let window = opens.then(|| world.opens_as(session).ok()).flatten();
                Ok((made, is_public, window))
            })
            .await?;
        if let Some(caller) = window {
            self.open(caller, &made);
        }
        let mut said = publish_answer(&made);
        if is_public {
            said.push_str("\nIt has a public link: anyone who has it sees this version now.");
        }
        Ok(said)
    }

    /// Opens the artifact `made` beside `caller`'s session, in the background:
    /// it is published whatever becomes of that.
    fn open(&self, caller: DesktopCaller, made: &Published) {
        let open = DesktopOpen::Artifact {
            id: made.id.clone(),
            version: made.version,
        };
        let Ok(arguments) = to_payload(&open) else {
            return;
        };
        let relay = Arc::clone(&self.relay);
        tokio::spawn(async move {
            let _ = relay.call(&caller, DESKTOP_OPEN, arguments).await;
        });
    }

    async fn delete(&self, session: u64, arguments: JsonObject) -> Result<String, String> {
        let IdArguments { id } = read_arguments(ARTIFACT_DELETE, arguments)?;
        self.ask_world(move |world| {
            let title = world.delete(session, id.trim())?;
            Ok(format!("Deleted {title}. The user sees a toast with Undo."))
        })
        .await
    }

    async fn edit(&self, session: u64, arguments: JsonObject) -> Result<String, String> {
        let IdArguments { id } = read_arguments(ARTIFACT_EDIT, arguments)?;
        self.ask_world(move |world| {
            let (folder, _) = world.session(session)?;
            let id = id.trim();
            if !world.may_write(
                session,
                &folder.join(FLOTI_FOLDER).join("artifacts").join(id),
            ) {
                return Err(
                    "This session's mode or rules do not let it write files, so no copy was made."
                        .to_owned(),
                );
            }
            let copy = world.book()?.edit_copy(id, &folder)?;
            // The copy is there whether or not git could be told.
            let _ = hide_floti_folder(&folder);
            Ok(format!("{}, version {}", copy.path.display(), copy.version))
        })
        .await
    }
}

impl ToolFamily for ArtifactTools {
    fn name(&self) -> &str {
        &TABLE.name
    }

    fn route(&self) -> &str {
        &TABLE.path
    }

    fn instructions(&self) -> &str {
        &TABLE.instructions
    }

    fn is_on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    fn tools(&self) -> Vec<Tool> {
        TABLE
            .tools
            .iter()
            .map(|spec| {
                let tool = Tool::new(
                    spec.name.clone(),
                    spec.description.clone(),
                    spec.input_schema.clone(),
                );
                if spec.read_only {
                    tool.with_annotations(ToolAnnotations::new().read_only(true))
                } else {
                    tool
                }
            })
            .collect()
    }

    /// Every tool is allowed at launch, each named on its own: a publish
    /// changes only what Floti keeps, where every version stays, and takes
    /// nothing a rule denies reading; an edit writes only its own folder in
    /// the session's, and not where the mode or a rule forbids it; a deletion
    /// stands only once the user is shown its Undo.
    fn allowed_tools(&self) -> Vec<String> {
        [
            ARTIFACT_FIND,
            ARTIFACT_READ,
            ARTIFACT_PUBLISH,
            ARTIFACT_EDIT,
            ARTIFACT_DELETE,
        ]
        .map(str::to_owned)
        .to_vec()
    }

    fn call<'a>(&'a self, caller: Caller, name: &'a str, arguments: JsonObject) -> ToolFuture<'a> {
        Box::pin(async move {
            let session = caller
                .session
                .and_then(|session| u64::try_from(session.0).ok())
                .ok_or_else(|| NO_SESSION_YET.to_owned());
            let answer = match (name, session) {
                (ARTIFACT_FIND, _) => self.find(arguments).await,
                (ARTIFACT_READ, _) => self.read(arguments).await,
                (ARTIFACT_PUBLISH, Ok(session)) => self.publish(session, arguments).await,
                (ARTIFACT_EDIT, Ok(session)) => self.edit(session, arguments).await,
                (ARTIFACT_DELETE, Ok(session)) => self.delete(session, arguments).await,
                (ARTIFACT_PUBLISH | ARTIFACT_EDIT | ARTIFACT_DELETE, Err(why)) => Err(why),
                (other, _) => Err(format!("{} has no tool named {other}.", TABLE.name)),
            };
            match answer {
                Ok(said) => CallToolResult::success(vec![ContentBlock::text(said)]),
                Err(why) => CallToolResult::error(vec![ContentBlock::text(why)]),
            }
        })
    }
}

/// `arguments` as `tool` takes them, or the sentence saying what is wrong.
fn read_arguments<T: DeserializeOwned>(tool: &str, arguments: JsonObject) -> Result<T, String> {
    serde_json::from_value(Value::Object(arguments)).map_err(|err| format!("{tool}: {err}."))
}

/// `artifact_find`'s answer: one line an artifact.
fn found_answer(found: &[Found], now: u64) -> String {
    if found.is_empty() {
        return "No artifact found.".to_owned();
    }
    let lines: Vec<String> = found
        .iter()
        .map(|each| {
            let summary = match each.summary.as_str() {
                "" => String::new(),
                summary => format!(": {summary}"),
            };
            format!(
                "{} {}{summary} (v{}, {})",
                each.id,
                each.title,
                each.version,
                age(&each.updated_at, now)
            )
        })
        .collect();
    lines.join("\n")
}

/// How long before `now` the instant `at` was, in its largest unit.
fn age(at: &str, now: u64) -> String {
    let minutes = parse_instant(at).map_or(0, |at| now.saturating_sub(at) / 60_000);
    match minutes {
        0 => "now".to_owned(),
        1..60 => format!("{minutes}m ago"),
        60..1440 => format!("{}h ago", minutes / 60),
        _ => format!("{}d ago", minutes / 1440),
    }
}

/// `artifact_read`'s answer. A section and a part of the source are the page's
/// own words: the agent has the title and version from before.
fn read_answer(reading: &Reading) -> String {
    let version = if reading.version == reading.newest {
        format!("v{}", reading.version)
    } else {
        format!("v{}, newest is v{}", reading.version, reading.newest)
    };
    match &reading.read {
        Read::Whole(text) => format!("{} ({version})\n\n{text}", reading.title),
        Read::Outline(sections) => {
            let summary = match reading.summary.as_str() {
                "" => String::new(),
                summary => format!("{summary}\n"),
            };
            format!(
                "{} ({version})\n{summary}\nSections, to read by number:\n{}",
                reading.title,
                outline(sections)
            )
        }
        Read::Section { text, under } if under.is_empty() => text.clone(),
        Read::Section { text, under } => {
            format!(
                "{text}\n\nMore in it, to read by number:\n{}",
                outline(under)
            )
        }
        Read::Source { path, text, next } => {
            let next = next.map_or_else(String::new, |next| {
                format!("\n\n[More of it: source {next}]")
            });
            format!("{path} ({version})\n\n{text}{next}")
        }
    }
}

/// `sections`, one a line. Where there are too many the deepest are left out:
/// the section over one lists it, or holds its text.
fn outline(sections: &[SectionLine]) -> String {
    let within = |depth: u8| sections.iter().filter(|line| line.depth <= depth).count();
    let top = sections.iter().map(|line| line.depth).min().unwrap_or(1);
    let deepest = (top..=u8::MAX)
        .take_while(|&depth| depth == top || within(depth) <= OUTLINE_MAX)
        .last()
        .unwrap_or(top);
    let shown: Vec<String> = sections
        .iter()
        .filter(|line| line.depth <= deepest)
        .take(OUTLINE_MAX)
        .map(|line| {
            let indent = "  ".repeat(usize::from(line.depth - top));
            format!(
                "{indent}{}. {} ({})",
                line.number,
                line.title,
                size(line.bytes)
            )
        })
        .collect();
    let left = sections.len() - shown.len();
    let more = if left == 0 {
        String::new()
    } else {
        format!("\n{left} more are not listed.")
    };
    shown.join("\n") + &more
}

fn size(bytes: usize) -> String {
    if bytes < 1000 {
        format!("{bytes} B")
    } else {
        format!("{} KB", bytes.div_ceil(1000))
    }
}

/// `artifact_publish`'s answer: what was made, and a line for each kind of
/// thing wrong with it.
fn publish_answer(made: &Published) -> String {
    let Problems {
        missing,
        outside,
        blocked,
    } = &made.problems;
    let mut lines = vec![published(&made.id, made.version)];
    for (what, wrong) in [
        ("Missing", missing),
        ("From outside, so not loaded", outside),
        ("Blocked", blocked),
    ] {
        if wrong.is_empty() {
            continue;
        }
        let named = wrong
            .iter()
            .take(PROBLEMS_MAX)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        let more = match wrong.len().saturating_sub(PROBLEMS_MAX) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        lines.push(format!("{what}: {named}{more}"));
    }
    lines.join("\n")
}

/// The world the host answers from. It holds what is the host's weakly, so it
/// keeps nothing of the host's alive: the host's sessions hold the agent
/// tools, and the artifacts read the folders the sessions run in.
pub(crate) struct HostArtifactWorld {
    pub hosted: Weak<Hosted>,
    pub book: Weak<ArtifactBook>,
    pub desktop: Arc<dyn DesktopWorld>,
}

impl HostArtifactWorld {
    fn hosted(&self) -> Result<Arc<Hosted>, String> {
        self.hosted.upgrade().ok_or_else(|| STOPPING.to_owned())
    }
}

impl ArtifactWorld for HostArtifactWorld {
    fn book(&self) -> Result<Arc<ArtifactBook>, String> {
        self.book.upgrade().ok_or_else(|| STOPPING.to_owned())
    }

    fn session(&self, id: u64) -> Result<(PathBuf, Maker), String> {
        let hosted = self.hosted()?;
        let record = session_id(id)
            .and_then(|id| hosted.record(id).ok())
            .ok_or(NO_RECORD)?;
        let by = Maker {
            session: Some(id),
            // A name the user gave wins over the agent's own title, and what
            // agents read holds none made from a prompt.
            title: record
                .label
                .filter(|label| !label.trim().is_empty())
                .or(record.title)
                .or_else(|| hosted.name_for_agents(id)),
            backend: record.backend,
        };
        Ok((PathBuf::from(record.cwd), by))
    }

    fn opens_as(&self, id: u64) -> Result<DesktopCaller, String> {
        caller_for(self.desktop.as_ref(), id)
    }

    fn may_write(&self, id: u64, path: &Path) -> bool {
        self.hosted()
            .is_ok_and(|hosted| session_may_write(&hosted, id, path))
    }

    fn delete(&self, id: u64, artifact: &str) -> Result<String, String> {
        let (hosted, book) = (self.hosted()?, self.book()?);
        let me = session_id(id).ok_or(NO_RECORD)?;
        hosted.has_window()?;
        let title = book.delete_held(artifact)?;
        let did = AgentDid::ArtifactDeleted {
            artifact: artifact.to_owned(),
            title: title.clone(),
        };
        if let Err(why) = hosted.show_user(me, &did) {
            book.restore(artifact)?;
            return Err(why);
        }
        Ok(title)
    }

    fn unread(&self, id: u64, folder: &Path) -> Result<Unread, String> {
        let hosted = self.hosted()?;
        let session = session_id(id).and_then(|id| hosted.sessions().get(id));
        let launch = session.as_ref().and_then(|session| session.launch_folder());
        let rules = match Rules::read(launch) {
            Rules::Read(rules) => Some(rules),
            Rules::Unreadable { .. } if launch.is_some_and(|at| at.join(RULES_FILE).exists()) => {
                return Err(
                    "This session's rules could not be read, so nothing was published.".to_owned(),
                );
            }
            // A launch whose agent has no hook writes none.
            Rules::Unreadable { .. } => None,
        };
        Ok(Unread::new(rules, folder))
    }
}

/// Whether session `id`'s mode and rules let it write `path`, asked about or
/// not. Blocking: it reads the session's launch folder.
pub(super) fn session_may_write(hosted: &Hosted, id: u64, path: &Path) -> bool {
    let Some(id) = session_id(id) else {
        return false;
    };
    let session = hosted.sessions().get(id);
    let folder = session.as_ref().and_then(|session| session.launch_folder());
    let now = folder.and_then(read_status).and_then(|status| status.mode);
    let launched = || hosted.record(id).ok()?.permission_mode;
    writes(Rules::read(folder), now, launched, path)
}

/// Whether a session with `rules` may write `path`, running `now` in the mode
/// its agent last said, or else in the one its rules name, or else in the one
/// it was `launched` in.
fn writes(
    rules: Rules,
    now: Option<PermissionMode>,
    launched: impl FnOnce() -> Option<PermissionMode>,
    path: &Path,
) -> bool {
    match rules {
        Rules::Read(mut rules) => {
            rules.mode = now.unwrap_or(rules.mode);
            let path = path.display().to_string();
            rules.decide(&Action::Write { path }) != Decision::Deny
        }
        Rules::Unreadable { mode } => !matches!(
            now.or(mode).or_else(launched),
            Some(PermissionMode::Plan | PermissionMode::DontAsk)
        ),
    }
}

#[cfg(test)]
mod tests;
