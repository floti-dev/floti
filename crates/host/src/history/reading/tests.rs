use std::time::{Duration, Instant};

use floti_protocol::channels::sessions::ArchiveRole;

use super::*;
use crate::testkit::TestDirs;

/// Makes a message of every line.
struct Every;

impl Gather for Every {
    fn line(&mut self, at: LineAt, _: &[u8], said: &mut Vec<ArchiveMessage>) -> Flow {
        said.push(ArchiveMessage {
            uuid: at.number.to_string(),
            role: ArchiveRole::User,
            at: 0,
            text: String::new(),
            thinking: false,
        });
        Flow::On
    }
}

fn reading_of(file: &Path) -> Reading {
    std::fs::write(file, "a line\n").unwrap();
    read_on(file, Encoding::Plain, None, || Ok(Every))
        .unwrap()
        .reading
        .unwrap()
}

#[test]
fn a_reading_is_taken_once_and_only_where_the_store_is_where_it_left_it() {
    let dirs = TestDirs::new();
    let file = dirs.root().join("record.jsonl");
    let readings = Readings::default();
    readings.keep(reading_of(&file), 7, None);
    assert!(readings.take(&file, Some(6)).is_none());
    assert!(readings.take(&file, Some(7)).is_none(), "it is gone");
    readings.keep(reading_of(&file), 7, None);
    assert!(readings.take(&file, Some(7)).is_some());
    assert!(readings.take(&file, Some(7)).is_none());
}

#[test]
fn what_has_been_quiet_is_dropped() {
    let dirs = TestDirs::new();
    let file = dirs.root().join("record.jsonl");
    let readings = Readings::default();
    let stamp = (7, None);
    readings.keep(reading_of(&file), 7, None);
    readings.fail(&file, stamp);
    readings.forget_quiet(Instant::now());
    assert!(readings.failed(&file, stamp));
    assert!(!readings.failed(&file, (8, None)), "it changed");
    readings.forget_quiet(Instant::now() + QUIET + Duration::from_secs(1));
    assert!(!readings.failed(&file, stamp));
    assert!(readings.take(&file, Some(7)).is_none());
}
