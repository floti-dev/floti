//! `floti update [--channel <name>]`: replaces the running floti with its
//! channel's newest release, has this computer's host start it in its
//! place, and updates the desktop app where it is installed and older, once
//! the app has quit. The host runs the same update in the background, for
//! floti alone ([`background`]).
//!
//! 1. It removes what an earlier update or install left beside the running
//!    floti: copies put aside (`floti.old-<pid>-<n>.exe`), where nothing
//!    runs them any more (`Standalone::remove_asides`), and downloads
//!    (`.floti-<version>.<pid>[.exe]`) and what it left beside the desktop
//!    app (`.Floti.app.floti-old-<pid>` and the like), where the process that
//!    left it is known to have ended.
//! 2. It downloads `https://floti.dev/update.json` and its signature
//!    `update.json.minisig`, and checks the signature with the key built
//!    into the binary and its trusted comment, `floti update.json`
//!    ([`signature`]). The channel is the one `--channel` names, which is
//!    then remembered ([`channel`]), or the one remembered, `stable` at
//!    first. A channel the manifest does not have is an error naming it.
//! 3. It decides what to replace. floti, when the channel's version is newer
//!    than this one's; a version this floti cannot read its own version as
//!    stops the update, so an older or equal version is never installed. A
//!    floti that is part of the desktop app's install is never replaced on
//!    its own: the app's installer brings its own, and it says so. The app,
//!    when it is installed and its own version is older than the channel's
//!    or cannot be told, so an app behind an up-to-date floti is still
//!    updated. It asks nothing: installing either ends no session. With
//!    nothing to replace, it says floti is up to date and changes nothing.
//! 4. It downloads this computer's floti beside the running one, under a
//!    name of its own, and the app's release file into `update` in the data
//!    folder, each checked against its signature and its SHA-256
//!    ([`release_file`]).
//! 5. Only when everything has passed does it replace anything: floti
//!    first ([`Standalone::replace`], as `floti install-self` puts it in
//!    place). Then, once no process of the app is left, the app
//!    ([`Installs::install_desktop`]). While the app runs it says it is
//!    waiting for it to quit, and looks again every second; it asks this
//!    computer's host to follow it ([`WithDesktop::follow_in_host`]), as the
//!    host does not know of an update run in a terminal, and the app hears
//!    that from the host and quits, its sessions running on.
//! 6. The host is asked to start the new floti in its place
//!    ([`HostStopReason::Relaunch`]): it lets go of its session keeper, so
//!    every session and plain terminal runs on, and the new host takes them
//!    back. That is once the app is replaced, so the app that quits still
//!    has its host, and before the next step, whose `floti setup` waits for
//!    the host to welcome it: a host still on the old floti refuses a newer
//!    protocol's hello.
//! 7. Where the app's own installer does not, it runs `floti install-self`
//!    from the new app's floti ([`Installs::carried_floti`]), so the Node
//!    beside floti is the new app's.
//! 8. An app that quit for it is opened again ([`Installs::opener`]),
//!    replaced or, when that failed, as it was, with the display and
//!    session-bus variables it ran with ([`Installs::display_env`]).
//!
//! An app that quit for it is updated in view where the OS's install takes a
//! while ([`Installs::updates_in_view`]): a small window stands in for the
//! app from then on, and the installer opens the app itself, so nothing here
//! does. The host is then asked as soon as the app has quit, and the new app
//! finds it on the new floti.
//!
//! Any failed check stops the update with one line on standard error that
//! names the file and what failed, and nothing is replaced; what was
//! downloaded is removed. Progress goes to standard output, one line a step.
//! Exit status 0 when floti is up to date or updated, 1 otherwise.
//!
//! One update runs at a time on a computer: each takes the run file in the
//! data folder first and refuses while another holds it ([`run_file`]),
//! and says each step there too, marked while it waits for the app, so a
//! host can follow an update it did not start. How it ended is kept beside.
//!
//! `floti update --floti-only` replaces floti alone and leaves the desktop
//! app as it is, as the host's background update does. It is what another
//! computer's desktop runs over the login to update this computer's floti:
//! it never waits for an app, and an app here is offered its own update by
//! this computer's host. With it, a floti already up to date exits
//! [`UP_TO_DATE_EXIT`] rather than 0, so whoever ran it can tell nothing was
//! replaced.
//!
//! `floti update --from-desktop` is what the desktop's Update runs, through
//! its host (`update:install`), which follows it from its start and so is
//! not asked to.
//!
//! `floti update --desktop-to-floti` is what a host runs for a desktop it
//! refused as too old for its protocol: `--from-desktop` for the app alone,
//! brought to this floti's own release, whatever the channel says. The
//! release is read as `floti add desktop` reads it: the desktop file listed
//! in the release's signed desktop SHA-256 list, under the project's
//! releases ([`release_file::releases_url`]), not `update.json`. So the app
//! ends on the version of the host it has to reach, also while the channel
//! names an older or a newer one.
//!
//! `floti update --preview` goes to the newest preview with this computer's
//! files ([`preview`]), and `floti update --preview <version>` to that one,
//! never to a version equal to or older than this floti's. The files are the
//! ones the release's two signed SHA-256 lists give, floti's and the desktop
//! app's. It is for this once: the remembered channel is neither read nor
//! changed.
//!
//! Before any of it, on Windows, it deletes the logon task "Floti host" an
//! earlier floti registered, and its XML
//! ([`leftovers_line`](crate::platform::startup::register::leftovers_line)),
//! saying so in one line, as `floti setup` does: an update that replaces
//! floti alone never runs setup. The host that task started runs on until it
//! restarts. One that could not be deleted is a warning and stops nothing.
//!
//! What is checked and replaced is the per-OS concern
//! [`platform::installs`](crate::platform::installs).
//!
//! [`HostStopReason::Relaunch`]: floti_protocol::channels::host::HostStopReason::Relaunch

