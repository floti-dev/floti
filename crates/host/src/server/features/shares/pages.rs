//! The artifacts' links in the book: one share for each reach, of the host's
//! own listener for it, up while any artifact is linked there.
//!
//! What is linked is kept by the artifacts' book ([`Pages`]) and not here, so
//! it lasts through a restart, and through the setting going off and on: what
//! a [`Front`] does is follow it. Unlike a server's, a public one is made
//! again after it ended, until somebody stops it.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::{Arc, Weak};

use floti_protocol::channels::shares::{ArtifactShare, ArtifactShareLink, SharePhase};
use tokio::sync::watch;

use super::book::{CHECK_EVERY, Link, Over, SETTLES};
use super::{Reach, ShareAsker};
use crate::server::features::artifacts::{self, ArtifactBook, Door};

/// The port the artifacts on the tailnet are shared at, or the first free one
/// after it: one no development server starts at.
pub(super) const TAILNET_PORT: u16 = 7440;

/// How many ports after it are tried.
pub(super) const TAILNET_PORTS: u16 = 100;

/// The artifacts and their links, as the book reaches them. Every call but
/// [`Self::moved`] and [`Self::open`] blocks.
pub(super) trait Pages: Send + Sync {
    /// Heard whenever the links may be others.
    fn moved(&self) -> watch::Receiver<()>;

    fn links(&self) -> Result<Vec<artifacts::ArtifactLink>, String>;

    /// Whether there is such an artifact, or the sentence saying there is not.
    fn has(&self, artifact: &str) -> Result<(), String>;

    /// Gives `artifact` a link unless it has one.
    fn link(&self, artifact: &str, reach: Reach, port: u16, by: ShareAsker) -> Result<(), String>;

    /// Ends its link for `reach`, or both, for good, and says whether there
    /// was one. An artifact that is not there is refused.
    fn unlink(&self, artifact: &str, reach: Option<Reach>) -> Result<bool, String>;

    /// Serves what is linked for `reach` to whoever asks for it by `name`.
    fn open(&self, reach: Reach, name: &str) -> io::Result<Door>;
}

/// Weakly: the artifacts hold the host's store, which is closed while what
/// shares them may still be held.
impl Pages for Weak<ArtifactBook> {
    fn moved(&self) -> watch::Receiver<()> {
        self.upgrade()
            .map_or_else(|| watch::channel(()).1, |book| book.links_moved())
    }

    fn links(&self) -> Result<Vec<artifacts::ArtifactLink>, String> {
        there(self)?.links()
    }

    fn has(&self, artifact: &str) -> Result<(), String> {
        there(self)?.has(artifact)
    }

    fn link(&self, artifact: &str, reach: Reach, port: u16, by: ShareAsker) -> Result<(), String> {
        there(self)?.link(artifact, reach, port, by)
    }

    fn unlink(&self, artifact: &str, reach: Option<Reach>) -> Result<bool, String> {
        there(self)?.unlink(artifact, reach)
    }

    fn open(&self, reach: Reach, name: &str) -> io::Result<Door> {
        artifacts::open_door(Weak::clone(self), reach, name)
    }
}

fn there(book: &Weak<ArtifactBook>) -> Result<Arc<ArtifactBook>, String> {
    book.upgrade()
        .ok_or_else(|| "The host is stopping.".to_owned())
}

/// The share of the artifacts linked for one reach.
#[derive(Default)]
pub(super) struct Front {
    /// The port their addresses name, while any is linked.
    pub port: Option<u16>,
    /// The listener it leads to, which what leads there holds too.
    pub door: Option<Arc<Door>>,
    pub link: Link,
    /// The look at which it was up.
    pub up_at: u64,
    /// The look from which it is tried again.
    pub not_before: u64,
    /// Whether the last try failed.
    pub failed: bool,
    /// Why it is not tried now, as one sentence.
    pub held_up: Option<String>,
}

impl Front {
    /// Another program has its port, or had it at the last look.
    pub fn hold_up(&mut self) {
        self.held_up = self
            .port
            .map(|port| format!("Port {port} is in use on this computer."));
    }

    /// It came to nothing at look `looks`, and is tried again later.
    pub fn fail(&mut self, looks: u64) {
        self.failed = true;
        self.not_before = looks + CHECK_EVERY;
    }

    /// Asked for again, it is tried again.
    pub fn try_again(&mut self) {
        self.failed = false;
        self.not_before = 0;
    }

    pub fn is_starting(&self) -> bool {
        self.port.is_some()
            && !self.failed
            && self.held_up.is_none()
            && !matches!(self.link, Link::Up(..))
    }

