//! What a link in a note leads to.
//!
//! A `[[wikilink]]` is written by name, not by path:
//! `[[reference-session-history]]` finds `notes/reference-session-history.md`
//! from anywhere in the scope, and so does the `name` in that note's
//! frontmatter. It is looked for beside the note it is in first, then in the
//! scope, by scope-relative path (with and without its extension), by file
//! name and by frontmatter name. A link that resolves to nothing is not an
//! error: it marks a note worth writing.
//!
//! An ordinary link names a file by a path ([`parse_file_link`]), from the
//! note's own folder on where it is not absolute.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::agent_config::normalize;
use crate::workspace::content::artifact::decode_component;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedWikilink {
    /// Everything before the `#` or `|`, trimmed.
    pub target: String,
    /// What to show: the alias after `|`, else the target.
    pub label: String,
    /// The `#heading` part, without the hash.
    pub heading: Option<String>,
    /// `![[embed]]`, which is linked rather than inlined.
    pub embed: bool,
}

/// What a folder's files answer to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WikiIndex {
    /// Lower-cased file name (no extension) to every file that has it.
    by_name: HashMap<String, Vec<String>>,
    /// Lower-cased frontmatter `name` to every note that has it.
    by_front: HashMap<String, Vec<String>>,
    /// Lower-cased relative path, with and without its extension.
    by_path: HashMap<String, String>,
    pub size: usize,
}

/// One file an index is built from.
#[derive(Debug, Clone, Copy)]
pub struct IndexedFile<'a> {
    /// The absolute path a link resolves to.
    pub path: &'a str,
    /// Relative to the folder, forward-slashed.
    pub rel_path: &'a str,
    /// The name without its extension.
    pub slug: &'a str,
    /// The `name` in a note's frontmatter.
    pub name: Option<&'a str>,
}

impl WikiIndex {
    pub fn build<'a>(files: impl IntoIterator<Item = IndexedFile<'a>>) -> Self {
        let mut index = Self::default();
        for file in files {
            let path = || file.path.to_owned();
            index
                .by_name
                .entry(file.slug.to_lowercase())
                .or_default()
                .push(path());
            if let Some(name) = file.name {
                index
                    .by_front
                    .entry(name.trim().to_lowercase())
                    .or_default()
                    .push(path());
            }
            let rel = file.rel_path.to_lowercase();
            let without_ext = strip_extension(&rel).to_owned();
            index.by_path.entry(rel).or_insert_with(path);
            index.by_path.entry(without_ext).or_insert_with(path);
            index.size += 1;
        }
        index
    }

    /// Whether the file at `path` is one of the index's, and so are the files
    /// beside it.
    pub fn lists(&self, path: &str) -> bool {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        self.by_name
            .get(&strip_extension(name).to_lowercase())
            .is_some_and(|found| {
                found
                    .iter()
                    .any(|it| it.to_lowercase() == path.to_lowercase())
            })
    }

    /// The file in the folder of `note` that `needle` names.
    fn beside(&self, needle: &str, note: &str) -> Option<&String> {
        let dir = folder_of(note).to_lowercase();
        self.named(needle)
            .find(|path| folder_of(path).to_lowercase() == dir)
    }

    /// The file `needle` names wherever it is in the folder: by path first,
    /// and of several with one name, the one under the folder of `note`.
    fn anywhere(&self, needle: &str, note: Option<&str>) -> Option<&String> {
        let by_path = self
            .by_path
            .get(needle)
            .or_else(|| self.by_path.get(strip_extension(needle)));
        if by_path.is_some() {
            return by_path;
        }
        let name = needle.rsplit('/').next().unwrap_or(needle);
        note.map(folder_of)
            .and_then(|dir| self.named(name).find(|path| path.starts_with(dir)))
            .or_else(|| self.named(name).next())
    }

    /// Every file called `name`, then every note whose frontmatter says it.
    fn named(&self, name: &str) -> impl Iterator<Item = &String> {
        [
            self.by_name.get(name),
            self.by_name.get(strip_note_extension(name)),
            self.by_front.get(name),
        ]
        .into_iter()
        .flatten()
        .flatten()
    }
}

/// What is at a path on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnDisk {
    pub path: PathBuf,
    pub is_folder: bool,
}

/// Looks at one path: `None` where there is nothing Floti opens.
pub type Look<'a> = dyn Fn(&Path) -> Option<OnDisk> + 'a;