pub mod background;
pub mod channel;
pub mod manifest;
pub mod network;
pub mod preview;
pub mod release_file;
pub mod run_file;
pub mod signature;
pub mod versions;

#[cfg(test)]
pub(crate) mod fakes;
#[cfg(test)]
mod tests;

use std::io::Write;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::Duration;

use floti_protocol::Knowable;
use jiff::Timestamp;
use minisign_verify::PublicKey;
use url::Url;

use crate::add;
use crate::platform::folders::{self, UserEnv};
use crate::platform::installs::{self, Desktop, Installs};
use crate::platform::launcher::{self, ProgramLauncher};
use crate::platform::links::{self, remove_tree};
use crate::platform::process_table::{self, ProcessTable};
use crate::platform::process_tree::{self, ProcessTree};
use crate::platform::standalone::{self, Standalone};
use crate::version::{FLOTI_VERSION, cpu_name, os_name};
use manifest::{FileEntry, Release};
use network::{FetchError, Network, get_whole};
use preview::Preview;
use release_file::{ReleaseFolder, fetch_refusal, fetch_signature};
use run_file::RunLock;
use signature::{MANIFEST_COMMENT, check_whole};
use versions::Version;

/// Where the manifest is.
pub const MANIFEST_URL: &str = "https://floti.dev/update.json";

/// The manifest's file name, as its signature and errors name it.
const MANIFEST_FILE: &str = "update.json";

/// The folder in the data folder a desktop download is kept in until it is
/// installed.
pub const STAGING_FOLDER: &str = "update";

/// How often a running desktop app is looked for again.
pub const APP_POLL: Duration = Duration::from_secs(1);

const MANIFEST_LIMIT: u64 = 1024 * 1024;

/// Where a preview is said to come from, as a channel's name is.
const PREVIEW: &str = "preview";

/// What went wrong, as a fact. `floti update` adds what that means for the
/// update ([`failure_line`]).
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("could not download {file} from {url}: {reason}.")]
    Network {
        file: String,
        url: String,
        reason: String,
    },
    #[error("{file} has no signature ({file}.minisig is not there).")]
    MissingSignature { file: String },
    #[error("{file} does not match its signature.")]
    BadSignature { file: String },
    #[error("{file} is not signed with the key built into floti.")]
    WrongKey { file: String },
    #[error("the signature of {file} is for \"{found}\", not \"{wanted}\".")]
    WrongComment {
        file: String,
        found: String,
        wanted: String,
    },
    #[error("{file} does not match its published SHA-256.")]
    WrongSha256 { file: String },
    #[error("the download of {file} stopped before its end ({reason}).")]
    CutOff { file: String, reason: String },
    #[error("{0}")]
    Manifest(String),
    #[error("update.json has no channel \"{channel}\"; it has {}.", known.join(", "))]
    NoChannel { channel: String, known: Vec<String> },
    #[error("floti {version} on {channel} has no build for {target}.")]
    NoBuild {
        channel: String,
        version: String,
        target: String,
    },
    #[error(
        "this floti's own version, \"{version}\", is not a version, so floti cannot tell which release is newer."
    )]
    RunningVersion { version: String },
    #[error(
        "GitHub takes no more requests from this network for now. Try again in an hour, or name the preview."
    )]
    RateLimited,
    #[error("there is no preview {version}.")]
    NoPreview { version: String },
    #[error("{version} is not a preview.")]
    NotPreview { version: String },
    #[error("{reason}.")]
    Disk { reason: String },
    #[error("Floti is being updated or restarted already{}", by_process(*pid))]
    AlreadyRunning { pid: Option<u32> },
    #[error("floti could not be replaced: {reason}")]
    Replace { reason: String },
    /// floti was replaced; the app was not.
    #[error("floti is updated to {version}, but {app} is not: {reason}")]
    Desktop {
        version: String,
        app: String,
        reason: String,
    },
    /// Only the app was to be updated, and it was not.
    #[error("{app} could not be updated to {version}: {reason}")]
    DesktopAlone {
        version: String,
        app: String,
        reason: String,
    },
}

/// The line `floti update` prints for `err`: the fact, then that nothing
/// was updated, unless floti already was.
pub fn failure_line(err: &UpdateError) -> String {
    let line = err.to_string();
    match err {
        UpdateError::Desktop { .. } => line,
        _ => nothing_updated(&line),
    }
}

/// `line` as a sentence, then "Nothing was updated."
fn nothing_updated(line: &str) -> String {
    let stop = if line.ends_with('.') { "" } else { "." };
    format!("{line}{stop} Nothing was updated.")
}

/// How an update ended well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The channel has nothing newer than this floti and the app.
    UpToDate { channel: String, newest: String },
    /// floti was replaced when `floti` is true, and the desktop app when
    /// `desktop` names it.
    Updated {
        version: String,
        floti: bool,
        desktop: Option<String>,
    },
    /// The manifest is not there (404): no release has been published yet.
    /// Not a failure.
    NothingPublished,
    /// The channel has floti `version`, newer than this one, and it was not
    /// put in place alone: the desktop app `app` on this computer is older,
    /// and a host on the new floti could refuse it. Only an update that
    /// holds for the desktop ([`Updater::hold_for_desktop`]) ends this way.
    HeldForDesktop { version: String, app: String },
}

/// What an update says when the manifest is not there.
pub const NOTHING_PUBLISHED_LINE: &str = "No release has been published yet.";