    /// The link named `id` behind it, as clients are told of it.
    fn told(&self, id: &str, by: ShareAsker, name: Option<&str>, looks: u64) -> ArtifactShareLink {
        let base = name.and_then(|name| self.link.address(name));
        let phase = if base.is_some() {
            SharePhase::Shared
        } else if name.is_some() && self.is_starting() {
            SharePhase::Starting
        } else {
            SharePhase::Failed
        };
        ArtifactShareLink {
            phase,
            settling: base.is_some() && looks < self.up_at + SETTLES,
            address: base.map(|base| format!("{base}/{id}/")),
            asked_by: by,
            problem: self
                .held_up
                .clone()
                .filter(|_| phase == SharePhase::Failed && name.is_some()),
            allow_at: None,
        }
    }
}

/// A public link agents asked for that is not kept yet: it is once it is up,
/// so that an ask which ends before that leaves nothing.
pub(super) struct Pending {
    pub by: ShareAsker,
    pub port: u16,
    /// The asks it is for, by their count.
    pub asks: Vec<u64>,
}

/// The fronts, with what is linked.
pub(super) struct Fronts {
    pub kept: Arc<dyn Pages>,
    pub links: Vec<artifacts::ArtifactLink>,
    pub tailnet: Front,
    pub public: Front,
    /// The public links on their way to being kept, by artifact.
    pub pending: BTreeMap<String, Pending>,
    /// The asks that made a public link which is kept, by artifact: one that
    /// is taken back by all of them goes.
    pub made: BTreeMap<String, Vec<u64>>,
    /// Why an artifact has no public link, after an ask that came to nothing.
    pub refused: BTreeMap<String, Over>,
    /// When the public link of an artifact was last stopped, by an ask's
    /// count.
    pub called_off: BTreeMap<String, u64>,
}

impl Fronts {
    pub fn new(kept: Arc<dyn Pages>) -> Self {
        Self {
            kept,
            links: Vec::new(),
            tailnet: Front::default(),
            public: Front::default(),
            pending: BTreeMap::new(),
            made: BTreeMap::new(),
            refused: BTreeMap::new(),
            called_off: BTreeMap::new(),
        }
    }

    pub fn of(&mut self, reach: Reach) -> &mut Front {
        match reach {
            Reach::Tailnet => &mut self.tailnet,
            Reach::Public => &mut self.public,
        }
    }

    pub fn has(&self, artifact: &str, reach: Reach) -> bool {
        self.links
            .iter()
            .any(|link| link.artifact == artifact && link.reach == reach)
    }

    /// The ports the links' addresses name, up or not: nobody else gets them.
    pub fn ports(&self) -> impl Iterator<Item = u16> + '_ {
        [&self.tailnet, &self.public]
            .into_iter()
            .filter_map(|front| front.port)
    }

    /// Takes what is linked now.
    pub fn follow(&mut self, links: Vec<artifacts::ArtifactLink>) {
        self.links = links;
        for reach in Reach::BOTH {
            let port = self
                .links
                .iter()
                .find(|link| link.reach == reach)
                .map(|link| link.port)
                .or_else(|| {
                    let mut pending = self.pending.values().filter(|_| reach == Reach::Public);
                    pending.next().map(|pending| pending.port)
                });
            let front = self.of(reach);
            if front.port != port {
                front.port = port;
                front.failed = false;
                front.held_up = None;
                front.not_before = 0;
            }
        }
    }

    /// Each artifact that is linked, or was asked to be, under `name` while
    /// anything can be shared.
    pub fn told(&self, name: Option<&str>, looks: u64) -> Vec<ArtifactShare> {
        let artifacts: BTreeSet<&String> = self
            .links
            .iter()
            .map(|link| &link.artifact)
            .chain(self.pending.keys())
            .chain(self.refused.keys())
            .collect();
        artifacts
            .into_iter()
            .map(|artifact| {
                let link = |reach, front: &Front| {
                    self.links
                        .iter()
                        .find(|link| link.artifact == *artifact && link.reach == reach)
                        .map(|link| front.told(&link.id, link.by, name, looks))
                };
                ArtifactShare {
                    artifact: artifact.clone(),
                    tailnet: link(Reach::Tailnet, &self.tailnet),
                    public: link(Reach::Public, &self.public)
                        .or_else(|| {
                            let pending = self.pending.get(artifact)?;
                            let mut link = self.public.told("", pending.by, name, looks);
                            // Up, it is told once it is kept, with its address.
                            if link.phase == SharePhase::Shared {
                                link.phase = SharePhase::Starting;
                                link.address = None;
                                link.settling = false;
                            }
                            Some(link)
                        })
                        .or_else(|| {
                            self.refused.get(artifact).map(|over| ArtifactShareLink {
                                phase: SharePhase::Private,
                                address: None,
                                asked_by: over.asked,
                                problem: over.problem.clone(),
                                allow_at: over.allow_at.clone(),
                                settling: false,
                            })
                        }),
                }
            })
            .collect()
    }
}