/// What a note's links are looked for in.
#[derive(Clone, Copy, Default)]
pub struct Around<'a> {
    /// The note, which its links start from.
    pub path: Option<&'a str>,
    /// The files beside it.
    pub own: Option<&'a WikiIndex>,
    /// The files of the known folder it is in.
    pub scope: Option<&'a WikiIndex>,
    /// The disk, or `None` where nothing may be waited for.
    pub look: Option<&'a Look<'a>>,
}

impl Around<'_> {
    /// The file a `[[link]]` names, or `None`. `[[#Heading]]` names the note
    /// it is in.
    pub fn resolve(&self, link: &ParsedWikilink) -> Option<String> {
        if link.target.is_empty() {
            return self.path.map(str::to_owned);
        }
        let lowered = link.target.to_lowercase().replace('\\', "/");
        let needle = lowered.strip_prefix("./").unwrap_or(&lowered);
        self.path
            .and_then(|note| self.own?.beside(needle, note).cloned())
            .or_else(|| self.beside_on_disk(&link.target))
            .or_else(|| self.scope?.anywhere(needle, self.path).cloned())
    }

    /// The file `target` spells from the note's folder on, as it is or with a
    /// note's extension: one the index leaves out, or in a folder below.
    fn beside_on_disk(&self, target: &str) -> Option<String> {
        if target.starts_with(['/', '\\']) || target.contains(':') {
            return None;
        }
        let (look, dir) = (self.look?, folder_of(self.path?));
        [target.to_owned(), format!("{target}.md")]
            .iter()
            .find_map(|name| look(&Path::new(dir).join(name)).filter(|found| !found.is_folder))
            .map(|found| found.path.display().to_string())
    }

    /// Where `link` leads from the note on, as spelled.
    pub fn spelled(&self, link: &FileLink) -> Option<PathBuf> {
        Some(normalize(
            &Path::new(folder_of(self.path?)).join(&link.target),
        ))
    }
}

/// The folder `path` stands in, with its last separator.
fn folder_of(path: &str) -> &str {
    path.rfind(['/', '\\']).map_or("", |cut| &path[..=cut])
}

/// `rel` without a final `.ext` that holds no `.` or `/`.
fn strip_extension(rel: &str) -> &str {
    match rel.rfind('.') {
        Some(dot) if dot + 1 < rel.len() && !rel[dot + 1..].contains('/') => &rel[..dot],
        _ => rel,
    }
}

/// `name` without a note's extension.
fn strip_note_extension(name: &str) -> &str {
    [".md", ".markdown", ".mdx"]
        .iter()
        .find_map(|ext| name.strip_suffix(ext))
        .unwrap_or(name)
}

/// An ordinary link that names a file or a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLink {
    /// The path, percent-encoding undone.
    pub target: String,
    /// What is after the `#`, percent-encoding undone.
    pub place: Option<String>,
}

/// The file `href` names, or `None` for a web address, a heading of the note
/// itself and anything else with a scheme. A path on another computer
/// (`//server/share`) is none: looking at it would sign in there.
pub fn parse_file_link(href: &str) -> Option<FileLink> {
    let (address, place) = match href.split_once('#') {
        Some((address, place)) => (address, Some(place)),
        None => (href, None),
    };
    let decoded = |text: &str| decode_component(text).unwrap_or_else(|| text.to_owned());
    let has_scheme = address.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|ch: char| ch.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    });
    let target = decoded(address);
    if has_scheme || target.is_empty() || target.contains('\0') {
        return None;
    }
    let target = match target.strip_prefix('/') {
        Some(rest) if starts_with_drive(rest) => rest.to_owned(),
        _ => target,
    };
    if target.starts_with(['/', '\\']) && target[1..].starts_with(['/', '\\']) {
        return None;
    }
    Some(FileLink {
        target,
        place: place.filter(|place| !place.is_empty()).map(decoded),
    })
}

/// Whether `path` is one from a Windows drive on.
pub fn starts_with_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic())
}

/// The line `L12` or `L12-L20` names.
pub fn line_of(place: &str) -> Option<u32> {
    let rest = place.strip_prefix(['L', 'l'])?;
    let digits = rest.split('-').next().unwrap_or(rest);
    digits.parse().ok().filter(|line| *line > 0)
}

