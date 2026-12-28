//! Paths, worked out without the file system: where a path lands once made
//! absolute against the session's folders, and the path patterns of `read`
//! and `write` rules.
//!
//! Everything here is lexical. `..` is resolved by dropping the name before
//! it, so `src/../../secret` lands outside `src` whatever is on disk. A link
//! on disk can still point anywhere; a rule is about the path as written.
//!
//! How paths are spelled is the session's [`PathStyle`], given rather than
//! asked of the OS, so a host decides for the agent's machine and the tests
//! cover both styles on any OS.

use serde::{Deserialize, Serialize};

/// How the session's machine spells paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PathStyle {
    /// Drive letters and UNC shares, `\` or `/` between names, and names
    /// compared without case. A name's trailing dots and spaces and an
    /// alternate data stream (`name:stream`) are dropped, as Windows does
    /// when it opens the file.
    Windows,
    /// One root, `/` between names, names compared as written.
    Posix,
}

impl PathStyle {
    fn is_separator(self, c: char) -> bool {
        c == '/' || (self == Self::Windows && c == '\\')
    }

    fn fold(self, name: &str) -> String {
        match self {
            Self::Windows => name.to_lowercase(),
            Self::Posix => name.to_owned(),
        }
    }

    /// A name as Windows opens it: no stream, no trailing dots or spaces.
    /// `None` for a name that is nothing once trimmed, such as `...`.
    fn trim_name(self, name: &str) -> Option<&str> {
        match self {
            Self::Posix => Some(name),
            Self::Windows => {
                let name = name.split(':').next().unwrap_or(name);
                let trimmed = name.trim_end_matches(['.', ' ']);
                (!trimmed.is_empty()).then_some(trimmed)
            }
        }
    }
}

/// A path with every `.` and `..` resolved, its root and names folded for
/// comparison in its style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Absolute {
    root: String,
    names: Vec<String>,
}

impl Absolute {
    /// Whether this is `folder` or a path inside it.
    pub(super) fn is_within(&self, folder: &Absolute) -> bool {
        self.root == folder.root && self.names.starts_with(&folder.names)
    }

    /// Whether this is in `folder`, with no short name but those `folder` is
    /// spelled with.
    fn is_spelled_from(&self, folder: &Absolute) -> bool {
        self.is_within(folder)
            && !self.names[folder.names.len()..]
                .iter()
                .any(|name| is_short_name(name))
    }
}

/// How a path begins.
enum Start {
    /// An absolute root, folded: `/`, `c:` or `\\server\share`.
    Root(String),
    /// `\x` on Windows: the root of the working folder's drive or share.
    RootOfWorking,
    /// `c:x` on Windows: relative to that drive's current folder, known only
    /// when it is the working folder's drive.
    DriveRelative(String),
    /// `~` or `~/x`.
    Home,
    /// Anything else: relative to the working folder.
    Relative,
}

/// How `path` begins, and the rest of it after that beginning.
fn start(style: PathStyle, path: &str) -> Option<(Start, &str)> {
    if path.contains('\0') {
        return None;
    }
    let home = |rest: &str| rest.is_empty() || rest.starts_with(|c| style.is_separator(c));
    if let Some(rest) = path.strip_prefix('~')
        && home(rest)
    {
        return Some((Start::Home, rest));
    }
    match style {
        PathStyle::Posix => match path.strip_prefix('/') {
            Some(rest) => Some((Start::Root("/".into()), rest)),
            None => Some((Start::Relative, path)),
        },
        PathStyle::Windows => windows_start(path),
    }
}

