//! Reads what Windows' `GetLogicalProcessorInformationEx` answers: records one
//! after another, each a relationship, its size and what it says. It reads
//! bytes, so it is compiled and tested on every OS, for a 64-bit computer.

use super::{Core, Cores, summarize};

const PROCESSOR_CORE: u32 = 0;
const CACHE: u32 = 2;
/// `PROCESSOR_CACHE_TYPE`'s `CacheInstruction`.
const INSTRUCTIONS: u32 = 1;
/// A `GROUP_AFFINITY`: a mask of 64 processors and the group they are in.
const AFFINITY: usize = 16;

/// The processors of a core or a cache, as groups and their masks.
type Processors = Vec<(u16, u64)>;

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The affinities of a record from `at`, whose count is just before them.
fn affinities(record: &[u8], at: usize) -> Option<Processors> {
    // Windows before 20H2 leaves the count 0 where there is one.
    let count = usize::from(short(record, at - 2)?.max(1));
    (0..count)
        .map(|index| {
            let from = at + index * AFFINITY;
            let mask = u64::from_le_bytes(record.get(from..from + 8)?.try_into().ok()?);
            Some((short(record, from + 8)?, mask))
        })
        .collect()
}

fn overlap(a: &Processors, b: &Processors) -> bool {
    a.iter()
        .any(|(group, mask)| b.iter().any(|(g, m)| g == group && m & mask != 0))
}

/// The cores the records tell of, `None` when they cannot be read.
pub fn parse(mut records: &[u8]) -> Option<Cores> {
    let mut cores: Vec<(u32, Processors)> = Vec::new();
    let mut caches: Vec<(u8, Processors)> = Vec::new();
    while !records.is_empty() {
        let size = word(records, 4)? as usize;
        let record = records.get(..size).filter(|_| size >= 8)?;
        match word(records, 0)? {
            // Flags, the efficiency class, twenty reserved bytes, the count.
            PROCESSOR_CORE => {
                let class = u32::from(*record.get(9)?);
                cores.push((class, affinities(record, 32)?));
            }
            // Level, ways, line, size, type, eighteen reserved, the count.
            CACHE if word(record, 16)? != INSTRUCTIONS => {
                caches.push((*record.get(8)?, affinities(record, 40)?));
            }
            _ => {}
        }
        records = &records[size..];
    }
    let cores: Vec<Core<usize>> = cores
        .iter()
        .map(|(class, processors)| Core {
            class: Some(*class),
            cache: caches
                .iter()
                .enumerate()
                .filter(|(_, (_, of))| overlap(of, processors))
                .max_by_key(|(_, (level, _))| *level)
                .map(|(index, _)| index),
        })
        .collect();
    summarize(&cores)
}