/// Splits `name#heading|alias`: the heading comes before the alias.
pub fn parse_wikilink(raw: &str, embed: bool) -> ParsedWikilink {
    let text = raw.trim();
    let (before_alias, alias) = match text.find('|') {
        Some(pipe) => (&text[..pipe], Some(text[pipe + 1..].trim())),
        None => (text, None),
    };
    let (target, heading) = match before_alias.find('#') {
        Some(hash) => {
            let heading = before_alias[hash + 1..].trim();
            (
                before_alias[..hash].trim(),
                (!heading.is_empty()).then(|| heading.to_owned()),
            )
        }
        None => (before_alias.trim(), None),
    };
    let label = match alias.filter(|alias| !alias.is_empty()) {
        Some(alias) => alias.to_owned(),
        None if target.is_empty() => heading.clone().unwrap_or_else(|| text.to_owned()),
        None => match &heading {
            Some(heading) => format!("{target} \u{a7} {heading}"),
            None => target.to_owned(),
        },
    };
    ParsedWikilink {
        target: target.to_owned(),
        label,
        heading,
        embed,
    }
}

/// A heading's anchor: lower-cased, punctuation dropped, spaces hyphenated.
/// Both the heading and a `#heading` link to it are slugged here.
pub fn heading_slug(text: &str) -> String {
    let kept: String = text
        .to_lowercase()
        .chars()
        .filter(|ch| !matches!(ch, '`' | '*' | '_' | '~'))
        .filter(|ch| ch.is_alphabetic() || ch.is_numeric() || ch.is_whitespace() || *ch == '-')
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join("-")
}

/// One `[[…]]` in a run of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikilinkMatch {
    /// Byte offset of the match, at its `!` for an embed.
    pub start: usize,
    /// Byte offset just past its `]]`.
    pub end: usize,
    pub embed: bool,
    /// Exactly what is between the brackets.
    pub inner: String,
}

/// Every `[[…]]` in `text` whose inside holds no bracket or newline, with
/// the `!` of an embed, left to right and never overlapping.
pub fn find_wikilinks(text: &str) -> Vec<WikilinkMatch> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while let Some(offset) = text[at..].find("[[") {
        let open = at + offset;
        let inner_start = open + 2;
        match closing(&bytes[inner_start..]) {
            Some(len) => {
                let embed = open > from && bytes[open - 1] == b'!';
                out.push(WikilinkMatch {
                    start: if embed { open - 1 } else { open },
                    end: inner_start + len + 2,
                    embed,
                    inner: text[inner_start..inner_start + len].to_owned(),
                });
                from = inner_start + len + 2;
                at = from;
            }
            None => at = open + 1,
        }
    }
    out
}

