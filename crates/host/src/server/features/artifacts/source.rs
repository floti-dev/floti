//! What a publish takes from the disk: whether Floti may take it at all, and
//! a copy of its files, hashed as they are copied.
//!
//! A page is one file with the files it loads, followed through its style
//! sheets, or a whole folder with an `index.html`. Nothing is taken from
//! outside the page's folder, through a link or by its spelling, nor from an
//! agent's, GitHub's or Floti's own folders, nor what the session's rules keep
//! it from reading ([`Refuses`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use floti_protocol::channels::artifacts::{ARTIFACT_FILES_MAX, ArtifactFileEntry};

use super::page::{self, Leads, Page};
use super::shipped;
use crate::agent_config::normalize;
use crate::plugins::loader::{Inside, resolve_inside};
use crate::sha256::hex_digest;
use crate::workspace::content::guard::segments_below;
use crate::workspace::files::paths::real_path;
use crate::workspace::reading::Readable;
use crate::workspace::render::render_page;

/// The most bytes one version has.
const BYTES_MAX: u64 = 64 * 1024 * 1024;

/// The page of a folder that is published whole.
const FOLDER_ENTRY: &str = "index.html";

/// The style a page made from Markdown has beside the base style: its code's
/// colours, which are written on each word for both themes.
const MARKDOWN_STYLE: &str = "\
.shiki, .shiki span { color: var(--shiki-light); }\
.md-table-scroll { overflow-x: auto; }\
@media (prefers-color-scheme: dark) { .shiki, .shiki span { color: var(--shiki-dark); } }";

/// Why the publishing session may not read a file, by its path as spelled and
/// as resolved, or `None` when it may.
pub type Refuses<'a> = dyn Fn(&Path, &Path) -> Option<String> + 'a;

type Protected = Box<dyn Fn() -> Vec<PathBuf> + Send + Sync>;

/// What decides whether a path may be published.
pub struct Reach {
    reading: Arc<Readable>,
    protected: Protected,
}

/// The paths nothing at or under is published, as spelled and as resolved.
struct Kept(Vec<(PathBuf, PathBuf)>);

impl Kept {
    fn holds(&self, path: &Path, real: &Path) -> bool {
        self.0.iter().any(|(spelled, resolved)| {
            segments_below(spelled, path).is_some() || segments_below(resolved, real).is_some()
        })
    }
}

impl Reach {
    /// Pages anywhere `reading` opens files, but at or under none of the paths
    /// `protected` answers: configs, credentials and Floti's own data.
    pub fn new(
        reading: Arc<Readable>,
        protected: impl Fn() -> Vec<PathBuf> + Send + Sync + 'static,
    ) -> Self {
        Self {
            reading,
            protected: Box::new(protected),
        }
    }

    /// The page at `path`, or why it is not one Floti publishes.
    fn open(&self, path: &Path, refuses: &Refuses<'_>) -> Result<Opened, String> {
        if !path.is_absolute() {
            return Err(format!("{} is not a full path.", path.display()));
        }
        let path = self.reading.allowed(path)?;
        let kept = Kept(
            (self.protected)()
                .into_iter()
                .map(|kept| (normalize(&kept), real_path(&kept)))
                .collect(),
        );
        let real = std::fs::canonicalize(&path)
            .map_err(|err| format!("{} could not be read: {err}", path.display()))?;
        if kept.holds(&path, &real) {
            return Err(never_published(&path));
        }
        if let Some(why) = refuses(&path, &real) {
            return Err(why);
        }
        if real.is_dir() {
            if !real.join(FOLDER_ENTRY).is_file() {
                return Err(format!("{} has no {FOLDER_ENTRY}.", path.display()));
            }
            return Ok(Opened {
                root: real,
                folder: path,
                entry: FOLDER_ENTRY.to_owned(),
                kind: Kind::Folder,
                kept,
            });
        }
        let kind = match path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("html" | "htm") => Kind::Html,
            Some("md" | "markdown") => Kind::Markdown,
            _ => {
                return Err(format!(
                    "{} is not an .html or .md file, nor a folder with an {FOLDER_ENTRY}.",
                    path.display()
                ));
            }
        };
        // The page's folder is the one its path names: a link to the file
        // elsewhere leads out of it.
        let (Some(folder), Some(entry)) = (path.parent(), path.file_name()) else {
            return Err(format!("{} is not a file.", path.display()));
        };
        let entry = entry
            .to_str()
            .ok_or_else(|| format!("{} has a name that is not text.", path.display()))?;
        let root = std::fs::canonicalize(folder)
            .map_err(|err| format!("{} could not be read: {err}", folder.display()))?;
        Ok(Opened {
            root,
            folder: folder.to_path_buf(),
            entry: entry.to_owned(),
            kind,
            kept,
        })
    }
}

