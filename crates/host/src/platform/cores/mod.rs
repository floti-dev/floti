//! The processor's cores: how many there are, how many are the fast ones
//! where there are two kinds, and which share their last cache.
//!
//! Nothing calls this yet but its tests.

pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub mod records;
#[cfg(test)]
mod tests;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

use std::hash::Hash;

/// The OS's side of it.
pub trait Processors: Send + Sync {
    /// The physical cores, or `None` when the OS would not say.
    fn cores(&self) -> Option<Cores>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cores {
    pub physical: u32,
    /// How many are of the fastest kind: all of them where there is one kind.
    pub fast: Option<u32>,
    /// The cores that share each last cache.
    pub groups: Option<Vec<Group>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    pub cores: u32,
    pub fast: Option<u32>,
}

/// One physical core, as an OS describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Core<Cache> {
    /// Higher is faster.
    pub class: Option<u32>,
    /// The last cache it has, the same for the cores that share one.
    pub cache: Option<Cache>,
}

/// What `cores`, one for each physical core, come to. `None` when there are
/// none, as when nothing was read.
pub fn summarize<Cache: Eq + Hash>(cores: &[Core<Cache>]) -> Option<Cores> {
    let physical = u32::try_from(cores.len()).ok().filter(|&n| n > 0)?;
    let classes: Option<Vec<u32>> = cores.iter().map(|core| core.class).collect();
    let fastest = classes.and_then(|classes| classes.into_iter().max());
    let is_fast = |core: &Core<Cache>| u32::from(core.class == fastest);
    let fast = fastest.map(|_| cores.iter().map(is_fast).sum());

    let caches: Option<Vec<&Cache>> = cores.iter().map(|core| core.cache.as_ref()).collect();
    let groups = caches.map(|caches| {
        let mut order = std::collections::HashMap::new();
        let mut groups: Vec<Group> = Vec::new();
        for (core, cache) in cores.iter().zip(caches) {
            let at = *order.entry(cache).or_insert_with(|| {
                groups.push(Group {
                    cores: 0,
                    fast: fastest.map(|_| 0),
                });
                groups.len() - 1
            });
            groups[at].cores += 1;
            if let Some(fast) = &mut groups[at].fast {
                *fast += is_fast(core);
            }
        }
        groups
    });
    Some(Cores {
        physical,
        fast,
        groups,
    })
}

/// One of an Apple processor's kinds of core, the fastest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub cores: u32,
    /// How many of them share one level 2 cache, the last the cores of a
    /// cluster have to themselves.
    pub per_cache: Option<u32>,
}

/// An Apple processor, from what macOS says of each kind.
pub fn from_apple(levels: &[Level]) -> Option<Cores> {
    let top = u32::try_from(levels.len()).ok()?;
    let cores: Vec<Core<(u32, u32)>> = levels
        .iter()
        .zip(0..)
        .flat_map(|(level, index)| {
            (0..level.cores).map(move |core| Core {
                class: Some(top - index),
                cache: level
                    .per_cache
                    .filter(|&per| per > 0)
                    .map(|per| (index, core / per)),
            })
        })
        .collect();
    summarize(&cores)
}

/// An Intel Mac: one kind of core, and one last cache where there is one
/// processor.
pub fn from_intel_mac(physical: u32, one_cache: bool) -> Option<Cores> {
    let core = Core {
        class: Some(0),
        cache: one_cache.then_some(()),
    };
    summarize(&vec![core; physical as usize])
}