fn windows_start(path: &str) -> Option<(Start, &str)> {
    let sep = |c: char| c == '/' || c == '\\';
    // `\\?\c:\x` and `\\?\UNC\server\share\x` name the same files without
    // the prefix. Any other device path (`\\.\`, `\\?\Volume{...}`) is not
    // one a rule can place.
    let path = if let Some(rest) = strip_device_prefix(path) {
        if rest
            .get(..4)
            .is_some_and(|unc| unc.eq_ignore_ascii_case("unc\\"))
        {
            return unc(&rest[4..]);
        }
        if !has_drive(rest) {
            return None;
        }
        rest
    } else {
        let mut chars = path.chars();
        if let (Some(a), Some(b)) = (chars.next(), chars.next())
            && sep(a)
            && sep(b)
        {
            if path[2..].starts_with(['?', '.']) {
                return None;
            }
            return unc(&path[2..]);
        }
        path
    };
    if has_drive(path) {
        let drive = path[..2].to_ascii_lowercase();
        let rest = &path[2..];
        return Some(match rest.chars().next() {
            Some(c) if sep(c) => (Start::Root(drive), rest),
            _ => (Start::DriveRelative(drive), rest),
        });
    }
    if path.starts_with(sep) {
        return Some((Start::RootOfWorking, path));
    }
    Some((Start::Relative, path))
}

fn strip_device_prefix(path: &str) -> Option<&str> {
    ["\\\\?\\", "//?/", "\\??\\"]
        .iter()
        .find_map(|prefix| path.strip_prefix(prefix))
}

fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// `server\share\rest` after a UNC path's leading separators.
fn unc(path: &str) -> Option<(Start, &str)> {
    let mut parts = path.splitn(3, ['/', '\\']);
    let server = parts.next().filter(|s| !s.is_empty())?;
    let share = parts.next().filter(|s| !s.is_empty())?;
    let rest = parts.next().unwrap_or("");
    let root = format!("\\\\{}\\{}", server.to_lowercase(), share.to_lowercase());
    Some((Start::Root(root), rest))
}

/// The session's folders: the working folder, any others it was given, and
/// the home folder `~` stands for. Each is absolute in the session's style.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "FoldersForm", into = "FoldersForm")]
pub struct SessionFolders {
    style: PathStyle,
    working: String,
    additional: Vec<String>,
    home: String,
    resolved_working: Absolute,
    resolved_additional: Vec<Absolute>,
    resolved_home: Absolute,
}

/// A folder that is not an absolute path in the session's style.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the {role} folder `{path}` is not an absolute {} path", style_name(*style))]
pub struct FoldersError {
    pub role: &'static str,
    pub path: String,
    pub style: PathStyle,
}

fn style_name(style: PathStyle) -> &'static str {
    match style {
        PathStyle::Windows => "Windows",
        PathStyle::Posix => "POSIX",
    }
}

