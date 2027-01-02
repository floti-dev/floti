//! `timings:wanted` and `timings:add`: how long a phone's connections and its
//! openings of a chat took, kept for a user who wants to know why one is slow.
//!
//! It is done only while there is a folder [`TIMINGS_FOLDER`] in the data
//! folder, which the user makes by hand. The host never makes it, deletes
//! nothing in it and sends nothing of it anywhere. Each timing is a line of JSON
//! in the file of its day, the user's alone, with when it was, this host's version
//! and the protocol version its client said in `hello`, which is all a client
//! says of its version. What a timing may hold is the protocol's to say
//! ([`floti_protocol::channels::timings`]): numbers and fixed words.
//!
//! A client is answered before its timings are written, with whether any are
//! kept still, and nobody waits for the writing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use floti_protocol::ProtocolVersion;
use floti_protocol::channel::Router;
use floti_protocol::channels::timings::{
    SentTiming, TIMINGS_AT_ONCE, Timing, TimingsAdd, TimingsWanted,
};
use serde::Serialize;

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature};
use crate::agent_config::time::iso;
use crate::platform::private_files::{Native, PrivateFiles};
use crate::speech::samples::size_of;
use crate::version::FLOTI_VERSION;

/// The folder that has timings kept, in the data folder.
const TIMINGS_FOLDER: &str = "phone-timings";

/// What the folder holds at most.
const MOST: u64 = 50_000_000;

pub(super) struct Timings {
    kept: Arc<Kept>,
    /// The writes, one after another.
    writes: Arc<Ordered>,
}

struct Kept {
    folder: PathBuf,
    most: u64,
    /// Whether it was logged that timings are not kept, which is said once
    /// until some are again.
    told: Mutex<bool>,
}

/// One line of a file.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Line<'a> {
    /// When it was, by this host's clock.
    at: &'a str,
    floti: &'static str,
    client_protocol: &'a str,
    #[serde(flatten)]
    timing: Timing,
}

impl Timings {
    pub fn new(data: &Path) -> Self {
        Self {
            kept: Arc::new(Kept::new(data, MOST)),
            writes: Arc::default(),
        }
    }
}

impl Kept {
    fn new(data: &Path, most: u64) -> Self {
        Self {
            folder: data.join(TIMINGS_FOLDER),
            most,
            told: Mutex::default(),
        }
    }

    fn wanted(&self) -> bool {
        self.folder.is_dir()
    }

    /// Has `timings`, which came now, written down with nobody waiting for it.
    /// Answers whether any are kept.
    fn take(
        self: Arc<Self>,
        mut timings: Vec<SentTiming>,
        from: ProtocolVersion,
        writes: &Ordered,
    ) -> bool {
        if !self.wanted() {
            return false;
        }
        timings.truncate(TIMINGS_AT_ONCE);
        let now = SystemTime::now();
        writes.spawn(move || {
            if let Some(line) = self.add(&timings, from, now) {
                log_line!("floti host: {line}");
            }
        });
        true
    }

    /// Writes `timings` down where the folder is there, and answers what is to
    /// be logged of that.
    fn add(
        &self,
        timings: &[SentTiming],
        from: ProtocolVersion,
        now: SystemTime,
    ) -> Option<String> {
        if timings.is_empty() || !self.wanted() {
            return None;
        }
        let why = self.write(timings, from, now).err();
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        let was_told = std::mem::replace(&mut *told, why.is_some());
        // The user may have taken the folder away meanwhile.
        why.filter(|_| !was_told && self.wanted())
            .map(|why| format!("timings are not kept in {TIMINGS_FOLDER}: {why}"))
    }

    fn write(
        &self,
        timings: &[SentTiming],
        from: ProtocolVersion,
        now: SystemTime,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let since = now.duration_since(UNIX_EPOCH).unwrap_or_default();
        let from = from.to_string();
        let mut days = BTreeMap::<String, Vec<u8>>::new();
        for SentTiming { ago_ms, timing } in timings {
            let was = since.saturating_sub(Duration::from_millis(u64::from(*ago_ms)));
            let at = iso(was.as_millis() as u64);
            let (day, _) = at.split_once('T').unwrap_or((&at, ""));
            let lines = days.entry(day.to_owned()).or_default();
            let line = Line {
                at: &at,
                floti: FLOTI_VERSION,
                client_protocol: &from,
                timing: *timing,
            };
            serde_json::to_writer(&mut *lines, &line)?;
            lines.push(b'\n');
        }
        let more: usize = days.values().map(Vec::len).sum();
        if size_of(&self.folder)? + more as u64 > self.most {
            return Err(format!("it holds {} MB", self.most / 1_000_000).into());
        }
        for (day, lines) in days {
            Native.append(&self.folder.join(format!("{day}.jsonl")), &lines)?;
        }
        Ok(())
    }
}