/// How asking this computer's host to start the new floti in its place went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRelaunch {
    /// No host runs here, so there was nothing to ask.
    NoHost,
    /// The host let go of its sessions and is starting the new floti.
    Relaunched,
    /// The host could not be asked, with why.
    Failed(String),
}

/// Asks this computer's host to start the floti now in its place.
pub type RelaunchHost<'a> = &'a dyn Fn() -> HostRelaunch;

/// Opens the desktop app with display and session-bus variables, or says
/// why it could not.
pub type OpenDesktop<'a> = &'a dyn Fn(&Desktop, &[(String, String)]) -> Result<(), String>;

/// Asks this computer's host to follow the update running, so an open
/// desktop app hears it and quits, or says why it could not.
pub type FollowInHost<'a> = &'a dyn Fn() -> Result<(), String>;

/// What an update that updates the desktop app too does for it.
pub struct WithDesktop<'a> {
    /// Opens the desktop app again, with the display and session-bus
    /// variables it ran with, or says why it could not.
    pub open: OpenDesktop<'a>,
    /// Asks this computer's host to follow this update once it waits for the
    /// app; `None` where the host started it, and so follows it already.
    pub follow_in_host: Option<FollowInHost<'a>>,
}

/// `floti update --floti-only`'s status when floti is up to date on its
/// channel: nothing was replaced and no host relaunched.
pub const UP_TO_DATE_EXIT: u8 = 4;

/// The first line an update says, in the run file, before anything else.
pub const STARTING_LINE: &str = "Starting floti update.";

/// The last line of an update that ended well.
pub const FINISHED_LINE: &str = "floti update has finished.";

/// What `floti update` was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// The channel `--channel` chose, or `None` for the remembered one.
    pub channel: Option<String>,
    /// Whether the desktop's Update started it (`--from-desktop`).
    pub from_desktop: bool,
    /// Whether it replaces floti alone, leaving the desktop app
    /// (`--floti-only`).
    pub floti_only: bool,
    /// Whether it brings the desktop app alone to this floti's own release,
    /// as from the desktop (`--desktop-to-floti`).
    pub desktop_to_floti: bool,
    /// The preview it goes to, once, whatever the channel (`--preview`).
    pub preview: Option<Preview>,
}

/// Where an update's release comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A channel's newest, from `update.json`: the one `--channel` chose, or
    /// with `None` the remembered one.
    Channel(Option<String>),
    /// This floti's own version's, read from [`Updater::releases`] as
    /// `floti add desktop` reads it: the app alone is brought to it.
    Running,
    /// A preview, read from [`Updater::releases`].
    Preview(Preview),
}

/// What one update runs with: every piece of the machine it touches, so a
/// test can hand it fakes.
pub struct Updater<'a> {
    /// The version running now.
    pub running_version: &'a str,
    /// This computer, as release files name it: `windows-x64`.
    pub target: String,
    pub manifest_url: Url,
    /// Where each release's files are, under `v<version>/`: what a release is
    /// read from that does not come from a channel.
    pub releases: Url,
    /// Where the releases are listed, for the newest preview.
    pub release_list: Url,
    /// Where the release comes from.
    pub source: Source,
    pub key: &'a PublicKey,
    pub network: &'a dyn Network,
    pub installs: &'a dyn Installs,
    /// Where floti installed on its own is, and how a file there is put in
    /// place.
    pub standalone: &'a dyn Standalone,
    /// Runs `<floti> install-self` and answers what it printed, or its
    /// failure line.
    pub install_self: &'a dyn Fn(&Path) -> Result<String, String>,
    pub processes: &'a dyn ProcessTable,
    /// Whether a process is alive, for what earlier updates left.
    pub is_alive: &'a dyn Fn(u32) -> Knowable<bool>,
    /// Asks this computer's host to start the new floti in its place once
    /// floti is replaced; `None` where the host itself is updating, which
    /// relaunches itself after.
    pub relaunch_host: Option<RelaunchHost<'a>>,
    /// Set where the desktop app is updated too. The host's background
    /// update and `--floti-only` leave it.
    pub with_desktop: Option<WithDesktop<'a>>,
    /// Whether floti is left as it is while the desktop app installed on
    /// this computer is older than the release, or its version cannot be
    /// told: the host's background update, which never replaces the app,
    /// would otherwise relaunch the host on a protocol that app may not
    /// speak, and the app could then neither reach its host nor update.
    /// The desktop's Update replaces both together.
    pub hold_for_desktop: bool,
    /// Waits, between looks at a running app.
    pub pause: &'a dyn Fn(Duration),
    /// The user, for where the desktop app is.
    pub env: UserEnv,
    /// The floti being replaced.
    pub running_binary: PathBuf,
    /// Floti's data folder: the remembered channel, and the staging folder.
    pub data: PathBuf,
    /// Where progress lines go.
    pub out: &'a mut dyn Write,
    /// The run file while the update runs: `None` where an updater is made.
    held: Option<RunLock>,
}