impl SessionFolders {
    /// The folders, each of which must be absolute in `style`.
    pub fn new(
        style: PathStyle,
        working: impl Into<String>,
        additional: Vec<String>,
        home: impl Into<String>,
    ) -> Result<Self, FoldersError> {
        let working = working.into();
        let home = home.into();
        let absolute = |role: &'static str, path: &str| {
            absolute_folder(style, path).ok_or_else(|| FoldersError {
                role,
                path: path.to_owned(),
                style,
            })
        };
        let resolved_working = absolute("working", &working)?;
        let resolved_home = absolute("home", &home)?;
        let resolved_additional = additional
            .iter()
            .map(|path| absolute("additional", path))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            style,
            working,
            additional,
            home,
            resolved_working,
            resolved_additional,
            resolved_home,
        })
    }

    pub fn style(&self) -> PathStyle {
        self.style
    }

    /// The folder the session starts in; relative paths are relative to it.
    pub fn working(&self) -> &str {
        &self.working
    }

    /// The other folders the session was given.
    pub fn additional(&self) -> &[String] {
        &self.additional
    }

    /// The folder `~` stands for.
    pub fn home(&self) -> &str {
        &self.home
    }

    /// Where `path` lands, relative paths taken from the working folder, or
    /// `None` when it cannot be placed: see [`Self::resolve_from`].
    pub(super) fn resolve(&self, path: &str) -> Option<Absolute> {
        self.resolve_from(path, Some(&self.resolved_working))
    }

    /// Where `path` lands, relative paths taken from `folder`, or `None`
    /// when it cannot be placed: a relative path with no folder to take it
    /// from, a drive-relative path on another drive, a device path, a NUL,
    /// or on Windows a short name (`PROGRA~1`), which may stand for any long
    /// name. One in the path of a session's own folder is that folder's
    /// spelling, as in a `TEMP` of `C:\Users\SOMEON~1\...`, so a path in the
    /// folder is placed as a relative one is.
    pub(super) fn resolve_from(&self, path: &str, folder: Option<&Absolute>) -> Option<Absolute> {
        let (_, rest) = start(self.style, path)?;
        let shortened = self.style == PathStyle::Windows
            && rest
                .split(|c| self.style.is_separator(c))
                .any(is_short_name);
        self.spelled_from(path, folder)
            .filter(|path| !shortened || self.spells(path))
    }

    /// Where `path` lands as it is spelled, as [`Self::resolve_from`] has it
    /// but with a short name kept as one: only a rule spelled with the same
    /// short name surely names it ([`Self::names_as_spelled`]).
    pub(super) fn spelled_from(&self, path: &str, folder: Option<&Absolute>) -> Option<Absolute> {
        let (start, rest) = start(self.style, path)?;
        let base = match start {
            Start::Root(root) => Absolute {
                root,
                names: Vec::new(),
            },
            Start::Home => self.resolved_home.clone(),
            Start::RootOfWorking => Absolute {
                root: folder?.root.clone(),
                names: Vec::new(),
            },
            Start::DriveRelative(drive) => folder.filter(|f| f.root == drive)?.clone(),
            Start::Relative => folder?.clone(),
        };
        push_names(self.style, base, rest)
    }

    /// Whether `path` is in one of the session's folders, with no short name
    /// but those the folder is spelled with.
    fn spells(&self, path: &Absolute) -> bool {
        self.resolved_additional
            .iter()
            .chain([&self.resolved_working, &self.resolved_home])
            .any(|folder| path.is_spelled_from(folder))
    }

    /// The working folder, placed.
    pub(super) fn working_place(&self) -> &Absolute {
        &self.resolved_working
    }

    /// Whether `path` is one `pattern` names. A `lenient` answer counts a
    /// path that only might be: a short name in it may stand for the long
    /// one the pattern has.
    pub(super) fn names(&self, pattern: &PathPattern, path: &Absolute, lenient: bool) -> bool {
        pattern.matches(path, lenient && self.style == PathStyle::Windows)
    }

    /// Whether `pattern` surely names `path`, which has a short name in it:
    /// the names the pattern begins with, before any wildcard, spell each
    /// short name alike.
    pub(super) fn names_as_spelled(&self, pattern: &PathPattern, path: &Absolute) -> bool {
        pattern
            .folder()
            .is_some_and(|folder| path.is_spelled_from(&folder))
            && self.names(pattern, path, false)
    }

    /// Whether `path` is inside the working folder or another of the
    /// session's folders.
    pub(super) fn holds(&self, path: &Absolute) -> bool {
        path.is_within(&self.resolved_working)
            || self
                .resolved_additional
                .iter()
                .any(|folder| path.is_within(folder))
    }

    fn base(&self, start: Start) -> Option<Absolute> {
        Some(match start {
            Start::Root(root) => Absolute {
                root,
                names: Vec::new(),
            },
            Start::RootOfWorking => Absolute {
                root: self.resolved_working.root.clone(),
                names: Vec::new(),
            },
            Start::DriveRelative(drive) => {
                if drive != self.resolved_working.root {
                    return None;
                }
                self.resolved_working.clone()
            }
            Start::Home => self.resolved_home.clone(),
            Start::Relative => self.resolved_working.clone(),
        })
    }

    /// `pattern` made absolute: see [`PathPattern`].
    pub(super) fn pattern(&self, pattern: &str) -> Option<PathPattern> {
        if pattern == "**" {
            return Some(PathPattern::Everything);
        }
        let (start, rest) = start(self.style, pattern)?;
        let (base, rest) = match start {
            // A bare name matches that name at any depth below the working
            // folder, as in a .gitignore.
            Start::Relative if !pattern.contains(|c| self.style.is_separator(c)) => {
                let mut segments = names_as_segments(&self.resolved_working);
                segments.push(Segment::AnyDepth);
                return glob_segments(
                    self.style,
                    self.resolved_working.root.clone(),
                    segments,
                    rest,
                );
            }
            other => (self.base(other)?, rest),
        };
        let segments = names_as_segments(&base);
        glob_segments(self.style, base.root, segments, rest)
    }
}

