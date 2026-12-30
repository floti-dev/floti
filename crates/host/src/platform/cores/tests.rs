use std::path::Path;

use super::{Group, Level, Native, Processors, from_apple, from_intel_mac, linux, records};
use crate::testkit::TestDirs;

fn group(cores: u32, fast: u32) -> Group {
    Group {
        cores,
        fast: Some(fast),
    }
}

#[test]
fn this_computer_has_cores() {
    let cores = Native.cores().expect("the OS says");
    assert!(cores.physical > 0);
    assert!(cores.fast.is_none_or(|fast| fast <= cores.physical));
    if let Some(groups) = cores.groups {
        let grouped: u32 = groups.iter().map(|group| group.cores).sum();
        assert_eq!(grouped, cores.physical);
    }
}

/// A record of Windows' answer: `head` from its ninth byte, then the count of
/// affinities and one of them for group 0.
fn record(relationship: u32, head: &[u8], count_at: usize, mask: u64) -> Vec<u8> {
    let size = count_at + 2 + 16;
    let mut bytes = vec![0; size];
    bytes[..4].copy_from_slice(&relationship.to_le_bytes());
    bytes[4..8].copy_from_slice(&(size as u32).to_le_bytes());
    bytes[8..8 + head.len()].copy_from_slice(head);
    bytes[count_at..count_at + 2].copy_from_slice(&1u16.to_le_bytes());
    bytes[count_at + 2..count_at + 10].copy_from_slice(&mask.to_le_bytes());
    bytes
}

fn core(class: u8, mask: u64) -> Vec<u8> {
    record(0, &[0, class], 30, mask)
}

fn cache(level: u8, kind: u32, mask: u64) -> Vec<u8> {
    let mut head = [0; 12];
    head[0] = level;
    head[8..].copy_from_slice(&kind.to_le_bytes());
    record(2, &head, 38, mask)
}

#[test]
fn windows_records_give_kinds_and_shared_caches() {
    // Two fast cores of two processors each, and two slow ones which share a
    // level 2 cache and have no level 3.
    let answer = [
        core(1, 0b11),
        core(1, 0b1100),
        core(0, 0b1_0000),
        core(0, 0b10_0000),
        cache(3, 0, 0b1111),
        cache(2, 0, 0b11),
        cache(2, 0, 0b1100),
        cache(2, 0, 0b11_0000),
        cache(4, 1, 0b11_1111),
    ]
    .concat();
    let cores = records::parse(&answer).unwrap();
    assert_eq!((cores.physical, cores.fast), (4, Some(2)));
    assert_eq!(cores.groups.unwrap(), [group(2, 2), group(2, 0)]);
    assert_eq!(records::parse(&answer[..answer.len() - 1]), None);
    assert_eq!(records::parse(&[]), None);
}

#[test]
fn an_apple_processors_clusters_and_an_intel_macs_one_cache() {
    let levels = [
        Level {
            cores: 8,
            per_cache: Some(4),
        },
        Level {
            cores: 4,
            per_cache: Some(4),
        },
    ];
    let cores = from_apple(&levels).unwrap();
    assert_eq!((cores.physical, cores.fast), (12, Some(8)));
    assert_eq!(
        cores.groups.unwrap(),
        [group(4, 4), group(4, 4), group(4, 0)]
    );
    let intel = from_intel_mac(6, true).unwrap();
    assert_eq!(
        (intel.fast, intel.groups),
        (Some(6), Some(vec![group(6, 6)]))
    );
    assert_eq!(from_intel_mac(6, false).unwrap().groups, None);
    assert_eq!(from_apple(&[]), None);
}

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("{text}\n")).unwrap();
}

#[test]
fn linux_counts_each_core_once_with_its_kind_and_last_cache() {
    let dirs = TestDirs::new();
    let root = dirs.root();
    assert_eq!(linux::cores_under(root), None);
    let cpu = "sys/devices/system/cpu";
    put(root, &format!("{cpu}/online"), "0-3");
    // One fast core of two processors, two slow ones.
    for (processor, siblings, shared) in [
        (0, "0-1", "0-1"),
        (1, "0-1", "0-1"),
        (2, "2", "2-3"),
        (3, "3", "2-3"),
    ] {
        let at = format!("{cpu}/cpu{processor}");
        put(
            root,
            &format!("{at}/topology/thread_siblings_list"),
            siblings,
        );
        for (index, level, kind, list) in [
            (0, "1", "Instruction", siblings),
            (1, "2", "Unified", shared),
        ] {
            let cache = format!("{at}/cache/index{index}");
            put(root, &format!("{cache}/level"), level);
            put(root, &format!("{cache}/type"), kind);
            put(root, &format!("{cache}/shared_cpu_list"), list);
        }
    }
    let one_kind = linux::cores_under(root).unwrap();
    assert_eq!((one_kind.physical, one_kind.fast), (3, Some(3)));
    assert_eq!(one_kind.groups.unwrap(), [group(1, 1), group(2, 2)]);

    put(root, "sys/devices/cpu_core/cpus", "0-1");
    put(root, "sys/devices/cpu_atom/cpus", "2-3");
    let two = linux::cores_under(root).unwrap();
    assert_eq!(two.fast, Some(1));
    assert_eq!(two.groups.unwrap(), [group(1, 1), group(2, 0)]);
}