impl Feature for Timings {
    fn requests<'a>(&'a self, Caller { protocol, .. }: Caller, router: &mut Router<'a>) {
        router
            .handle_blocking::<TimingsWanted, _>(move |()| {
                let kept = Arc::clone(&self.kept);
                move || Ok(kept.wanted())
            })
            .handle_blocking::<TimingsAdd, _>(move |timings| {
                let (kept, writes) = (Arc::clone(&self.kept), Arc::clone(&self.writes));
                move || Ok(kept.take(timings, protocol, &writes))
            });
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use floti_protocol::channels::timings::{
        ConnectionSteps, ConnectionTiming, OpeningTiming, TimingNetwork, TimingWay,
    };
    use serde_json::{Value, json};

    use super::*;
    use crate::testkit::TestDirs;

    const FROM: ProtocolVersion = ProtocolVersion::new(4, 51);

    fn connection() -> Timing {
        Timing::Connection(ConnectionTiming {
            made: false,
            steps: ConnectionSteps {
                tcp: Some(30_000),
                ..ConnectionSteps::default()
            },
            bytes: 0,
            way: TimingWay::Unknown,
            network: TimingNetwork::Mobile,
        })
    }

    fn left() -> Timing {
        Timing::Opening(OpeningTiming {
            connected: true,
            had: false,
            asked_ms: Some(3),
            first_ms: None,
            whole_ms: None,
            drawn_ms: None,
            left_ms: Some(9_000),
            host_ms: None,
            bytes: None,
            way: TimingWay::Relayed,
            network: TimingNetwork::Wifi,
        })
    }

    const DAY_MS: u32 = 86_400_000;

    fn sent(ago_ms: u32, timing: Timing) -> SentTiming {
        SentTiming { ago_ms, timing }
    }

    /// 2026-10-28T20:30:53.462Z.
    fn now() -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(1_793_219_453_462)
    }

    #[test]
    fn each_timing_is_a_line_in_the_file_of_its_day_for_the_user_alone() {
        let dirs = TestDirs::new();
        let folder = dirs.data.join(TIMINGS_FOLDER);
        std::fs::create_dir(&folder).unwrap();
        let kept = Kept::new(&dirs.data, MOST);
        assert!(kept.wanted());
        let older = [sent(DAY_MS, connection()), sent(0, left())];
        assert_eq!(kept.add(&older, FROM, now()), None);
        assert_eq!(kept.add(&[sent(DAY_MS - 1_000, left())], FROM, now()), None);

        let first = folder.join("2026-10-27.jsonl");
        assert!(Native.owner_only(&first).unwrap());
        let text = std::fs::read_to_string(first).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            lines,
            [
                json!({
                    "at": "2026-10-27T20:30:53.462Z", "floti": FLOTI_VERSION,
                    "clientProtocol": "4.51", "kind": "connection", "made": false,
                    "steps": { "tcp": 30_000 }, "bytes": 0, "way": "unknown",
                    "network": "mobile",
                }),
                json!({
                    "at": "2026-10-27T20:30:54.462Z", "floti": FLOTI_VERSION,
                    "clientProtocol": "4.51", "kind": "opening", "connected": true,
                    "had": false, "askedMs": 3, "leftMs": 9_000, "way": "relayed",
                    "network": "wifi",
                }),
            ]
        );
        let second = std::fs::read_to_string(folder.join("2026-10-28.jsonl")).unwrap();
        assert_eq!(second.lines().count(), 1);
    }

    #[test]
    fn without_the_folder_none_is_wanted_or_kept_and_it_is_not_made() {
        let dirs = TestDirs::new();
        let kept = Kept::new(&dirs.data, MOST);
        assert!(!kept.wanted());
        assert_eq!(kept.add(&[sent(0, left())], FROM, now()), None);
        assert!(!dirs.data.join(TIMINGS_FOLDER).exists());
    }

    /// Outside a runtime the writes are made at once.
    #[test]
    fn what_is_added_is_answered_with_whether_timings_are_kept_still() {
        let dirs = TestDirs::new();
        let folder = dirs.data.join(TIMINGS_FOLDER);
        std::fs::create_dir(&folder).unwrap();
        let kept = Arc::new(Kept::new(&dirs.data, MOST));
        let writes = Ordered::default();
        assert!(Arc::clone(&kept).take(vec![sent(0, left())], FROM, &writes));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(!kept.take(vec![sent(0, left())], FROM, &writes));
        assert!(!folder.exists());
    }

    #[test]
    fn a_full_folder_takes_no_more_and_says_so_once() {
        let dirs = TestDirs::new();
        let folder = dirs.data.join(TIMINGS_FOLDER);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("earlier.jsonl"), [b' '; 1_000]).unwrap();
        let kept = Kept::new(&dirs.data, 1_100);
        assert!(kept.add(&[sent(0, left())], FROM, now()).is_some());
        assert_eq!(kept.add(&[sent(0, left())], FROM, now()), None);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    }
}