/// A Windows 8.3 short name: a `~` followed by a digit.
fn is_short_name(name: &str) -> bool {
    name.split('~')
        .skip(1)
        .any(|after| after.starts_with(|c: char| c.is_ascii_digit()))
}

/// Whether Windows might have made `short` for the file `long`, both folded.
/// It keeps the first letters without dots and spaces: six of them, or two
/// before a hash where many names share those. A letter it cannot keep
/// becomes `_`, or another in the machine's code page.
fn may_shorten(short: &str, long: &str) -> bool {
    let Some((stem, _)) = short.split_once('~').filter(|_| is_short_name(short)) else {
        return false;
    };
    let kept = long.chars().filter(|c| !matches!(c, '.' | ' '));
    !long.is_ascii()
        || stem
            .chars()
            .zip(kept)
            .take(2)
            .all(|(s, l)| s == '_' || s == l)
}

fn absolute_folder(style: PathStyle, path: &str) -> Option<Absolute> {
    match start(style, path)? {
        (Start::Root(root), rest) => push_names(
            style,
            Absolute {
                root,
                names: Vec::new(),
            },
            rest,
        ),
        _ => None,
    }
}

fn push_names(style: PathStyle, mut path: Absolute, rest: &str) -> Option<Absolute> {
    for name in rest.split(|c| style.is_separator(c)) {
        match name {
            "" | "." => {}
            ".." => {
                path.names.pop();
            }
            name => path.names.push(style.fold(style.trim_name(name)?)),
        }
    }
    Some(path)
}

/// The JSON form of the folders in `rules.json`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FoldersForm {
    style: PathStyle,
    working: String,
    #[serde(default)]
    additional: Vec<String>,
    home: String,
}

impl TryFrom<FoldersForm> for SessionFolders {
    type Error = FoldersError;

    fn try_from(form: FoldersForm) -> Result<Self, Self::Error> {
        Self::new(form.style, form.working, form.additional, form.home)
    }
}

impl From<SessionFolders> for FoldersForm {
    fn from(folders: SessionFolders) -> Self {
        Self {
            style: folders.style,
            working: folders.working,
            additional: folders.additional,
            home: folders.home,
        }
    }
}

/// One name of a path pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Segment {
    Name(String),
    /// A name with `*` (any run of characters) or `?` (one character).
    Glob(String),
    /// `**`: any number of names, none included.
    AnyDepth,
}

/// A path rule's pattern, made absolute against the session's folders.
///
/// `**` alone is every path. A pattern beginning with a root, a drive or
/// `~` is anchored there; one with a separator is relative to the working
/// folder; a bare name (`.env*`, `*.key`) is that name at any depth below
/// the working folder. Within a name `*` is any run of characters and `?`
/// one character; `**` as a whole name is any number of names, so `src/**`
/// is `src` and everything in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PathPattern {
    Everything,
    Under {
        root: String,
        segments: Vec<Segment>,
    },
}

fn names_as_segments(path: &Absolute) -> Vec<Segment> {
    path.names.iter().cloned().map(Segment::Name).collect()
}

fn glob_segments(
    style: PathStyle,
    root: String,
    mut segments: Vec<Segment>,
    rest: &str,
) -> Option<PathPattern> {
    for name in rest.split(|c| style.is_separator(c)) {
        match name {
            "" | "." => {}
            // `..` steps back over a name, never over a wildcard: what it
            // would cancel is not one name.
            ".." => match segments.last() {
                Some(Segment::Name(_)) => {
                    segments.pop();
                }
                Some(_) => return None,
                None => {}
            },
            "**" => {
                if segments.last() != Some(&Segment::AnyDepth) {
                    segments.push(Segment::AnyDepth);
                }
            }
            name if name.contains(['*', '?']) => segments.push(Segment::Glob(style.fold(name))),
            name => segments.push(Segment::Name(style.fold(style.trim_name(name)?))),
        }
    }
    Some(PathPattern::Under { root, segments })
}