impl Updater<'_> {
    /// Runs the update, holding the run file throughout, and keeps how it
    /// ended. Refused, changing nothing, while another update runs.
    pub fn run(&mut self) -> Result<Outcome, UpdateError> {
        self.held = Some(RunLock::take(
            &self.data,
            std::process::id(),
            STARTING_LINE,
            self.is_alive,
        )?);
        let outcome = self.run_held();
        if let Some(mut held) = self.held.take() {
            let line = outcome.as_ref().err().map(failure_line);
            held.end(
                Timestamp::now(),
                line.as_deref().map_or(Ok(FINISHED_LINE), Err),
            );
        }
        outcome
    }

    fn run_held(&mut self) -> Result<Outcome, UpdateError> {
        self.sweep_leftovers();
        let running =
            Version::parse(self.running_version).ok_or_else(|| UpdateError::RunningVersion {
                version: self.running_version.to_owned(),
            })?;
        let release = match self.source.clone() {
            Source::Channel(chosen) => self.channel_release(chosen)?,
            Source::Running => ControlFlow::Continue(self.running_release(&running)?),
            Source::Preview(wanted) => self.preview_release(wanted, &running)?,
        };
        let release = match release {
            ControlFlow::Continue(release) => release,
            ControlFlow::Break(outcome) => return Ok(outcome),
        };
        let channel = release.channel.clone();
        let version = release.version().clone();

        let installed = self
            .installs
            .desktop(&self.env)
            .filter(|_| self.with_desktop.is_some());
        let bundled_in = installed
            .clone()
            .filter(|app| self.installs.bundles(app, &self.running_binary));
        if let Some(app) = &bundled_in {
            self.say_bundled(app);
        }
        let floti = if bundled_in.is_none() && version > running {
            Some(release.floti.clone().ok_or_else(|| UpdateError::NoBuild {
                channel: channel.clone(),
                version: version.to_string(),
                target: self.target.clone(),
            })?)
        } else {
            None
        };
        if floti.is_some()
            && self.hold_for_desktop
            && let Some(app) = self.older_desktop(&version)
        {
            self.say(&format!(
                "floti {version} was not installed: {app} on this computer is older and could not reach a host running it. Update in Floti desktop replaces both."
            ));
            return Ok(Outcome::HeldForDesktop {
                version: version.to_string(),
                app,
            });
        }
        let desktop = self.desktop_step(installed, &release);
        if floti.is_none() && desktop.is_none() {
            self.say(&match &self.source {
                Source::Preview(Preview::Newest) => {
                    format!("floti {version} is already the newest preview.")
                }
                Source::Preview(Preview::Named(_)) => {
                    format!("floti {version} is already installed.")
                }
                Source::Channel(_) | Source::Running => format!(
                    "floti {} is up to date on {channel} (its newest is {version}).",
                    self.running_version
                ),
            });
            return Ok(Outcome::UpToDate {
                channel,
                newest: version.to_string(),
            });
        }

        let staging = self.data.join(STAGING_FOLDER);
        clear(&staging).map_err(|reason| UpdateError::Disk { reason })?;
        let new_binary = floti.as_ref().map(|_| self.beside_running(&version));
        let checked = self.download_all(
            &release,
            floti.as_ref().zip(new_binary.as_deref()),
            desktop.as_ref().map(|(_, entry)| entry),
            &staging,
        );
        let discard = |new_binary: &Option<PathBuf>| {
            if let Some(path) = new_binary {
                let _ = std::fs::remove_file(path);
            }
            let _ = clear(&staging);
        };
        if let Err(err) = checked {
            discard(&new_binary);
            return Err(err);
        }

        if let Some(new) = &new_binary {
            if let Err(err) = self.standalone.replace(&self.running_binary, new) {
                discard(&new_binary);
                return Err(UpdateError::Replace {
                    reason: err.to_string(),
                });
            }
            self.say(&format!(
                "floti is updated from {} to {version}.",
                self.running_version
            ));
        }

        // The host follows this to its end and has the app quit for it: it is
        // asked to start the new floti once the app is replaced, and before
        // the app's floti runs install-self, whose setup waits for the host to
        // welcome it: one still on the old floti refuses a newer protocol's
        // hello. Then the app that quit for it opens again.
        // An app updated in view is opened by its installer, so there the host
        // is asked as soon as the app has quit.
        let mut relaunch_after_app = new_binary.is_some();
        let updated_desktop = match desktop {
            Some((app, entry)) => {
                let mut waited = None;
                let mut in_view = false;
                let mut result = self.wait_for_quit(&app, &mut waited);
                if result.is_ok() {
                    in_view = waited.is_some() && self.installs.updates_in_view(&self.env);
                    let downloaded = staging.join(&entry.file);
                    let installed = if in_view {
                        // Said also so that the run file no longer has the app
                        // quit, which the new one would.
                        self.say(&format!("Installing {} {version}.", app.name));
                        if std::mem::take(&mut relaunch_after_app) {
                            self.relaunch_host(&version);
                        }
                        self.installs.update_in_view(&app, &downloaded)
                    } else {
                        self.installs.install_desktop(&app, &downloaded)
                    };
                    result = installed.map_err(|err| err.to_string());
                }
                let result = result.map_err(|reason| {
                    let (version, app) = (version.to_string(), app.name.to_owned());
                    if new_binary.is_some() {
                        UpdateError::Desktop {
                            version,
                            app,
                            reason,
                        }
                    } else {
                        UpdateError::DesktopAlone {
                            version,
                            app,
                            reason,
                        }
                    }
                });
                if result.is_ok() {
                    self.say(&format!("{} is updated to {version}.", app.name));
                }
                let opened = in_view && result.is_ok();
                let _ = clear(&staging);
                if relaunch_after_app {
                    self.relaunch_host(&version);
                }
                // Brought to this floti's own release, the app carries the
                // floti in place already, and its start places it anyway:
                // nothing here runs setup, which re-registers the host.
                if result.is_ok() && self.source != Source::Running {
                    self.carried_install_self(&app);
                }
                if let Some(display) = waited.filter(|_| !opened) {
                    self.open_desktop(&app, &display);
                }
                result?;
                Some(app.name.to_owned())
            }
            None => {
                let _ = clear(&staging);
                if relaunch_after_app {
                    self.relaunch_host(&version);
                }
                None
            }
        };
        Ok(Outcome::Updated {
            version: version.to_string(),
            floti: new_binary.is_some(),
            desktop: updated_desktop,
        })
    }

    fn say(&mut self, line: &str) {
        self.report(line, false);
    }

    /// Says `line`, and keeps it in the run file, marked as waiting for the
    /// app when `waiting_for_app`.
    fn report(&mut self, line: &str, waiting_for_app: bool) {
        let _ = writeln!(self.out, "{line}");
        let _ = self.out.flush();
        if let Some(held) = &mut self.held {
            held.step(line, waiting_for_app);
        }
    }

    /// Opens `app` again with the variables `display`, and says how that
    /// went.
    fn open_desktop(&mut self, app: &Desktop, display: &[(String, String)]) {
        let Some(open) = self.with_desktop.as_ref().map(|with| with.open) else {
            return;
        };
        match open(app, display) {
            Ok(()) => self.say(&format!("Opening {} again.", app.name)),
            Err(why) => self.say(&format!(
                "{} could not be opened again ({why}); open it yourself.",
                app.name
            )),
        }
    }

    /// Says that this floti is `app`'s, and where floti installed on its
    /// own is, when it is there.
    fn say_bundled(&mut self, app: &Desktop) {
        let mut line = format!(
            "This floti is part of {} ({}), so it is updated with {}, never on its own.",
            app.name,
            app.path.display(),
            app.name
        );
        if let Some(standalone) = self
            .standalone
            .binary(&self.env)
            .filter(|path| path.is_file() && *path != self.running_binary)
        {
            line.push_str(&format!(
                " floti installed on its own is {0}; `{0} update` updates it.",
                standalone.display()
            ));
        }
        self.say(&line);
    }

    /// Removes what an earlier update left beside the running floti and
    /// beside the desktop app, where the process that left it has ended.
    /// Nothing it cannot remove stops this update.
    fn sweep_leftovers(&self) {
        self.sweep_beside_binary();
        self.sweep_beside_desktop();
    }

    /// Whether the process `pid` is known to have ended.
    fn ended(&self, pid: u32) -> bool {
        matches!((self.is_alive)(pid), Knowable::Known(false))
    }

    /// The copies put aside and the downloads left beside floti.
    fn sweep_beside_binary(&self) {
        self.standalone.remove_asides(&self.running_binary);
        let Some(folder) = self.running_binary.parent() else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        let extension = self.extension();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid) = name
                .to_str()
                .and_then(|name| leftover_pid(name, &extension))
            else {
                continue;
            };
            if self.ended(pid) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// The new and old copies of the app an install ended before removing
    /// ([`installs::leftovers`]): an unpacked `.app` or a written AppImage
    /// on macOS and Linux. A copy is a folder on macOS, removed without
    /// walking into a link.
    fn sweep_beside_desktop(&self) {
        let Some(app) = self.installs.desktop_target(&self.env) else {
            return;
        };
        for (path, pid) in installs::leftovers(&app) {
            if self.ended(pid) {
                let _ = remove_tree(&links::Native, &path);
            }
        }
    }

    /// The running binary's extension with its dot, or nothing.
    fn extension(&self) -> String {
        self.running_binary
            .extension()
            .map(|extension| format!(".{}", extension.to_string_lossy()))
            .unwrap_or_default()
    }

    /// The installed app and its release file, when the app is older than
    /// the release or its version cannot be told, and the release has one
    /// for this computer.
    fn desktop_step(
        &mut self,
        installed: Option<Desktop>,
        release: &Release,
    ) -> Option<(Desktop, FileEntry)> {
        let app = installed?;
        let current = self
            .installs
            .desktop_version(&app)
            .and_then(|version| Version::parse(&version));
        if current.is_some_and(|current| current >= *release.version()) {
            return None;
        }
        match &release.desktop {
            Some(entry) => Some((app, entry.clone())),
            None => {
                self.say(&format!(
                    "floti {} has no {} for {}.",
                    release.version(),
                    app.name,
                    self.target
                ));
                None
            }
        }
    }

    /// The desktop app installed on this computer, named with its version
    /// where it can be told, when that version is older than `version` or
    /// cannot be told.
    fn older_desktop(&self, version: &Version) -> Option<String> {
        let app = self.installs.desktop(&self.env)?;
        match self.installs.desktop_version(&app) {
            Some(told) => Version::parse(&told)
                .is_none_or(|current| current < *version)
                .then(|| format!("{} {told}", app.name)),
            None => Some(app.name.to_owned()),
        }
    }

    /// Asks this computer's host, where one runs, to start floti `version`
    /// in its place, and says how that went. Nothing it answers stops the
    /// update: floti is already replaced.
    fn relaunch_host(&mut self, version: &Version) {
        let Some(relaunch) = self.relaunch_host else {
            return;
        };
        match relaunch() {
            HostRelaunch::NoHost => {}
            HostRelaunch::Relaunched => self.say(&format!(
                "This computer's host is starting floti {version}."
            )),
            HostRelaunch::Failed(why) => self.say(&format!(
                "This computer's host was not restarted ({why}); it runs floti {} until it next starts.",
                self.running_version
            )),
        }
    }

    /// The manifest, its signature checked.
    /// `None` when it is not there (404): nothing has been published yet.
    fn manifest(&self) -> Result<Option<Vec<u8>>, UpdateError> {
        let bytes = match get_whole(self.network, &self.manifest_url, MANIFEST_LIMIT) {
            Ok(bytes) => bytes,
            Err(FetchError::NotFound) => return Ok(None),
            Err(other) => return Err(fetch_refusal(MANIFEST_FILE, &self.manifest_url, other)),
        };
        let signature = fetch_signature(self.network, MANIFEST_FILE, &self.manifest_url)?;
        check_whole(
            self.key,
            &bytes,
            &signature,
            MANIFEST_FILE,
            MANIFEST_COMMENT,
        )?;
        Ok(Some(bytes))
    }

    /// Where the new floti is written: beside the running one, under a
    /// name of this run's own, with the running one's extension.
    fn beside_running(&self, version: &Version) -> PathBuf {
        self.running_binary.with_file_name(format!(
            ".floti-{version}.{}{}",
            std::process::id(),
            self.extension()
        ))
    }

    fn download_all(
        &mut self,
        release: &Release,
        floti: Option<(&FileEntry, &Path)>,
        desktop: Option<&FileEntry>,
        staging: &Path,
    ) -> Result<(), UpdateError> {
        if let Some((entry, path)) = floti {
            self.say(&format!(
                "Downloading floti {} from {}.",
                release.version(),
                release.channel
            ));
            release.folder.fetch(self.network, self.key, entry, path)?;
        }
        if let Some(entry) = desktop {
            std::fs::create_dir_all(staging).map_err(|err| UpdateError::Disk {
                reason: format!("could not make {}: {err}", staging.display()),
            })?;
            self.say(&format!("Downloading {}.", entry.file));
            release
                .folder
                .fetch(self.network, self.key, entry, &staging.join(&entry.file))?;
        }
        Ok(())
    }

    /// Waits until `app` has quit. `waited` is set once it has found the app
    /// running and waited for it, to the display and session-bus variables the
    /// app ran with.
    fn wait_for_quit(
        &mut self,
        app: &Desktop,
        waited: &mut Option<Vec<(String, String)>>,
    ) -> Result<(), String> {
        let mut stays = false;
        loop {
            let rows = self
                .processes
                .processes()
                .map_err(|err| format!("floti could not tell whether it is running ({err})"))?;
            let Some(running) = rows
                .iter()
                .find(|row| self.installs.is_desktop_process(app, row))
            else {
                return Ok(());
            };
            if waited.is_none() {
                self.report(&format!("Waiting for {} to quit.", app.name), true);
                *waited = Some(self.installs.display_env(running.pid));
                // Only now, with the run file saying so: the host reads it.
                let follow = self
                    .with_desktop
                    .as_ref()
                    .and_then(|with| with.follow_in_host);
                if let Some(Err(why)) = follow.map(|follow| follow()) {
                    self.report(
                        &format!(
                            "{} could not be asked to quit ({why}); quit it yourself.",
                            app.name
                        ),
                        true,
                    );
                }
            }
            if !stays && self.held.as_ref().is_some_and(RunLock::app_stays) {
                stays = true;
                self.report(
                    &format!(
                        "{0} has text that is not saved, so it stays open. Save it and quit {0} to finish the update.",
                        app.name
                    ),
                    true,
                );
            }
            (self.pause)(APP_POLL);
        }
    }

    /// Runs `floti install-self` from the floti the just installed `app`
    /// carries, where its installer does not, and says what it printed, or
    /// why it did not take: the app is updated, and its own start puts its
    /// floti in place.
    fn carried_install_self(&mut self, app: &Desktop) {
        if let Some(carried) = self
            .installs
            .carried_floti(app)
            .filter(|carried| carried.is_file())
        {
            match (self.install_self)(&carried) {
                Ok(printed) => {
                    for line in printed.lines().filter(|line| !line.trim().is_empty()) {
                        self.say(line.trim());
                    }
                }
                // The app is updated; its own start puts its floti in place.
                Err(line) => self.say(&format!(
                    "{} could not put its floti and Node in place now ({line}).",
                    app.name
                )),
            }
        }
    }

    /// The newest release of the channel `chosen`, which is then remembered,
    /// or of the remembered one; the update's end when nothing is published.
    fn channel_release(
        &mut self,
        chosen: Option<String>,
    ) -> Result<ControlFlow<Outcome, Release>, UpdateError> {
        let channel = chosen
            .clone()
            .unwrap_or_else(|| channel::remembered(&self.data));
        let Some(manifest) = self.manifest()? else {
            self.say(NOTHING_PUBLISHED_LINE);
            return Ok(ControlFlow::Break(Outcome::NothingPublished));
        };
        let release = manifest::release(&manifest, &channel, &self.target)?;
        if chosen.is_some() {
            channel::remember(&self.data, &channel)?;
        }
        Ok(ControlFlow::Continue(release))
    }

    /// The release of the preview `wanted`, with its floti and its desktop
    /// app; the update's end when there is none, or it is older than
    /// `running`.
    fn preview_release(
        &mut self,
        wanted: Preview,
        running: &Version,
    ) -> Result<ControlFlow<Outcome, Release>, UpdateError> {
        let named = matches!(wanted, Preview::Named(_));
        let version = match wanted {
            Preview::Named(version) if !version.is_pre_release() => {
                return Err(UpdateError::NotPreview {
                    version: version.to_string(),
                });
            }
            Preview::Named(version) => version,
            Preview::Newest => {
                match preview::newest(self.network, &self.release_list, &self.target)? {
                    Some(version) => version,
                    None => {
                        self.say(&format!("There is no preview for {} yet.", self.target));
                        return Ok(ControlFlow::Break(Outcome::NothingPublished));
                    }
                }
            }
        };
        if version < *running {
            self.say(&if named {
                format!(
                    "floti {} is newer than {version}, and floti never goes back to an older version.",
                    self.running_version
                )
            } else {
                format!(
                    "floti {} is newer than the newest preview, {version}.",
                    self.running_version
                )
            });
            return Ok(ControlFlow::Break(Outcome::UpToDate {
                channel: PREVIEW.to_owned(),
                newest: version.to_string(),
            }));
        }
        let folder = self.folder_of(&version)?;
        let floti = self
            .listed(
                &folder,
                &preview::floti_sums_name(&version),
                &preview::floti_file(&version, &self.target),
            )
            .map_err(|err| match err {
                // Every release has this list, so a version without one has
                // no release.
                UpdateError::MissingSignature { .. } if named => UpdateError::NoPreview {
                    version: version.to_string(),
                },
                other => other,
            })?;
        let desktop = self.listed_desktop(&folder)?;
        Ok(ControlFlow::Continue(Release {
            channel: PREVIEW.to_owned(),
            folder,
            floti: Some(floti),
            desktop,
        }))
    }

    /// The release of floti `version` itself, under [`Self::releases`]: its
    /// desktop file for this computer, and no floti.
    fn running_release(&self, version: &Version) -> Result<Release, UpdateError> {
        let folder = self.folder_of(version)?;
        let desktop = self.listed_desktop(&folder)?;
        Ok(Release {
            channel: format!("floti {version}'s own release"),
            folder,
            floti: None,
            desktop,
        })
    }

    /// The folder of `version`'s release under [`Self::releases`].
    fn folder_of(&self, version: &Version) -> Result<ReleaseFolder, UpdateError> {
        ReleaseFolder::of_version(&self.releases, version.clone()).ok_or_else(|| {
            UpdateError::Network {
                file: format!("floti {version}'s release"),
                url: self.releases.to_string(),
                reason: "it is not an https folder".into(),
            }
        })
    }

    /// The desktop file for this computer in the release `folder` holds, as
    /// its signed desktop SHA-256 list gives it; `None` where there is no
    /// desktop app for this kind of computer.
    fn listed_desktop(&self, folder: &ReleaseFolder) -> Result<Option<FileEntry>, UpdateError> {
        let version = folder.version();
        add::desktop_file(version, &self.target)
            .map(|file| self.listed(folder, &add::desktop_sums_name(version), &file))
            .transpose()
    }

    /// `file` with the SHA-256 the signed list `list` in `folder` gives it.
    fn listed(
        &self,
        folder: &ReleaseFolder,
        list: &str,
        file: &str,
    ) -> Result<FileEntry, UpdateError> {
        let bytes = folder.fetch_whole(self.network, self.key, list, add::SUMS_LIMIT)?;
        let sha256 = add::listed_sha256(&String::from_utf8_lossy(&bytes), file)
            .ok_or_else(|| UpdateError::Manifest(format!("{list} does not list {file}.")))?;
        FileEntry::checked(file, &sha256)
    }
}

