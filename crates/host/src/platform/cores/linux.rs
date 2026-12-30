//! The cores on Linux, from `/sys/devices/system/cpu`. It reads files only,
//! under a root it is given, so it is compiled and tested on every OS.

use std::collections::HashSet;
use std::path::Path;

use super::{Core, Cores, Processors, summarize};

/// The Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Processors for Native {
    fn cores(&self) -> Option<Cores> {
        cores_under(Path::new("/"))
    }
}

fn read(path: &Path) -> Option<String> {
    Some(std::fs::read_to_string(path).ok()?.trim().to_owned())
}

/// The processors a list such as `0-3,8` names.
fn listed(list: &str) -> Option<Vec<u32>> {
    let mut all = Vec::new();
    for part in list.split(',').filter(|part| !part.is_empty()) {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        all.extend(first.parse::<u32>().ok()?..=last.parse().ok()?);
    }
    Some(all)
}

/// The last cache of the processor in `folder`: the highest level that holds
/// data, told apart by the processors that share it.
fn last_cache(folder: &Path) -> Option<(u32, String)> {
    std::fs::read_dir(folder.join("cache"))
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let cache = entry.path();
            if read(&cache.join("type"))? == "Instruction" {
                return None;
            }
            let level = read(&cache.join("level"))?.parse().ok()?;
            Some((level, read(&cache.join("shared_cpu_list"))?))
        })
        .max_by_key(|(level, _)| *level)
}

/// The cores the files under `root` tell of.
pub fn cores_under(root: &Path) -> Option<Cores> {
    let devices = root.join("sys/devices");
    let processors = devices.join("system/cpu");
    // An Intel processor with two kinds lists each. Elsewhere the kernel may
    // give each processor a capacity, and where it does neither there is one
    // kind.
    let fast = read(&devices.join("cpu_core/cpus"))
        .filter(|_| devices.join("cpu_atom/cpus").is_file())
        .and_then(|list| listed(&list));
    let mut seen = HashSet::new();
    let mut cores = Vec::new();
    for processor in listed(&read(&processors.join("online"))?)? {
        let folder = processors.join(format!("cpu{processor}"));
        let topology = folder.join("topology");
        // The processors of one core, by either of the file's names.
        let siblings = read(&topology.join("core_cpus_list"))
            .or_else(|| read(&topology.join("thread_siblings_list")))?;
        if !seen.insert(siblings) {
            continue;
        }
        let class = match &fast {
            Some(fast) => u32::from(fast.contains(&processor)),
            None => read(&folder.join("cpu_capacity"))
                .and_then(|capacity| capacity.parse().ok())
                .unwrap_or(0),
        };
        cores.push(Core {
            class: Some(class),
            cache: last_cache(&folder),
        });
    }
    summarize(&cores)
}