impl PathPattern {
    /// The path the pattern begins with, up to its first wildcard, or `None`
    /// for `**` alone.
    fn folder(&self) -> Option<Absolute> {
        let Self::Under { root, segments } = self else {
            return None;
        };
        Some(Absolute {
            root: root.clone(),
            names: segments
                .iter()
                .map_while(|segment| match segment {
                    Segment::Name(name) => Some(name.clone()),
                    _ => None,
                })
                .collect(),
        })
    }

    /// `short_names`: whether a short name counts as each long one it might
    /// stand for.
    fn matches(&self, path: &Absolute, short_names: bool) -> bool {
        match self {
            Self::Everything => true,
            Self::Under { root, segments } => {
                *root == path.root && segments_match(segments, &path.names, short_names)
            }
        }
    }
}

fn segments_match(segments: &[Segment], names: &[String], short_names: bool) -> bool {
    // reachable[j]: the segments so far can consume exactly names[..j].
    let mut reachable = vec![false; names.len() + 1];
    reachable[0] = true;
    for segment in segments {
        let mut next = vec![false; names.len() + 1];
        for j in 0..=names.len() {
            if !reachable[j] {
                continue;
            }
            match segment {
                Segment::AnyDepth => next[j..].iter_mut().for_each(|r| *r = true),
                Segment::Name(name) => {
                    if names.get(j).is_some_and(|there| {
                        there == name || (short_names && may_shorten(there, name))
                    }) {
                        next[j + 1] = true;
                    }
                }
                Segment::Glob(glob) => {
                    if names.get(j).is_some_and(|name| {
                        glob_match(glob, name, true) || (short_names && is_short_name(name))
                    }) {
                        next[j + 1] = true;
                    }
                }
            }
        }
        reachable = next;
    }
    reachable[names.len()]
}