/// The process id in `name` when it is a download an update leaves beside
/// the running binary: `.floti-<version>.<pid><extension>`. Copies put
/// aside are [`Standalone::remove_asides`]'s.
pub(crate) fn leftover_pid(name: &str, extension: &str) -> Option<u32> {
    let base = name.strip_suffix(extension)?;
    let (version, pid) = base.strip_prefix(".floti-")?.rsplit_once('.')?;
    Version::parse(version)?;
    pid.parse().ok()
}

/// Removes the staging folder and everything in it, never walking into a
/// link.
fn clear(staging: &Path) -> Result<(), String> {
    remove_tree(&links::Native, staging).map_err(|err| err.to_string())
}

/// What follows `update`: `--channel <name>`, and `--from-desktop` or
/// `--floti-only`, each at most once, in any order, or nothing.
/// `--from-desktop` updates the app, so the two never go together.
/// `--desktop-to-floti` goes alone, and so does `--preview`, with or without
/// a version: neither follows a channel.
pub fn parse(args: &[String]) -> Option<Options> {
    if let [flag, version @ ..] = args
        && flag == "--preview"
    {
        let preview = match version {
            [] => Preview::Newest,
            [version] => Preview::Named(Version::parse(version)?),
            _ => return None,
        };
        return Some(Options {
            preview: Some(preview),
            ..Options::default()
        });
    }
    if let [flag] = args
        && flag == "--desktop-to-floti"
    {
        return Some(Options {
            desktop_to_floti: true,
            ..Options::default()
        });
    }
    let mut options = Options::default();
    let mut rest = args;
    loop {
        match rest {
            [] => return Some(options),
            [flag, name, tail @ ..]
                if flag == "--channel"
                    && options.channel.is_none()
                    && channel::valid_name(name) =>
            {
                options.channel = Some(name.clone());
                rest = tail;
            }
            [flag, tail @ ..]
                if flag == "--from-desktop" && !options.from_desktop && !options.floti_only =>
            {
                options.from_desktop = true;
                rest = tail;
            }
            [flag, tail @ ..]
                if flag == "--floti-only" && !options.floti_only && !options.from_desktop =>
            {
                options.floti_only = true;
                rest = tail;
            }
            _ => return None,
        }
    }
}