/// The length of a wikilink's inside, up to the `]]` that closes it, or
/// `None` when a bracket or newline comes first.
fn closing(rest: &[u8]) -> Option<usize> {
    for (i, byte) in rest.iter().enumerate() {
        match byte {
            b']' => return (rest.get(i + 1) == Some(&b']')).then_some(i),
            b'[' | b'\n' => return None,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_links_and_embeds_and_skips_what_is_not_one() {
        let found = find_wikilinks("a [[one]] ![[two#h|x]] [[no\nlink]] [[[three]] [[open");
        let inner: Vec<(&str, bool)> = found.iter().map(|m| (m.inner.as_str(), m.embed)).collect();
        assert_eq!(inner, [("one", false), ("two#h|x", true), ("three", false)]);
        let text = "a [[one]]";
        assert_eq!(&text[found[0].start..found[0].end], "[[one]]");
    }

    #[test]
    fn a_link_to_a_heading_alone_is_labelled_by_the_heading() {
        let link = parse_wikilink("#Intro", false);
        assert_eq!(link.target, "");
        assert_eq!(link.heading.as_deref(), Some("Intro"));
        assert_eq!(link.label, "Intro");
        assert_eq!(
            resolve(&WikiIndex::default(), "#Intro", Some("/v/a.md")).as_deref(),
            Some("/v/a.md")
        );
    }

    fn resolve(index: &WikiIndex, raw: &str, note: Option<&str>) -> Option<String> {
        Around {
            path: note,
            own: Some(index),
            scope: Some(index),
            look: None,
        }
        .resolve(&parse_wikilink(raw, false))
    }

    #[test]
    fn of_two_notes_with_one_name_the_one_beside_the_link_wins() {
        let index = index_of(&[
            ("/v/docs/index.md", "docs/index.md", "index"),
            ("/v/notes/index.md", "notes/index.md", "index"),
        ]);
        let from = |note| resolve(&index, "index", note);
        assert_eq!(
            from(Some("/v/notes/today.md")).as_deref(),
            Some("/v/notes/index.md")
        );
        assert_eq!(from(None).as_deref(), Some("/v/docs/index.md"));
    }

    #[test]
    fn a_note_is_found_by_its_frontmatter_name_after_its_file_name_and_beside_the_link_first() {
        let file = |path, rel_path, slug, name| IndexedFile {
            path,
            rel_path,
            slug,
            name,
        };
        let index = WikiIndex::build([
            file("/v/docs/plan.md", "docs/plan.md", "plan", None),
            file("/v/notes/a.md", "notes/a.md", "a", Some("Plan")),
            file("/v/notes/b.md", "notes/b.md", "b", Some("the-other")),
        ]);
        let beside = Some("/v/notes/today.md");
        assert_eq!(
            resolve(&index, "plan", beside).as_deref(),
            Some("/v/notes/a.md")
        );
        assert_eq!(
            resolve(&index, "plan", Some("/v/today.md")).as_deref(),
            Some("/v/docs/plan.md")
        );
        assert_eq!(
            resolve(&index, "The-Other", Some("/v/docs/x.md")).as_deref(),
            Some("/v/notes/b.md")
        );
        assert_eq!(
            resolve(&index, "b.md", beside).as_deref(),
            Some("/v/notes/b.md")
        );
        assert!(index.lists("/v/notes/A.md"));
        assert!(!index.lists("/v/elsewhere/a.md"));
    }

    #[test]
    fn a_link_names_a_file_by_its_path_and_says_where_in_it() {
        let link = |href: &str| parse_file_link(href).map(|link| (link.target, link.place));
        let file =
            |target: &str, place: Option<&str>| Some((target.to_owned(), place.map(str::to_owned)));
        assert_eq!(link("other.md"), file("other.md", None));
        assert_eq!(
            link("../My%20notes/a%23b.md#The%20end"),
            file("../My notes/a#b.md", Some("The end"))
        );
        assert_eq!(link("/C:/v/a.ts#L12"), file("C:/v/a.ts", Some("L12")));
        assert_eq!(link("/etc/hosts"), file("/etc/hosts", None));
        assert_eq!(link("100%.md"), file("100%.md", None));
        for other in [
            "",
            "#here",
            "https://example.com/a.md",
            "mailto:a@example.com",
            "//server/share/a.md",
            "%5C%5Cserver%5Cshare%5Ca.md",
            "/%2Fserver/share/a.md",
            "a%00.md",
        ] {
            assert_eq!(link(other), None, "{other}");
        }
        assert_eq!(line_of("L12"), Some(12));
        assert_eq!(line_of("L12-L20"), Some(12));
        assert_eq!(line_of("Later"), None);
        assert_eq!(line_of("L0"), None);
    }

    fn index_of(files: &[(&'static str, &'static str, &'static str)]) -> WikiIndex {
        WikiIndex::build(files.iter().map(|(path, rel_path, slug)| IndexedFile {
            path,
            rel_path,
            slug,
            name: None,
        }))
    }

    const VAULT: [(&str, &str, &str); 3] = [
        ("C:/v/notes/beta.md", "notes/beta.md", "beta"),
        ("C:/v/docs/beta.md", "docs/beta.md", "beta"),
        ("C:/v/notes/gamma.md", "notes/gamma.md", "gamma"),
    ];

    #[test]
    fn a_wikilink_splits_its_heading_before_its_alias() {
        let link = parse_wikilink("note#Section|Read this", false);
        assert_eq!(link.target, "note");
        assert_eq!(link.heading.as_deref(), Some("Section"));
        assert_eq!(link.label, "Read this");
    }

    #[test]
    fn a_wikilink_resolves_by_bare_name_prefers_a_path_spelling_and_breaks_on_nothing() {
        let index = index_of(&VAULT);
        let resolve = |raw: &str| resolve(&index, raw, None);
        assert_eq!(resolve("gamma").as_deref(), Some("C:/v/notes/gamma.md"));
        assert_eq!(resolve("docs/beta").as_deref(), Some("C:/v/docs/beta.md"));
        assert_eq!(resolve("nothing-here"), None);
    }

    #[test]
    fn headings_slug_the_same_way_on_both_ends() {
        assert_eq!(
            heading_slug("The Mechanism: what it does"),
            "the-mechanism-what-it-does"
        );
    }
}
