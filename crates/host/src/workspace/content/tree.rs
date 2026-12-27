//! The readable content of a scope, found rather than configured: the files
//! a scope's wikilinks resolve against and its search reads.
//!
//! `notes/`, `context/`, `.claude/skills/` and `docs/` are offered first
//! when they exist, empty or not. Every other top-level folder that holds
//! something readable is offered too, and the scope's own loose files. A
//! root that is offered lists every file inside it, binaries included.
//!
//! `repos/` is not walked: each repository under it is a scope of its own.
//! Links are never followed: an overlay's junction points into a real
//! repository, and one pointing at an ancestor would not end.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{DirEntry, Metadata};
use std::io::Read;
use std::path::Path;

use floti_protocol::channels::workspace::{
    ConfigFileContent, ContentFile, ContentFileKind, ContentRootKind, ContentScope, Millis,
};

use super::kinds::{content_extension, content_file_kind, counts_as_content};
use crate::agent_config::mtime_ms;
use crate::workspace::render::frontmatter::{
    frontmatter_string, frontmatter_tags, parse_note_frontmatter,
};

/// Deep enough for `docs/adr/2026/thing.md`, shallow enough to end.
const MAX_DEPTH: usize = 6;

/// A ceiling on the files a walk lists that are no notes, so a scope pointed
/// at something enormous still answers. A note is listed however many there
/// are: a link to it would be called broken.
const MAX_OTHER_FILES: usize = 5000;

/// Far enough into a file to pass its frontmatter and first heading.
const HEAD_BYTES: usize = 8192;

/// Folders the walk does not enter.
pub const CURATED_SKIPPED_DIRS: &[&str] = &[
    "repos",
    "node_modules",
    ".git",
    ".svn",
    ".hg",
    "out",
    "dist",
    "build",
    "coverage",
    "target",
    ".venv",
    "venv",
    "env",
    "__pycache__",
    ".next",
    ".nuxt",
    ".cache",
    ".turbo",
    ".vite",
    "bin",
    "obj",
    "vendor",
    "site-packages",
    ".pytest_cache",
    ".mypy_cache",
    ".idea",
    ".vs",
    ".vscode",
];

/// The roots named by rule, in this order.
const NAMED_ROOTS: [(&str, ContentRootKind, &str); 4] = [
    ("notes", ContentRootKind::Notes, "Notes"),
    ("context", ContentRootKind::Context, "Context"),
    (".claude/skills", ContentRootKind::Skills, "Skills"),
    ("docs", ContentRootKind::Docs, "Docs"),
];

/// Why a root is on the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootOffer {
    /// Offered by rule, whatever it holds.
    Named,
    /// Offered because a walk found something readable in it.
    Discovered,
}

/// A folder content was found under.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentRoot {
    pub kind: ContentRootKind,
    pub offer: RootOffer,
    /// Relative to the scope, forward-slashed; empty for the scope itself.
    pub rel_path: String,
    pub label: String,
    pub files: u32,
}

/// Every readable file in a scope, grouped by the root it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentTree {
    pub scope: ContentScope,
    pub roots: Vec<ContentRoot>,
    pub files: Vec<ContentFile>,
    /// The `name` in a note's frontmatter, by its path.
    pub names: HashMap<String, String>,
    /// Folders that could not be read; the rest of the tree stands.
    pub errors: Vec<String>,
}

fn is_skipped(name: &str) -> bool {
    CURATED_SKIPPED_DIRS.contains(&name.to_lowercase().as_str())
}