/// `floti update`: the exit status. `relaunch_host` asks this computer's
/// host to start the new floti in its place, and `follow_in_host` asks it to
/// follow an update it did not start. A line that cannot be written,
/// to a terminal gone or an output nobody reads, is let go.
pub fn run(
    options: Options,
    relaunch_host: RelaunchHost<'_>,
    follow_in_host: FollowInHost<'_>,
) -> u8 {
    // SAFETY: `main` calls this before it starts any thread.
    unsafe { crate::session::leave_session() };
    let floti_only = options.floti_only;
    exit_status(
        run_native(options, relaunch_host, follow_in_host),
        floti_only,
    )
}

/// Names the process a run is, where it is known.
pub(crate) fn by_process(pid: Option<u32>) -> String {
    pid.map_or_else(String::new, |pid| format!(" (process {pid})"))
}

/// The status an update that ended with `ended` exits with: 0 when it went
/// well, [`UP_TO_DATE_EXIT`] for `--floti-only` with nothing to replace, and
/// 1, with its line on standard error, when it failed.
fn exit_status(ended: Result<Outcome, String>, floti_only: bool) -> u8 {
    match ended {
        Ok(Outcome::UpToDate { .. }) if floti_only => UP_TO_DATE_EXIT,
        Ok(_) => 0,
        Err(line) => {
            let _ = writeln!(std::io::stderr(), "floti update: {line}");
            1
        }
    }
}

