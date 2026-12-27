//! Notes and documents, and the note write: what `content:*` serves.
//!
//! - [`kinds`]: how a file opens, decided by its name.
//! - [`tree`]: the readable files of a scope, which wikilinks resolve against
//!   and search reads.
//! - [`search`]: the full-text search over them.
//! - [`guard`]: which paths a note save may write.
//! - [`artifact`]: the addresses a sandboxed frame loads an HTML artifact
//!   from.
//!
//! Every request names a scope, a folder the host knows ([`KnownRoots`]): a
//! workspace, a project, a profile's root or overlay, or a hosted session's
//! working directory. What is searched, saved or put back must lie inside
//! one, and any other is refused with the sentence the Files view uses. One
//! file is read wherever it is ([`Readable`]): in no known folder it has no
//! versions, and its links are looked for in its own folder alone. The scopes
//! offered are the same folders but the sessions': a session's folder is
//! reachable, not advertised.
//!
//! A file's text never waits for what is round it: walking a scope takes as
//! long as the scope is large. [`document`](ContentService::document) answers
//! with the links it can resolve and the code it can colour from memory, and
//! [`render`](ContentService::render) of the same text, which waits, answers
//! the rest.

pub mod artifact;
pub mod guard;
pub mod kinds;
pub mod search;
pub mod tree;

#[cfg(test)]
mod testing;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use floti_protocol::channels::workspace::{
    ARTIFACT_PIECE_LEN, ArtifactLink, ConfigScopeKind, ConfigSnapshotMeta, ContentDocument,
    ContentFile, ContentFileKind, ContentScope, ContentSearchResult, RenderedMarkdown,
    WriteConfigRequest, WriteConfigResult,
};

use self::artifact::{ArtifactPiece, ArtifactResponse, Artifacts, artifact_wikilinks, linked_from};
use self::guard::{ContentGuard, rebuilt_below};
use self::search::{ContentCorpus, MAX_HITS, build_corpus, corpus_is_current, search_corpus};
use self::tree::{ContentTree, content_scope, describe_opened, read_content_tree, read_folder};
use crate::agent_config::{
    AgentConfigFolders, SnapshotWriter, normalize, read_opened, snapshot_key, snapshots,
};
use crate::store::Store;
use crate::workspace::files::view::FILE_VIEW_MAX_BYTES;
use crate::workspace::reading::Readable;
use crate::workspace::render::wikilinks::{Around, IndexedFile, OnDisk, WikiIndex, parse_wikilink};
use crate::workspace::render::{render_at_once, render_note};
use crate::workspace::roots::{self, KnownRoot, KnownRoots, RootKind};

/// How long a scope's tree is trusted before a fresh request walks it again.
const TREE_TTL: Duration = Duration::from_secs(30);

/// A scope's walk, its wikilink index, and its search corpus once a search
/// has asked for one: a scope is opened far more often than it is searched.
struct ScopeCache {
    tree: ContentTree,
    index: Arc<WikiIndex>,
    corpus: Mutex<Option<Arc<ContentCorpus>>>,
    built_at: Instant,
}

impl ScopeCache {
    fn is_fresh(&self) -> bool {
        self.built_at.elapsed() < TREE_TTL
    }
}

/// What is known of one scope since the last save in it.
#[derive(Default)]
struct ScopeSlot {
    /// Held while the scope is walked, so whoever asks meanwhile waits for
    /// that walk rather than starting another.
    walking: Mutex<()>,
    walked: Mutex<Option<Arc<ScopeCache>>>,
    /// The index from before the save: old, and better than none.
    before: Arc<WikiIndex>,
}

impl ScopeSlot {
    fn walked(&self) -> Option<Arc<ScopeCache>> {
        lock(&self.walked).clone()
    }

    /// The newest index there is without waiting.
    fn at_hand(&self) -> Arc<WikiIndex> {
        self.walked()
            .map_or_else(|| Arc::clone(&self.before), |it| Arc::clone(&it.index))
    }
}

/// How much of a folder a walk lists.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Reach {
    /// A known scope.
    Scope,
    /// The files right in it: what is beside a note.
    Folder,
}

/// The indexes a note's links are looked for in: of the files beside it, and
/// of the scope it is in.
struct Indexes {
    own: Arc<WikiIndex>,
    scope: Arc<WikiIndex>,
}

/// A file to read, and the known scope it is in, or `None` for one in none.
struct Placed {
    scope: Option<ContentScope>,
    path: PathBuf,
}

impl Placed {
    /// The folder the file stands in, as a scope.
    fn folder(&self) -> ContentScope {
        let folder = self.path.parent().unwrap_or(&self.path);
        content_scope(folder, ConfigScopeKind::Project, None)
    }