/// Orders names the way a person reads a list: ignoring case first.
pub(crate) fn name_order(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// The first bytes of a file, decoded leniently.
fn read_head(path: &Path) -> String {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(HEAD_BYTES as u64).read_to_end(&mut bytes));
    match read {
        Ok(_) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

/// The first ATX heading, a note's title when its frontmatter has none.
fn first_heading(body: &str) -> Option<String> {
    for line in body.split('\n').take(400) {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
        if !(1..=6).contains(&hashes) {
            continue;
        }
        let rest = &line[hashes..];
        if !rest.starts_with(|ch: char| ch.is_whitespace()) {
            continue;
        }
        let title = rest.trim_end().trim_end_matches('#').trim();
        if !title.is_empty() {
            return Some(title.to_owned());
        }
    }
    None
}

/// The `<title>` of an HTML file's head.
fn html_title(head: &str) -> Option<String> {
    let lower = head.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start + lower[start..].find("</title>")?;
    let title = head[start..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!title.is_empty()).then_some(title)
}

/// A listed file's row, and the `name` in its frontmatter.
fn describe_file(
    path: &Path,
    rel_path: &str,
    root: &ContentRoot,
    meta: &Metadata,
) -> (ContentFile, Option<String>) {
    let root = (root.rel_path.as_str(), root.kind);
    let stat = (meta.len(), mtime_ms(meta));
    describe(path, rel_path, root, stat, || read_head(path))
}

/// The row of a file by itself, from what was read of it: no folder is
/// walked, so a file in one the walk does not enter has a row too.
pub fn describe_opened(scope: &Path, path: &Path, content: &ConfigFileContent) -> ContentFile {
    let rel = slashed_below(scope, path);
    let named = NAMED_ROOTS.iter().find(|(root, _, _)| {
        rel.strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
    });
    let root = match named {
        Some((root, kind, _)) => (*root, *kind),
        None => match rel.split_once('/') {
            Some((folder, _)) => (folder, ContentRootKind::Found),
            None => ("", ContentRootKind::Root),
        },
    };
    let text = &content.content;
    let mut head = HEAD_BYTES.min(text.len());
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    let stat = (content.size, content.mtime_ms);
    describe(path, &rel, root, stat, || text[..head].to_owned()).0
}

/// `path` relative to `base`, forward-slashed; empty when it is not under it.
fn slashed_below(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .map(|rel| {
            rel.components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

/// A file's row: its kind, and for prose the title it carries inside it. With
/// it the `name` in a note's frontmatter, which links may call it by.
fn describe(
    path: &Path,
    rel_path: &str,
    (root, root_kind): (&str, ContentRootKind),
    (size, mtime_ms): (u64, Millis),
    head: impl Fn() -> String,
) -> (ContentFile, Option<String>) {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let kind = content_file_kind(&name);
    let raw_ext = content_extension(&name);
    let slug = if raw_ext.is_empty() || raw_ext == name.to_lowercase() {
        name.clone()
    } else {
        name[..name.len() - raw_ext.len()].to_owned()
    };
    let ext = raw_ext.strip_prefix('.').unwrap_or(&raw_ext).to_owned();

    let mut title = if matches!(kind, ContentFileKind::Markdown | ContentFileKind::Html) {
        slug.clone()
    } else {
        name.clone()
    };
    let mut note_type = None;
    let mut date = None;
    let mut tags = Vec::new();
    let mut called = None;
    match kind {
        ContentFileKind::Markdown => {
            let front = parse_note_frontmatter(&head());
            let data = front.data.as_ref();
            note_type = frontmatter_string(data, "type");
            date = frontmatter_string(data, "date");
            tags = frontmatter_tags(data);
            called = frontmatter_string(data, "name");
            title = frontmatter_string(data, "title")
                .or_else(|| first_heading(&front.body))
                .unwrap_or_else(|| slug.clone());
            // A skill is addressed by its folder, not by `SKILL.md`.
            if name.eq_ignore_ascii_case("skill.md") {
                let parent = path
                    .parent()
                    .and_then(Path::file_name)
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                title = called.clone().unwrap_or(parent);
            }
        }
        ContentFileKind::Html => {
            if let Some(found) = html_title(&head()) {
                title = found;
            }
        }
        _ => {}
    }

    let file = ContentFile {
        path: path.display().to_string(),
        rel_path: rel_path.to_owned(),
        root: root.to_owned(),
        root_kind,
        kind,
        slug,
        ext,
        title,
        size,
        mtime_ms,
        note_type,
        date,
        tags,
    };
    (file, called)
}

/// What a walk of one scope gathers.
struct Walk<'a> {
    scope: &'a Path,
    files: Vec<ContentFile>,
    names: HashMap<String, String>,
    errors: Vec<String>,
    /// How many of `files` are no notes.
    others: usize,
}

impl<'a> Walk<'a> {
    fn new(scope: &'a Path) -> Self {
        Self {
            scope,
            files: Vec::new(),
            names: HashMap::new(),
            errors: Vec::new(),
            others: 0,
        }
    }

    fn list(&mut self, path: &Path, rel_path: &str, root: &mut ContentRoot, meta: &Metadata) {
        let (file, name) = describe_file(path, rel_path, root, meta);
        if let Some(name) = name {
            self.names.insert(file.path.clone(), name);
        }
        self.files.push(file);
        root.files += 1;
    }

    /// The files right in the scope's folder, among its `entries`.
    fn list_loose(&mut self, entries: &[DirEntry], root: &mut ContentRoot) {
        for entry in entries {
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            self.list(&path, &name, root, &meta);
        }
    }

    /// What is right in the scope's folder.
    fn top(&mut self) -> Vec<DirEntry> {
        match std::fs::read_dir(self.scope) {
            Ok(entries) => entries.flatten().collect(),
            Err(err) => {
                self.errors.push(format!("{}: {err}", self.scope.display()));
                Vec::new()
            }
        }
    }

    fn walk(&mut self, dir: &Path, root: &mut ContentRoot, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(err) => {
                self.errors.push(format!("{}: {err}", dir.display()));
                return;
            }
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            // A link is neither a folder to walk nor a file to list.
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if !is_skipped(&entry.file_name().to_string_lossy()) {
                    self.walk(&path, root, depth + 1);
                }
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let is_note = content_file_kind(&entry.file_name().to_string_lossy())
                == ContentFileKind::Markdown;
            if !is_note {
                if self.others >= MAX_OTHER_FILES {
                    continue;
                }
                self.others += 1;
            }
            // Gone between the listing and the look: not there, not listed.
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let rel = slashed_below(self.scope, &path);
            self.list(&path, &rel, root, &meta);
        }
    }
}

/// `path` as a scope: absolute, folded, labelled by its folder's name
/// unless `label` says otherwise.
pub fn content_scope(
    path: &Path,
    kind: floti_protocol::channels::workspace::ConfigScopeKind,
    label: Option<&str>,
) -> ContentScope {
    let base = crate::agent_config::normalize(path);
    let shown = base.display().to_string();
    let label = label.map(str::to_owned).unwrap_or_else(|| {
        base.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| shown.clone())
    });
    ContentScope {
        kind,
        path: shown,
        label,
    }
}

/// Everything readable in `scope`.
pub fn read_content_tree(scope: &ContentScope) -> ContentTree {
    let base = Path::new(&scope.path);
    let mut walk = Walk::new(base);
    let mut roots: Vec<ContentRoot> = Vec::new();

    // The scope's own loose files, listed when there are some.
    let mut loose = loose_root(scope);
    let top = walk.top();
    walk.list_loose(&top, &mut loose);
    if loose.files > 0 {
        roots.push(loose);
    }

    let mut claimed: Vec<String> = Vec::new();
    for (rel, kind, label) in NAMED_ROOTS {
        let path = rel
            .split('/')
            .fold(base.to_path_buf(), |path, part| path.join(part));
        let is_dir = std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir());
        if !is_dir {
            continue;
        }
        claimed.push(rel.split('/').next().unwrap_or(rel).to_lowercase());
        let mut root = ContentRoot {
            kind,
            offer: RootOffer::Named,
            rel_path: rel.to_owned(),
            label: label.to_owned(),
            files: 0,
        };
        walk.walk(&path, &mut root, 1);
        roots.push(root);
    }

    let mut discovered: Vec<ContentRoot> = Vec::new();
    for entry in &top {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_dir() || kind.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_lowercase();
        if is_skipped(&name) || claimed.contains(&lower) || name.starts_with('.') {
            continue;
        }
        let mut root = ContentRoot {
            kind: ContentRootKind::Found,
            offer: RootOffer::Discovered,
            rel_path: name.clone(),
            label: name,
            files: 0,
        };
        let before = (walk.files.len(), walk.others);
        walk.walk(&entry.path(), &mut root, 1);
        if walk.files[before.0..]
            .iter()
            .any(|file| counts_as_content(file.kind))
        {
            discovered.push(root);
        } else {
            walk.files.truncate(before.0);
            walk.others = before.1;
        }
    }
    discovered.sort_by(|a, b| name_order(&a.label, &b.label));
    roots.extend(discovered);

    // Newest first inside a root: a notes folder is a journal.
    let order: HashMap<&str, usize> = roots
        .iter()
        .enumerate()
        .map(|(index, root)| (root.rel_path.as_str(), index))
        .collect();
    let mut files = walk.files;
    files.sort_by(|a, b| {
        let rank = |file: &ContentFile| order.get(file.root.as_str()).copied().unwrap_or(99);
        rank(a)
            .cmp(&rank(b))
            .then_with(|| b.mtime_ms.0.total_cmp(&a.mtime_ms.0))
            .then_with(|| name_order(&a.rel_path, &b.rel_path))
    });

    ContentTree {
        scope: scope.clone(),
        roots,
        files,
        names: walk.names,
        errors: walk.errors,
    }
}

fn loose_root(scope: &ContentScope) -> ContentRoot {
    ContentRoot {
        kind: ContentRootKind::Root,
        offer: RootOffer::Named,
        rel_path: String::new(),
        label: scope.label.clone(),
        files: 0,
    }
}

/// The files right in `scope`'s folder, and nothing below it: what is beside
/// a note the walk of a known folder does not list.
pub fn read_folder(scope: &ContentScope) -> ContentTree {
    let mut walk = Walk::new(Path::new(&scope.path));
    let mut loose = loose_root(scope);
    let top = walk.top();
    walk.list_loose(&top, &mut loose);
    ContentTree {
        scope: scope.clone(),
        roots: vec![loose],
        files: walk.files,
        names: walk.names,
        errors: walk.errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_config::read_opened;
    use crate::testkit::TestDirs;
    use crate::workspace::content::testing::{fixture, put, tree_of};

    #[test]
    fn a_title_comes_from_the_first_heading_without_its_closing_hashes() {
        assert_eq!(
            first_heading("intro\n## Report Center ##\n").as_deref(),
            Some("Report Center")
        );
        assert_eq!(first_heading("#NoSpace\n####### seven\n"), None);
        assert_eq!(
            html_title("<html><head><TITLE>\n A  lesson </title>").as_deref(),
            Some("A lesson")
        );
    }

    #[test]
    fn a_file_opened_by_itself_has_the_row_the_walk_gives_it() {
        let dirs = TestDirs::new();
        let root = dirs.folder("my workspace");
        fixture(&root);
        let page = root.join("docs").join("page.html");
        put(&page, "<title>A page</title>");
        // A heading, then more than a head's worth, cut inside a character.
        let long = format!("# Long\n{}", "\u{e9}".repeat(HEAD_BYTES));
        put(&root.join("long.md"), &long);
        let tree = tree_of(&root);
        for listed in &tree.files {
            let path = Path::new(&listed.path);
            let content = read_opened(path, std::fs::File::open(path));
            assert_eq!(&describe_opened(&root, path, &content), listed);
        }
        assert!(tree.files.iter().any(|file| file.title == "A page"));
        assert!(tree.files.iter().any(|file| file.title == "Long"));
    }

    #[test]
    fn the_tree_finds_the_named_roots_the_scope_root_and_nothing_inside_repos() {
        let dirs = TestDirs::new();
        let root = dirs.folder("my workspace");
        fixture(&root);
        let tree = tree_of(&root);
        let roots: Vec<&str> = tree
            .roots
            .iter()
            .map(|root| root.rel_path.as_str())
            .collect();
        for expected in ["notes", "docs", ".claude/skills", ""] {
            assert!(roots.contains(&expected), "{expected} in {roots:?}");
        }
        assert!(
            !tree
                .files
                .iter()
                .any(|file| file.rel_path.starts_with("repos/"))
        );
        let alpha = tree.files.iter().find(|file| file.slug == "alpha").unwrap();
        assert_eq!(alpha.note_type.as_deref(), Some("journal"));
        assert_eq!(alpha.tags, ["floti", "notes"]);
        assert_eq!(alpha.title, "Alpha");
        let skill = tree
            .files
            .iter()
            .find(|file| file.rel_path == ".claude/skills/think/SKILL.md")
            .unwrap();
        assert_eq!(skill.title, "think");
    }

    #[test]
    fn a_note_is_listed_however_many_other_files_are_there() {
        let dirs = TestDirs::new();
        let root = dirs.folder("my workspace");
        for n in 0..MAX_OTHER_FILES + 5 {
            put(&root.join("data").join(format!("{n}.txt")), "");
        }
        put(
            &root.join("zebra").join("last.md"),
            "---\nname: the-last\n---\n",
        );
        put(&root.join("zebra").join("last.txt"), "");
        let tree = tree_of(&root);
        let others = tree.files.iter().filter(|file| file.slug != "last");
        assert!(others.count() <= MAX_OTHER_FILES);
        let last = root.join("zebra").join("last.md").display().to_string();
        assert!(tree.files.iter().any(|file| file.path == last));
        assert_eq!(tree.names.get(&last).map(String::as_str), Some("the-last"));
    }

    #[test]
    fn the_tree_offers_a_folder_of_scripts_and_not_one_of_bytes() {
        let dirs = TestDirs::new();
        let root = dirs.folder("my workspace");
        fixture(&root);
        let tree = tree_of(&root);
        let rels: Vec<&str> = tree
            .roots
            .iter()
            .map(|root| root.rel_path.as_str())
            .collect();
        assert!(rels.contains(&"tools"));
        assert!(!rels.contains(&"screenshots"));
        assert!(
            !tree
                .files
                .iter()
                .any(|file| file.rel_path == "screenshots/one.png")
        );
        let tools = tree
            .roots
            .iter()
            .find(|root| root.rel_path == "tools")
            .unwrap();
        assert_eq!(tools.offer, RootOffer::Discovered);
    }

    #[test]
    fn the_tree_lists_every_file_inside_a_root_it_offers_binary_included() {
        let dirs = TestDirs::new();
        let root = dirs.folder("my workspace");
        fixture(&root);
        let tree = tree_of(&root);
        let find = |rel: &str| tree.files.iter().find(|file| file.rel_path == rel).unwrap();
        let in_tools: Vec<&str> = tree
            .files
            .iter()
            .filter(|file| file.root == "tools")
            .map(|file| file.rel_path.as_str())
            .collect();
        assert!(in_tools.contains(&"tools/rebuild.py"));
        assert!(in_tools.contains(&"tools/notes.png"));
        assert_eq!(find("tools/rebuild.py").kind, ContentFileKind::Source);
        assert_eq!(find("tools/notes.png").kind, ContentFileKind::Binary);
        assert_eq!(find("tools/rebuild.py").ext, "py");
        assert_eq!(find("tools/rebuild.py").title, "rebuild.py");
        assert_eq!(find("tools/notes.png").title, "notes.png");
    }

    #[test]
    fn the_tree_gives_a_dotfile_a_name_rather_than_an_empty_one() {
        let dirs = TestDirs::new();
        let root = dirs.folder("my workspace");
        fixture(&root);
        put(&root.join("tools").join(".gitignore"), "out/\n");
        let tree = tree_of(&root);
        let dotfile = tree
            .files
            .iter()
            .find(|file| file.rel_path == "tools/.gitignore")
            .unwrap();
        assert_eq!(dotfile.title, ".gitignore");
        assert_eq!(dotfile.slug, ".gitignore");
        assert_eq!(dotfile.kind, ContentFileKind::Source);
    }

    #[test]
    fn the_tree_keeps_an_empty_named_root_badged_named() {
        let dirs = TestDirs::new();
        let root = dirs.folder("my workspace");
        fixture(&root);
        let tree = tree_of(&root);
        let context = tree
            .roots
            .iter()
            .find(|root| root.rel_path == "context")
            .unwrap();
        assert_eq!(context.files, 0);
        assert_eq!(context.offer, RootOffer::Named);
        assert!(!tree.files.iter().any(|file| file.root == "context"));
    }
}