fn never_published(path: &Path) -> String {
    format!(
        "{} belongs to an agent's, GitHub's or Floti's own config, sign-in or data, which Floti never publishes.",
        path.display()
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Html,
    Markdown,
    Folder,
}

/// A page Floti may publish.
struct Opened {
    /// Its folder, resolved.
    root: PathBuf,
    /// Its folder, as the publish spelled it.
    folder: PathBuf,
    entry: String,
    kind: Kind,
    kept: Kept,
}

/// What is wrong with a page as it was published. It is kept all the same.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Problems {
    /// What it loads or links to and the version does not have, by the
    /// address the page writes.
    pub missing: Vec<String>,
    /// What it loads from outside this computer, which no viewer lets it.
    pub outside: Vec<String>,
    /// What it does that no viewer lets it, each as a sentence.
    pub blocked: Vec<String>,
}

/// A version's files, copied, and what they say.
#[derive(Debug)]
pub struct Taken {
    /// The file a viewer opens.
    pub entry: String,
    /// The file it was written as.
    pub source: String,
    pub markdown: bool,
    /// In the order of their paths.
    pub files: Vec<ArtifactFileEntry>,
    pub page: Page,
    pub problems: Problems,
}

/// Copies the page at `path` into the folder `into`, which is empty. A file
/// `refuses` gives a reason for is not left out: the page is refused.
///
/// # Errors
///
/// Why it is not published, as one sentence.
pub fn take(
    reach: &Reach,
    path: &Path,
    refuses: &Refuses<'_>,
    into: &Path,
) -> Result<Taken, String> {
    let opened = reach.open(path, refuses)?;
    let mut taking = Taking {
        opened: &opened,
        reading: &reach.reading,
        refuses,
        into,
        files: BTreeMap::new(),
        bytes: 0,
        named: Vec::new(),
        blocked: BTreeSet::new(),
    };
    let source = opened.entry.clone();
    let markdown = opened.kind == Kind::Markdown;
    let (entry, page) = if markdown {
        taking.markdown()?
    } else {
        let content = taking.entry()?;
        let page = page::read(&String::from_utf8_lossy(&content));
        (source.clone(), page)
    };
    taking.name(&entry, &page);
    if opened.kind == Kind::Folder {
        taking.folder("", &mut vec![opened.root.clone()], &mut 0)?;
    } else {
        taking.follow()?;
    }
    let problems = taking.finish(&entry)?;
    Ok(Taken {
        entry,
        source,
        markdown,
        files: taking.files.into_values().collect(),
        page,
        problems,
    })
}

/// An address a file of the page writes.
struct Named {
    /// The file, by its path.
    by: String,
    address: String,
    /// Loaded with the page, rather than linked to.
    loads: bool,
}

struct Taking<'a> {
    opened: &'a Opened,
    reading: &'a Readable,
    refuses: &'a Refuses<'a>,
    into: &'a Path,
    files: BTreeMap<String, ArtifactFileEntry>,
    bytes: u64,
    named: Vec<Named>,
    blocked: BTreeSet<&'static str>,
}