    /// The indexes `index` answers for the file. Where the scope's does not
    /// list it, the files beside it are not in there either.
    fn indexes(&self, index: impl Fn(Reach, &ContentScope) -> Arc<WikiIndex>) -> Indexes {
        let scope = self.scope.as_ref().map(|scope| index(Reach::Scope, scope));
        let own = scope
            .clone()
            .filter(|scope| scope.lists(&self.path.display().to_string()))
            .unwrap_or_else(|| index(Reach::Folder, &self.folder()));
        Indexes {
            scope: scope.unwrap_or_else(|| Arc::clone(&own)),
            own,
        }
    }
}

/// The content of every known scope, and of one file anywhere.
pub struct ContentService {
    store: Arc<Mutex<Store>>,
    reading: Arc<Readable>,
    roots: Arc<KnownRoots>,
    guard: ContentGuard,
    slots: Mutex<HashMap<(Reach, String), Arc<ScopeSlot>>>,
    artifacts: Artifacts,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn scope_of(root: &KnownRoot) -> ContentScope {
    let kind = match root.kind {
        RootKind::Workspace => ConfigScopeKind::Workspace,
        RootKind::Project | RootKind::Profile | RootKind::Session => ConfigScopeKind::Project,
    };
    content_scope(&root.path, kind, root.name.as_deref())
}

impl ContentService {
    /// The content `reading` lets be opened, its versions in `store`. Nothing at or under
    /// `agent_config` is written.
    pub fn new(
        store: Arc<Mutex<Store>>,
        reading: Arc<Readable>,
        agent_config: Arc<AgentConfigFolders>,
    ) -> Self {
        Self {
            store,
            roots: Arc::clone(reading.roots()),
            guard: ContentGuard::new(agent_config),
            slots: Mutex::new(HashMap::new()),
            artifacts: Artifacts::new(Arc::clone(&reading)),
            reading,
        }
    }

    /// Every scope a client can open: workspaces, then projects, then each
    /// profile's root and overlays. The agent's own config folder is not one:
    /// nobody keeps notes there, and walking it means walking transcripts.
    pub fn scopes(&self) -> Result<Vec<ContentScope>, String> {
        let all = self.roots.all().map_err(|err| err.to_string())?;
        Ok(all
            .iter()
            .filter(|root| root.kind != RootKind::Session)
            .map(scope_of)
            .collect())
    }

    /// The known scope `scope_path` names, or the refusal.
    fn scope(&self, scope_path: &str) -> Result<ContentScope, String> {
        self.roots.known(scope_path).map(|root| scope_of(&root))
    }

    /// `path` as part of `scope_path` where that is a known scope with it
    /// inside, or else of the deepest known folder it is spelled under, or of
    /// none.
    fn placed(&self, scope_path: &str, path: &str) -> Result<Placed, String> {
        let path = self.reading.allowed(Path::new(path))?;
        let asked = self
            .roots
            .known(scope_path)
            .ok()
            .filter(|root| rebuilt_below(&root.path, &path).is_some());
        let known = match asked {
            Some(root) => Some(root),
            None => self.roots.spelled(&path)?,
        };
        let Some(root) = known else {
            return Ok(Placed { scope: None, path });
        };
        let scope = scope_of(&root);
        Ok(Placed {
            path: rebuilt_below(Path::new(&scope.path), &path).unwrap_or(path),
            scope: Some(scope),
        })
    }

    fn slot(&self, reach: Reach, id: &str) -> Arc<ScopeSlot> {
        Arc::clone(lock(&self.slots).entry((reach, id.to_owned())).or_default())
    }