/// Whether `text` matches `pattern`, where `*` is any run of characters and,
/// with `question`, `?` is any one character.
pub(crate) fn glob_match(pattern: &str, text: &str, question: bool) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if p < pattern.len() && (pattern[p] == text[t] || (question && pattern[p] == '?')) {
            p += 1;
            t += 1;
        } else if let Some((sp, st)) = star {
            p = sp + 1;
            t = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows() -> SessionFolders {
        SessionFolders::new(
            PathStyle::Windows,
            r"C:\Users\Some One\My Project",
            vec![r"D:\Shared Notes".into()],
            r"C:\Users\Some One",
        )
        .unwrap()
    }

    fn posix() -> SessionFolders {
        SessionFolders::new(
            PathStyle::Posix,
            "/home/some one/my project",
            vec!["/srv/shared notes".into()],
            "/home/some one",
        )
        .unwrap()
    }

    fn lands(folders: &SessionFolders, path: &str) -> String {
        let Absolute { root, names } = folders.resolve(path).unwrap();
        format!("{root}|{}", names.join("|"))
    }

    fn matches(folders: &SessionFolders, pattern: &str, path: &str) -> bool {
        let pattern = folders.pattern(pattern).unwrap();
        folders.names(&pattern, &folders.resolve(path).unwrap(), false)
    }

    #[test]
    fn windows_paths_land_where_windows_puts_them() {
        let f = windows();
        assert_eq!(
            lands(&f, r"src\main.rs"),
            "c:|users|some one|my project|src|main.rs"
        );
        assert_eq!(
            lands(&f, "src/main.rs"),
            "c:|users|some one|my project|src|main.rs"
        );
        assert_eq!(lands(&f, r"C:\Users\Some One\x"), "c:|users|some one|x");
        assert_eq!(lands(&f, r"c:/USERS/some one/X"), "c:|users|some one|x");
        assert_eq!(lands(&f, r"\Windows\System32"), "c:|windows|system32");
        assert_eq!(
            lands(&f, "C:notes.txt"),
            "c:|users|some one|my project|notes.txt"
        );
        assert_eq!(lands(&f, r"~\.ssh\id_rsa"), "c:|users|some one|.ssh|id_rsa");
        assert_eq!(lands(&f, r"\\?\C:\Temp\x"), "c:|temp|x");
        assert_eq!(lands(&f, r"\\Server\Share\dir\f"), r"\\server\share|dir|f");
        assert_eq!(lands(&f, r"\\?\UNC\server\share\f"), r"\\server\share|f");
        assert_eq!(lands(&f, r"..\..\..\Windows"), "c:|windows");
        assert_eq!(lands(&f, r"C:\..\..\x"), "c:|x");
        // Windows opens `secret.env. ` and `secret.env::$DATA` as secret.env.
        assert_eq!(lands(&f, r"C:\x\secret.env. "), "c:|x|secret.env");
        assert_eq!(lands(&f, r"C:\x\secret.env::$DATA"), "c:|x|secret.env");
    }

    #[test]
    fn windows_paths_that_cannot_be_placed() {
        let f = windows();
        assert!(
            f.resolve("E:notes.txt").is_none(),
            "another drive's current folder"
        );
        assert!(f.resolve(r"\\.\PhysicalDrive0").is_none());
        assert!(f.resolve(r"\\?\Volume{x}\f").is_none());
        assert!(f.resolve(r"\\server").is_none());
        assert!(f.resolve(r"C:\x\...").is_none());
        assert!(f.resolve("a\0b").is_none());
        assert!(f.resolve(r"~\SSH~1\id_rsa").is_none(), "a short name");
        assert!(f.resolve(r"C:\PROGRA~1\x").is_none());
        assert!(f.resolve(r"src\a~1b").is_none());
        assert!(f.resolve(r"src\~\a~x").is_some(), "no digit after ~");
        assert!(
            f.resolve_from("x", None).is_none(),
            "relative with no folder"
        );
        assert!(f.resolve_from(r"C:\x", None).is_some());
        assert!(f.resolve_from(r"~\x", None).is_some());
        let cwd = f.resolve(r"D:\Shared Notes").unwrap();
        assert_eq!(
            f.resolve_from(r"a\b", Some(&cwd)),
            f.resolve(r"D:\Shared Notes\a\b")
        );
        assert_eq!(f.resolve_from(r"\x", Some(&cwd)), f.resolve(r"D:\x"));
        assert_eq!(
            f.resolve_from("D:x", Some(&cwd)),
            f.resolve(r"D:\Shared Notes\x")
        );
        assert!(f.resolve_from("C:x", Some(&cwd)).is_none());
    }

    #[test]
    fn posix_paths_land_where_they_point() {
        let f = posix();
        assert_eq!(lands(&f, "src/x.rs"), "/|home|some one|my project|src|x.rs");
        assert_eq!(lands(&f, "./a/./b/../c"), "/|home|some one|my project|a|c");
        assert_eq!(lands(&f, "/etc/passwd"), "/|etc|passwd");
        assert_eq!(lands(&f, "~/.ssh/id_rsa"), "/|home|some one|.ssh|id_rsa");
        assert_eq!(lands(&f, "~other"), "/|home|some one|my project|~other");
        assert_eq!(lands(&f, "/../../etc"), "/|etc");
        // Case and backslashes are part of a name on POSIX.
        assert_eq!(lands(&f, "/Etc/a\\b"), "/|Etc|a\\b");
        assert_eq!(
            lands(&f, "/x/PROGRA~1"),
            "/|x|PROGRA~1",
            "no short names on POSIX"
        );
    }

    #[test]
    fn folders_must_be_absolute_in_their_style() {
        let refused = |style, working: &str| {
            SessionFolders::new(style, working, Vec::new(), working).unwrap_err()
        };
        assert_eq!(
            refused(PathStyle::Windows, "relative").to_string(),
            "the working folder `relative` is not an absolute Windows path"
        );
        refused(PathStyle::Windows, "C:relative");
        refused(PathStyle::Windows, r"\no-drive");
        refused(PathStyle::Posix, r"C:\x");
        refused(PathStyle::Posix, "~/x");
        let error =
            SessionFolders::new(PathStyle::Posix, "/a", vec!["b".into()], "/h").unwrap_err();
        assert_eq!(error.role, "additional");
    }

    #[test]
    fn holds_is_inside_any_session_folder() {
        let f = windows();
        let inside = |p: &str| f.holds(&f.resolve(p).unwrap());
        assert!(inside(r"src\a.rs"));
        assert!(inside(r"C:\USERS\some one\my project"));
        assert!(inside(r"d:\shared notes\x.md"));
        assert!(!inside(r"..\other\a.rs"));
        assert!(!inside(r"C:\Users\Some One\My Project2\a"));
        assert!(!inside(r"src\..\..\a.rs"));
    }

    #[test]
    fn patterns_anchor_and_match() {
        let f = posix();
        assert!(matches(&f, "**", "/anything/at/all"));
        assert!(matches(&f, "src/**", "src/a/b.rs"));
        assert!(matches(&f, "src/**", "src"));
        assert!(!matches(&f, "src/**", "srcx/a"));
        assert!(matches(&f, "./src/*.rs", "src/a.rs"));
        assert!(!matches(&f, "./src/*.rs", "src/a/b.rs"));
        assert!(matches(&f, ".env*", ".env.local"));
        assert!(matches(&f, ".env*", "deep/down/.env"));
        assert!(!matches(&f, ".env*", "/elsewhere/.env"));
        assert!(matches(&f, "~/.ssh/**", "/home/some one/.ssh/id_rsa"));
        assert!(matches(&f, "/etc/**", "/etc/passwd"));
        assert!(matches(&f, "/etc/pass??", "/etc/passwd"));
        assert!(matches(&f, "src/**/test/*.rs", "src/a/b/test/x.rs"));
        assert!(matches(&f, "src/**/test/*.rs", "src/test/x.rs"));
        assert!(
            !matches(&f, "/Etc/**", "/etc/passwd"),
            "POSIX names keep their case"
        );
    }

    #[test]
    fn dot_dot_cannot_step_around_a_pattern() {
        let f = posix();
        assert!(matches(&f, "~/.ssh/**", "../.ssh/id_rsa"));
        assert!(matches(&f, "~/.ssh/**", "src/../../.ssh/config"));
        assert!(!matches(&f, "src/**", "src/../secret"));
        assert!(matches(&f, "src/../secret", "secret"));
        assert!(f.pattern("src/*/../x").is_none(), "`..` after a wildcard");
    }

    #[test]
    fn windows_patterns_fold_case_and_separators() {
        let f = windows();
        assert!(matches(&f, "~/.ssh/**", r"C:\USERS\SOME ONE\.SSH\id_rsa"));
        assert!(matches(&f, r"C:\Windows\**", "c:/windows/system32/x.dll"));
        assert!(matches(&f, r"\Windows\**", r"C:\Windows\x"));
        assert!(matches(&f, ".env*", r"src\.ENV.local"));
        assert!(matches(
            &f,
            r"D:\Shared Notes\**",
            r"d:\shared notes\a b\c.md"
        ));
        assert!(!matches(&f, r"D:\Shared Notes\**", r"C:\Shared Notes\x"));
        assert!(matches(&f, r"src\**", r"src\..\src\a"));
        assert!(!matches(&f, r"src\**", r"src\..\..\My Project\..\x"));
        assert!(matches(&f, r"\\server\share\**", r"\\SERVER\Share\f"));
    }

    #[test]
    fn glob_match_handles_stars_and_marks() {
        assert!(glob_match("*", "", true));
        assert!(glob_match("a*c", "abbbc", true));
        assert!(glob_match("a?c", "abc", true));
        assert!(!glob_match("a?c", "abc", false));
        assert!(glob_match("*.rs", "main.rs", true));
        assert!(!glob_match("*.rs", "main.rsx", true));
        assert!(glob_match("*a*b*", "xxaxxbxx", true));
    }
}