impl Taking<'_> {
    /// Copies the page itself.
    fn entry(&mut self) -> Result<Vec<u8>, String> {
        let entry = &self.opened.entry;
        self.copy(entry)?.ok_or_else(|| {
            format!("{entry} is not there, or is a hidden file, which Floti does not publish.")
        })
    }

    /// The Markdown and the page made of it, by the page's name.
    fn markdown(&mut self) -> Result<(String, Page), String> {
        let source = &self.opened.entry;
        let content = self.entry()?;
        let rendered = render_page(&String::from_utf8_lossy(&content));
        let said = |wanted: &str| {
            rendered
                .frontmatter
                .fields
                .iter()
                .find(|field| field.key.eq_ignore_ascii_case(wanted))
                .and_then(|field| page::line(&field.value))
        };
        let title = said("title")
            .or_else(|| {
                let first = rendered.headings.iter().find(|heading| heading.depth == 1);
                first.and_then(|heading| page::line(&heading.text))
            })
            .unwrap_or_else(|| stem(source).to_owned());
        let html = as_page(&title, &rendered.html);
        let mut page = page::read(&html);
        page.description = said("description").or_else(|| said("summary"));
        // A file of the page's that has the name keeps it.
        let mut name = format!("{}.html", stem(source));
        if self.opened.root.join(&name).exists() {
            name = format!("{source}.html");
        }
        self.write(&name, html.as_bytes())?;
        Ok((name, page))
    }

    fn name(&mut self, by: &str, page: &Page) {
        let named = |address: &String, loads| Named {
            by: by.to_owned(),
            address: address.clone(),
            loads,
        };
        self.named
            .extend(page.loads.iter().map(|address| named(address, true)));
        self.named
            .extend(page.links.iter().map(|address| named(address, false)));
        self.blocked.extend(page.blocked.iter().copied());
    }

    /// Reads what a file just copied names.
    fn read(&mut self, rel: &str, content: &[u8]) {
        let ext = rel.rsplit('.').next().unwrap_or_default();
        match ext.to_ascii_lowercase().as_str() {
            "html" | "htm" => {
                let page = page::read(&String::from_utf8_lossy(content));
                self.name(rel, &page);
            }
            "css" => {
                let loads = page::css_loads(&String::from_utf8_lossy(content));
                self.named.extend(loads.into_iter().map(|address| Named {
                    by: rel.to_owned(),
                    address,
                    loads: true,
                }));
            }
            "js" => self
                .blocked
                .extend(page::script_asks(&String::from_utf8_lossy(content))),
            _ => {}
        }
    }

    /// Takes every file loaded by one taken before it.
    fn follow(&mut self) -> Result<(), String> {
        let mut queue: VecDeque<String> = VecDeque::new();
        let mut seen = 0;
        loop {
            for named in &self.named[seen..] {
                if named.loads
                    && let Leads::To(rel) = page::leads(&named.by, &named.address)
                {
                    queue.push_back(rel);
                }
            }
            seen = self.named.len();
            let Some(rel) = queue.pop_front() else {
                return Ok(());
            };
            if self.files.contains_key(&rel) || shipped(&rel).is_some() || hidden(&rel) {
                continue;
            }
            if let Some(content) = self.copy(&rel)? {
                self.read(&rel, &content);
            }
        }
    }

    /// Takes every file under the folder at `rel`, whose real folder is the
    /// last of `within`.
    fn folder(
        &mut self,
        rel: &str,
        within: &mut Vec<PathBuf>,
        folders: &mut usize,
    ) -> Result<(), String> {
        let dir = under(&self.opened.root, rel);
        *folders += 1;
        if *folders > ARTIFACT_FILES_MAX {
            return Err(format!(
                "The page is in more than {ARTIFACT_FILES_MAX} folders."
            ));
        }
        if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
            return Err(format!(
                "{} holds a .git. Publish a page's own folder, not a repository.",
                if rel.is_empty() { "The folder" } else { rel }
            ));
        }
        let unread = |err: std::io::Error| format!("{} could not be read: {err}", dir.display());
        let mut names: Vec<String> = Vec::new();
        for entry in std::fs::read_dir(&dir).map_err(unread)? {
            // A page asks for a file by text, so one whose name is not text
            // is one no page can ask for.
            if let Ok(name) = entry.map_err(unread)?.file_name().into_string() {
                names.push(name);
            }
        }
        names.sort();
        for name in names {
            if hidden(&name) || name == "node_modules" {
                continue;
            }
            let below = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            if shipped(&below).is_some() || self.files.contains_key(&below) {
                continue;
            }
            let Ok(real) = std::fs::canonicalize(under(&self.opened.root, &below)) else {
                continue;
            };
            let is_folder = real.is_dir();
            if is_folder && !real.starts_with(&self.opened.root) {
                return Err(leads_out(&below));
            }
            if self.below_root(&real, |part| hidden(part) || part == "node_modules") {
                continue;
            }
            if is_folder {
                // A link back to a folder it is in would be walked for ever.
                if !within.contains(&real) {
                    within.push(real);
                    let walked = self.folder(&below, within, folders);
                    within.pop();
                    walked?;
                }
            } else if let Some(content) = self.copy(&below)? {
                self.read(&below, &content);
            }
        }
        Ok(())
    }

    /// Whether any part of what a path resolves to, below the page's folder,
    /// is `one`. A link or a Windows short name (`GIT~1`) can lead to a hidden
    /// file under another name.
    fn below_root(&self, real: &Path, one: impl Fn(&str) -> bool) -> bool {
        real.strip_prefix(&self.opened.root)
            .is_ok_and(|below| below.iter().any(|part| one(&part.to_string_lossy())))
    }

    /// Copies the file at `rel` and answers its content, or `None` when it is
    /// not there or is hidden.
    fn copy(&mut self, rel: &str) -> Result<Option<Vec<u8>>, String> {
        let real = match resolve_inside(&self.opened.root, rel) {
            Inside::File(real) => real,
            Inside::Outside => return Err(leads_out(rel)),
            Inside::Missing => return Ok(None),
        };
        if self.opened.kept.holds(&real, &real) {
            return Err(never_published(&under(&self.opened.folder, rel)));
        }
        if self.below_root(&real, hidden) {
            return Ok(None);
        }
        if let Some(why) = (self.refuses)(&under(&self.opened.folder, rel), &real) {
            return Err(why);
        }
        let left = BYTES_MAX - self.bytes;
        let mut content = Vec::new();
        self.reading
            .open(&real)?
            .and_then(|file| file.take(left + 1).read_to_end(&mut content))
            .map_err(|err| format!("{rel} could not be read: {err}"))?;
        self.write(rel, &content)?;
        Ok(Some(content))
    }

    fn write(&mut self, rel: &str, content: &[u8]) -> Result<(), String> {
        if self.files.len() == ARTIFACT_FILES_MAX {
            return Err(format!(
                "The page has more than {ARTIFACT_FILES_MAX} files."
            ));
        }
        self.bytes += content.len() as u64;
        if self.bytes > BYTES_MAX {
            return Err(format!(
                "The page's files are over {} MB together.",
                BYTES_MAX / (1024 * 1024)
            ));
        }
        let to = under(self.into, rel);
        to.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&to, content))
            .map_err(|err| format!("Floti could not keep {rel}: {err}"))?;
        self.files.insert(
            rel.to_owned(),
            ArtifactFileEntry {
                path: rel.to_owned(),
                bytes: content.len() as u64,
                sha256: hex_digest(content),
            },
        );
        Ok(())
    }

    /// Puts in the files of the host's own the page names, and says what is
    /// wrong with it.
    fn finish(&mut self, entry: &str) -> Result<Problems, String> {
        let mut problems = Problems::default();
        let mut missing = BTreeSet::new();
        let mut outside = BTreeSet::new();
        for named in std::mem::take(&mut self.named) {
            let told = if named.by == entry {
                named.address.clone()
            } else {
                format!("{} (in {})", named.address, named.by)
            };
            match page::leads(&named.by, &named.address) {
                Leads::To(rel) => {
                    if self.files.contains_key(&rel) {
                        continue;
                    }
                    match shipped(&rel) {
                        Some(content) => self.write(&rel, content.as_bytes())?,
                        None => {
                            missing.insert(told);
                        }
                    }
                }
                Leads::Out => {
                    missing.insert(told);
                }
                Leads::Outside if named.loads => {
                    outside.insert(told);
                }
                Leads::Outside | Leads::Nowhere => {}
            }
        }
        problems.missing.extend(missing);
        problems.outside.extend(outside);
        problems
            .blocked
            .extend(self.blocked.iter().map(|what| (*what).to_owned()));
        Ok(problems)
    }
}