    /// Answers `ask` with everything `placed` links to looked for: its folders
    /// are walked when they have to be, and the disk is looked at.
    fn looking<T>(&self, placed: &Placed, ask: impl FnOnce(&Around<'_>) -> T) -> T {
        let indexes = placed.indexes(|reach, scope| Arc::clone(&self.cached(reach, scope).index));
        ask(&Around {
            path: Some(&placed.path.display().to_string()),
            own: Some(&indexes.own),
            scope: Some(&indexes.scope),
            look: Some(&|path| self.look(path)),
        })
    }

    /// What is at `path`, where Floti may open it.
    fn look(&self, path: &Path) -> Option<OnDisk> {
        let path = self.reading.allowed(path).ok()?;
        let meta = std::fs::metadata(&path).ok()?;
        (meta.is_file() || meta.is_dir()).then(|| OnDisk {
            is_folder: meta.is_dir(),
            path,
        })
    }

    fn cached(&self, reach: Reach, scope: &ContentScope) -> Arc<ScopeCache> {
        let id = roots::key(Path::new(&scope.path));
        let slot = self.slot(reach, &id);
        if let Some(walked) = slot.walked().filter(|walked| walked.is_fresh()) {
            return walked;
        }
        let _walking = lock(&slot.walking);
        let existing = slot.walked();
        if let Some(walked) = existing.as_ref().filter(|walked| walked.is_fresh()) {
            return Arc::clone(walked);
        }

        let tree = match reach {
            Reach::Scope => read_content_tree(scope),
            Reach::Folder => read_folder(scope),
        };
        let index = WikiIndex::build(tree.files.iter().map(|file| IndexedFile {
            path: &file.path,
            rel_path: &file.rel_path,
            slug: &file.slug,
            name: tree.names.get(&file.path).map(String::as_str),
        }));
        // A corpus still current for the new walk is kept.
        let corpus = existing.and_then(|old| {
            lock(&old.corpus)
                .clone()
                .filter(|corpus| corpus_is_current(corpus, &id, &tree.files))
        });
        let entry = Arc::new(ScopeCache {
            tree,
            index: Arc::new(index),
            corpus: Mutex::new(corpus),
            built_at: Instant::now(),
        });
        *lock(&slot.walked) = Some(Arc::clone(&entry));
        entry
    }

    /// Drops what is cached of every scope `path` lies in but its index: a
    /// save changes the tree's mtimes, the corpus and perhaps what a wikilink
    /// resolves to. A walk under way answers those who wait for it and nobody
    /// after.
    fn invalidate(&self, path: &Path) {
        let touched = roots::key(&normalize(path));
        for ((_, id), slot) in lock(&self.slots).iter_mut() {
            if touched.starts_with(id.as_str()) {
                *slot = Arc::new(ScopeSlot {
                    before: slot.at_hand(),
                    ..ScopeSlot::default()
                });
            }
        }
    }

    /// A file, its bytes, and for markdown what it renders to at once: a
    /// `[[link]]` nothing at hand answers is unresolved and not called broken,
    /// a link to a file has the path it spells, and code in a language not
    /// used yet is plain. [`render`](Self::render) answers all three.
    pub fn document(&self, scope_path: &str, path: &str) -> Result<ContentDocument, String> {
        let placed = self.placed(scope_path, path)?;
        let absolute = &placed.path;
        if let Ok(meta) = std::fs::metadata(absolute) {
            // Opening a pipe can wait for ever.
            if !meta.is_file() {
                return Err(format!("{} is not a file.", absolute.display()));
            }
            if meta.len() > FILE_VIEW_MAX_BYTES {
                return Err(format!("{} is over 5 MB.", absolute.display()));
            }
        }
        let content = read_opened(absolute, self.reading.open(absolute)?);
        let file = match &placed.scope {
            Some(scope) => describe_opened(Path::new(&scope.path), absolute, &content),
            None => ContentFile {
                rel_path: absolute.display().to_string(),
                ..describe_opened(absolute.parent().unwrap_or(absolute), absolute, &content)
            },
        };
        let missing = (!content.exists).then(|| "That file is not there any more.".to_owned());
        if file.kind != ContentFileKind::Markdown || content.binary || !content.exists {
            return Ok(ContentDocument {
                file,
                content,
                rendered: None,
                error: missing,
            });
        }
        let indexes = placed.indexes(|reach, scope| {
            self.slot(reach, &roots::key(Path::new(&scope.path)))
                .at_hand()
        });
        let around = Around {
            path: Some(&file.path),
            own: Some(&indexes.own),
            scope: Some(&indexes.scope),
            look: None,
        };
        let rendered = render_at_once(&content.content, &around);
        Ok(ContentDocument {
            file,
            content,
            rendered: Some(rendered),
            error: None,
        })
    }

    /// Renders `source` as the text of `path`, a draft that is not on disk yet
    /// included, with its links looked for and its code coloured.
    pub fn render(
        &self,
        scope_path: &str,
        path: &str,
        source: &str,
    ) -> Result<RenderedMarkdown, String> {
        let placed = self.placed(scope_path, path)?;
        Ok(self.looking(&placed, |around| render_note(source, around)))
    }

    pub fn search(&self, scope_path: &str, query: &str) -> Result<ContentSearchResult, String> {
        let scope = self.scope(scope_path)?;
        let entry = self.cached(Reach::Scope, &scope);
        let (corpus, cold) = {
            let mut held = lock(&entry.corpus);
            match &*held {
                Some(corpus) => (Arc::clone(corpus), false),
                None => {
                    let id = roots::key(Path::new(&scope.path));
                    let built = Arc::new(build_corpus(&id, &entry.tree.files));
                    *held = Some(Arc::clone(&built));
                    (built, true)
                }
            }
        };
        Ok(search_corpus(&corpus, query, cold, MAX_HITS))
    }

    /// Saves a note through the snapshot-first writer: snapshot first, a
    /// conflict when the file moved, and the content guard's refusals.
    pub fn write(&self, request: &WriteConfigRequest) -> Result<WriteConfigResult, String> {
        let scope = self.scope(&request.scope_path)?;
        let base = Path::new(&scope.path);
        self.guard.check(base, Path::new(&request.path))?;
        let absolute = rebuilt_below(base, Path::new(&request.path))
            .ok_or_else(|| format!("{} is not inside {}.", request.path, scope.path))?;
        let request = WriteConfigRequest {
            scope_path: scope.path.clone(),
            path: absolute.display().to_string(),
            ..request.clone()
        };
        let result = {
            let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            SnapshotWriter::new(store.connection(), &self.guard).write(&request)?
        };
        if result.ok && !result.unchanged {
            self.invalidate(&absolute);
        }
        Ok(result)
    }

    /// One note's versions, newest first.
    pub fn snapshots(
        &self,
        scope_path: &str,
        path: &str,
    ) -> Result<Vec<ConfigSnapshotMeta>, String> {
        let Placed {
            scope: Some(scope),
            path: absolute,
        } = self.placed(scope_path, path)?
        else {
            return Ok(Vec::new());
        };
        let base = Path::new(&scope.path);
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        snapshots::list(
            store.connection(),
            &normalize(base).display().to_string(),
            &snapshot_key(base, &absolute),
        )
    }

    /// Puts a version back, after a snapshot of what is there now. The
    /// version's scope must still be one the host knows.
    pub fn restore(&self, id: u64, path: &str) -> Result<WriteConfigResult, String> {
        // Read and released before the scope is checked: the known roots
        // read the same store.
        let version = {
            let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            snapshots::read(store.connection(), id)?
        };
        let target = match version {
            Some(snapshot) => {
                let scope = self.scope(&snapshot.meta.scope_path)?;
                let base = Path::new(&scope.path);
                self.guard.check(base, Path::new(path))?;
                rebuilt_below(base, Path::new(path))
                    .ok_or_else(|| format!("{path} is not inside {}.", scope.path))?
            }
            // The writer answers a version that is gone.
            None => PathBuf::from(path),
        };
        let result = {
            let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            SnapshotWriter::new(store.connection(), &self.guard).restore(id, &target)?
        };
        if result.ok && !result.unchanged {
            self.invalidate(&target);
        }
        Ok(result)
    }

    /// Mints the address a sandboxed frame loads `path` from, pinned to its
    /// folder, with the wikilinks it carries resolved against the scope. One
    /// that carries none does not wait for the scope.
    pub fn artifact(&self, scope_path: &str, path: &str) -> Result<ArtifactLink, String> {
        let placed = self.placed(scope_path, path)?;
        let absolute = &placed.path;
        if !absolute.is_file() {
            return Err(format!(
                "{} is not a file Floti can open.",
                absolute.display()
            ));
        }
        let links = match self.reading.open(absolute)? {
            Ok(file) => linked_from(file),
            Err(_) => Vec::new(),
        };
        let links = if links.is_empty() {
            Vec::new()
        } else {
            self.looking(&placed, |around| artifact_wikilinks(around, links))
        };
        Ok(self.artifacts.mint(absolute, links))
    }

    /// What an artifact address answers. A frame's loads reach the host
    /// through the client, which hands each address to
    /// [`serve_artifact_piece`](Self::serve_artifact_piece) over
    /// `content:artifactBytes`; this is the same answer whole.
    pub fn serve_artifact(&self, url: &str) -> ArtifactResponse {
        self.artifacts.serve(url)
    }

    /// What an artifact address answers from `offset` on, at most
    /// [`ARTIFACT_PIECE_LEN`] bytes of it, with the same refusals as
    /// [`serve_artifact`](Self::serve_artifact).
    pub fn serve_artifact_piece(&self, url: &str, offset: u64) -> ArtifactPiece {
        self.artifacts.serve_piece(url, offset, ARTIFACT_PIECE_LEN)
    }

    /// The file a `[[wikilink]]` an artifact's frame clicked names, preferring
    /// one beside the artifact.
    pub fn wikilink(
        &self,
        scope_path: &str,
        target: &str,
        from: &str,
    ) -> Result<Option<String>, String> {
        let placed = self.placed(scope_path, from)?;
        let link = parse_wikilink(target, false);
        Ok(self.looking(&placed, |around| around.resolve(&link)))
    }
}

#[cfg(test)]
mod tests;