/// Opens the installed `app` as this OS does, alone, with the variables
/// `display` over this process's: it outlives this process and whatever
/// started it.
pub fn open_native(app: &Desktop, display: &[(String, String)]) -> Result<(), String> {
    let (program, args) = installs::Native.opener(app);
    let failed = |err: std::io::Error| format!("could not run {}: {err}", program.display());
    if display.is_empty() {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        return process_tree::Native
            .start_alone(&program, &args)
            .map(|_| ())
            .map_err(failed);
    }
    // Only where the app's display variables were read: the AppImage.
    let mut command = std::process::Command::new(&program);
    command
        .args(&args)
        .envs(display.iter().map(|(name, value)| (name, value)))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    process_tree::Native.prepare_lasting_root(&mut command);
    command.spawn().map(|_| ()).map_err(failed)
}

fn run_native(
    options: Options,
    relaunch_host: RelaunchHost<'_>,
    follow_in_host: FollowInHost<'_>,
) -> Result<Outcome, String> {
    let Options {
        channel,
        from_desktop,
        floti_only,
        desktop_to_floti,
        preview,
    } = options;
    let started_by_host = from_desktop || desktop_to_floti;
    let source = match preview {
        Some(preview) => Source::Preview(preview),
        None if desktop_to_floti => Source::Running,
        None => Source::Channel(channel),
    };
    let env = UserEnv::from_process();
    let folders = folders::resolve(&env).map_err(|err| nothing_updated(&err.to_string()))?;
    let running_binary = running_binary().map_err(|line| nothing_updated(&line))?;
    let mut stdout = std::io::stdout();
    if let Some(line) = native_leftovers_line(&running_binary, &folders.data) {
        let _ = writeln!(stdout, "{line}");
    }
    let network = network::Https::new().map_err(|line| nothing_updated(&line))?;
    let manifest_url = manifest_url(&folders.data);
    let key = signature::trusted_key(&folders.data);
    let pause = |wait: Duration| std::thread::sleep(wait);
    let is_alive = |pid: u32| process_tree::Native.is_alive(pid);
    let mut updater = Updater {
        running_version: FLOTI_VERSION,
        target: format!("{}-{}", os_name(), cpu_name()),
        releases: release_file::releases_url(&folders.data),
        release_list: preview::release_list_url(&folders.data),
        source,
        manifest_url,
        key: &key,
        network: &network,
        installs: &installs::Native,
        standalone: &standalone::Native,
        install_self: &run_install_self,
        processes: &process_table::Native,
        is_alive: &is_alive,
        relaunch_host: Some(relaunch_host),
        with_desktop: (!floti_only).then_some(WithDesktop {
            open: &open_native,
            follow_in_host: (!started_by_host).then_some(follow_in_host),
        }),
        hold_for_desktop: false,
        pause: &pause,
        env,
        running_binary,
        data: folders.data,
        out: &mut stdout,
        held: None,
    };
    updater.run().map_err(|err| failure_line(&err))
}