fn leads_out(rel: &str) -> String {
    format!("{rel} leads out of the page's folder. Copy what it links to into the folder.")
}

/// `rel`, a path in a version, under `folder`.
pub fn under(folder: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .filter(|part| !part.is_empty())
        .fold(folder.to_path_buf(), |path, part| path.join(part))
}

/// Whether a part of `rel` starts with a dot, which no page takes: `.env`,
/// `.git`.
fn hidden(rel: &str) -> bool {
    rel.split('/').any(|part| part.starts_with('.'))
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The whole page a Markdown's `body` makes.
fn as_page(title: &str, body: &str) -> String {
    // The headings' anchors, which the renderer marks for a client to place.
    let mut body = body.to_owned();
    for depth in 1..=6 {
        body = body.replace(
            &format!("<h{depth} data-heading=\""),
            &format!("<h{depth} id=\""),
        );
    }
    let title = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    // The cleaning lets this one element of the page's through.
    let chart = if body.contains("<floti-chart") {
        format!("<script src=\"{}\" defer></script>\n", super::CHART_JS)
    } else {
        String::new()
    };
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<link rel=\"stylesheet\" href=\"{}\">\n\
         <style>{MARKDOWN_STYLE}</style>\n{chart}</head>\n<body>\n<main>\n{body}\n</main>\n</body>\n</html>\n",
        super::PAGE_CSS
    )
}
