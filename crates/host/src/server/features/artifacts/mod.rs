//! The pages agents made, which the host keeps (`artifacts:*`).
//!
//! An artifact is a page with its files, written as HTML or Markdown, that
//! stays with its versions when the session, the project's file or the agent
//! is gone. [`ArtifactBook`] keeps them: what it says of them in the host's
//! store and their files under the data folder. What agents and clients do
//! with them is thin over it.
//!
//! - [`source`]: what a publish may take from the disk, and the copy of it.
//! - [`page`]: a page read as text by section, and what it names.
//! - [`book`]: the artifacts and their versions.
//! - [`links`]: the links artifacts are shared by.
//! - [`serve`]: the pages those links open.
//!
//! Every version is shown as HTML, whatever it was written as, with the same
//! [`HEADERS`] wherever it is shown, so no viewer decides what a page may do.

mod book;
mod links;
mod page;
mod serve;
mod source;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_protocol::channel::Router;
use floti_protocol::channels::artifacts::{
    ArtifactPictureAnswer, ArtifactVersions, ArtifactsDelete, ArtifactsFile, ArtifactsFiles,
    ArtifactsList, ArtifactsPicture, ArtifactsVersions,
};

pub use book::{
    ArtifactBook, EditCopy, Found, Maker, Publish, Published, Read, ReadAsk, Reading, SectionLine,
};
pub(crate) use links::ArtifactLink;
pub(crate) use serve::{Door, open_door};
pub use source::{Problems, Reach};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::agent::AgentBackend;
use crate::agent_config::AgentConfigFolders;
use crate::platform::folders::{Folders, UserEnv};

/// What each file of a version is served with, sent with the version.
///
/// The policy gives a page its own files and inline script and style, on an
/// origin that is nobody's, with no network, form or frame. On that origin
/// its own files are another's, and a module script loads only from one that
/// says anybody may read it.
const HEADERS: &[(&str, &str)] = &[
    ("Content-Security-Policy", POLICY),
    ("Access-Control-Allow-Origin", "*"),
];

const POLICY: &str = "sandbox allow-scripts; default-src 'none'; \
script-src 'self' 'unsafe-inline'; \
style-src 'self' 'unsafe-inline'; \
img-src 'self' data: blob:; \
font-src 'self' data:; \
media-src 'self' data: blob:; \
connect-src 'none'; \
frame-src 'none'; \
object-src 'none'; \
form-action 'none'; \
base-uri 'none'";

/// The base style, by the path a page names it.
const PAGE_CSS: &str = "floti/page.css";

/// The chart element, by the path a page names it.
const CHART_JS: &str = "floti/chart.js";

/// The host's own file at `path` in every version that names it, written
/// into the version so it stays as it was published.
fn shipped(path: &str) -> Option<&'static str> {
    match path {
        PAGE_CSS => Some(include_str!("shipped/page.css")),
        CHART_JS => Some(include_str!("shipped/chart.js")),
        _ => None,
    }
}

/// What no page is published from: each agent's config and every credential,
/// GitHub's sign-in, and what Floti keeps for itself and the user.
fn protected(
    backends: &[Arc<dyn AgentBackend>],
    config: &AgentConfigFolders,
    folders: &Folders,
    env: &UserEnv,
) -> Vec<PathBuf> {
    config
        .paths()
        .map(Path::to_path_buf)
        .chain(
            backends
                .iter()
                .flat_map(|backend| backend.credential_paths()),
        )
        .chain([&folders.data, &folders.logs, &folders.config].map(PathBuf::clone))
        .chain(github_sign_ins(env))
        .collect()
}

/// Every place GitHub's CLI may keep its `hosts.yml` for the user `env`
/// describes, on any OS. Named here, and never opened.
fn github_sign_ins(env: &UserEnv) -> Vec<PathBuf> {
    let home = |below: &[&str]| {
        let home = env.home.clone()?;
        Some(below.iter().fold(home, |path, part| path.join(part)))
    };
    [
        env.absolute_var("GH_CONFIG_DIR"),
        env.absolute_var("XDG_CONFIG_HOME")
            .map(|config| config.join("gh")),
        env.absolute_var("APPDATA")
            .map(|config| config.join("GitHub CLI")),
        home(&["AppData", "Roaming", "GitHub CLI"]),
        home(&[".config", "gh"]),
    ]
    .into_iter()
    .flatten()
    .map(|folder| folder.join("hosts.yml"))
    .collect()
}

/// The feature: the book, told to every client.
pub(crate) struct Artifacts {
    book: Arc<ArtifactBook>,
    changes: Ordered,
}

impl Artifacts {
    /// Opens the book kept in `data` and serves it.
    pub fn new(context: &FeatureContext, data: &Path) -> crate::Result<Self> {
        let backends = context.hosted.backends().to_vec();
        let config = Arc::clone(&context.workspace.agent_config);
        let folders = context.workspace.folders.clone();
        let env = UserEnv {
            home: context.workspace.run.home.clone(),
            ..UserEnv::from_process()
        };
        let reach = Reach::new(Arc::clone(&context.workspace.roots), move || {
            protected(&backends, &config, &folders, &env)
        });
        let book = Arc::new(ArtifactBook::open(
            data,
            context.hosted.ledger().shared_store(),
            reach,
        )?);
        context
            .events
            .serve_state::<ArtifactsList, _>(&book.list()?)?;
        let events = Arc::clone(&context.events);
        book.on_change(move |list| {
            if let Err(err) = events.set_state::<ArtifactsList, _>(list) {
                log_line!("floti host: its artifacts could not be told: {err}");
            }
        });
        Ok(Self {
            book,
            changes: Ordered::default(),
        })
    }

    /// The book, for the tools agents reach it with.
    pub fn book(&self) -> &Arc<ArtifactBook> {
        &self.book
    }
}

impl Feature for Artifacts {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let book = || Arc::clone(&self.book);
        router
            .handle_blocking::<ArtifactsVersions, _>(move |request| {
                let book = book();
                move || {
                    book.versions(&request.artifact)
                        .map(|versions| ArtifactVersions { versions })
                }
            })
            .handle_blocking::<ArtifactsFiles, _>(move |request| {
                let book = book();
                move || book.files(&request.artifact, request.version)
            })
            .handle_blocking::<ArtifactsFile, _>(move |request| {
                let book = book();
                move || {
                    Ok(book.file(
                        &request.artifact,
                        request.version,
                        &request.path,
                        request.offset,
                    ))
                }
            })
            .handle_blocking::<ArtifactsPicture, _>(move |request| {
                let book = book();
                move || {
                    let picture = match request.draw {
                        Some(drawn) => {
                            book.draw(&request.artifact, request.version, drawn.as_slice())?;
                            None
                        }
                        None => book.picture(&request.artifact, request.version)?,
                    };
                    Ok(ArtifactPictureAnswer { picture })
                }
            })
            .handle_ordered::<ArtifactsDelete, _>(&self.changes, move |request| {
                let book = book();
                move || book.delete(&request.artifact)
            });
    }
}