/// [`leftovers_line`](crate::platform::startup::register::leftovers_line)
/// on this computer, for `binary`, the floti running.
#[cfg(not(feature = "testkit"))]
fn native_leftovers_line(binary: &Path, data: &Path) -> Option<String> {
    use crate::platform::startup::{self, HostStartup, register};
    let start = startup::Native.host_start(binary).ok()?;
    register::leftovers_line(&register::NativeSystem, &start, data)
}

/// In a test build of floti, which the crate's tests run as a program, this
/// computer's Task Scheduler is never asked: the line is tested against a
/// fake one.
#[cfg(feature = "testkit")]
fn native_leftovers_line(_binary: &Path, _data: &Path) -> Option<String> {
    None
}

/// Runs `<floti> install-self`, from a desktop app just installed, and
/// answers what it printed, or the last line it wrote when it failed. With
/// no window: a host with no console runs updates too.
pub(crate) fn run_install_self(floti: &Path) -> Result<String, String> {
    let mut command = std::process::Command::new(floti);
    command.arg("install-self");
    launcher::Native.windowless(&mut command);
    let output = command
        .output()
        .map_err(|err| format!("could not run {} install-self: {err}", floti.display()))?;
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        return Ok(printed);
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let last = |text: &str| -> Option<String> {
        text.lines()
            .rfind(|line| !line.trim().is_empty())
            .map(|line| line.trim().to_owned())
    };
    Err(last(&said)
        .or_else(|| last(&printed))
        .unwrap_or_else(|| "install-self failed and wrote nothing".to_owned()))
}

/// The manifest's address: the built-in one, or, in a build with the
/// testkit only, the one the marker in the data folder `data` names.
pub fn manifest_url(data: &Path) -> Url {
    #[cfg(any(test, feature = "testkit"))]
    if let Some(url) =
        signature::test_marker(data, "manifest").and_then(|text| Url::parse(&text).ok())
    {
        return url;
    }
    let _ = data;
    Url::parse(MANIFEST_URL).expect("the manifest's address is a URL")
}

/// The floti running now, a link it was started through followed to the
/// file it names.
fn running_binary() -> Result<PathBuf, String> {
    let path =
        std::env::current_exe().map_err(|err| format!("floti cannot find its own file: {err}"))?;
    let is_link = std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink());
    if is_link {
        std::fs::canonicalize(&path).map_err(|err| format!("floti cannot find its own file: {err}"))
    } else {
        Ok(path)
    }
}
