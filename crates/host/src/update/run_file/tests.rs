//! The run file as a lock and a record, on a real data folder.

use floti_protocol::Knowable;
use jiff::Timestamp;

use super::*;
use crate::testkit::TestDirs;

const ME: u32 = 4100;
const OTHER: u32 = 4200;

fn alive(answer: Knowable<bool>) -> impl Fn(u32) -> Knowable<bool> {
    move |_| answer.clone()
}

#[test]
fn a_second_update_is_refused_until_the_first_is_all_done() {
    let dirs = TestDirs::new();
    // Not by the process id: a lock the OS holds needs none.
    let take = |pid| RunLock::take(&dirs.data, pid, "Starting.", &alive(Knowable::Known(false)));
    let mut first = take(OTHER).unwrap();
    let refused = take(ME).unwrap_err();
    assert!(
        matches!(refused, UpdateError::AlreadyRunning { pid: Some(OTHER) }),
        "{refused:?}"
    );
    first.end(Timestamp::now(), Ok("Done."));
    let refused = take(ME).unwrap_err();
    assert!(
        matches!(refused, UpdateError::AlreadyRunning { pid: None }),
        "the app is not open again yet: {refused:?}"
    );
    drop(first);
    let taken = take(ME).unwrap();
    assert_eq!(
        look(&dirs.data),
        Look::Running(RunRecord {
            pid: ME,
            line: "Starting.".into(),
            waiting_for_app: false
        })
    );
    drop(taken);
    assert_eq!(
        look(&dirs.data),
        Look::Absent,
        "a dropped lock removes its file"
    );
}

#[test]
fn an_earlier_flotis_run_file_refuses_too_until_its_process_has_ended() {
    let dirs = TestDirs::new();
    let record = RunRecord {
        pid: OTHER,
        line: "Downloading.".into(),
        waiting_for_app: false,
    };
    std::fs::write(
        dirs.data.join(RUN_FILE),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    // Unknown counts as running.
    for running in [Knowable::Known(true), Knowable::Unknown] {
        let refused = RunLock::take(&dirs.data, ME, "Starting.", &alive(running)).unwrap_err();
        assert!(
            matches!(refused, UpdateError::AlreadyRunning { pid: Some(OTHER) }),
            "{refused:?}"
        );
    }
    RunLock::take(&dirs.data, ME, "Starting.", &alive(Knowable::Known(false))).unwrap();
}

#[test]
fn the_app_stays_open_for_the_run_it_was_said_of_alone() {
    let dirs = TestDirs::new();
    let take = |pid| RunLock::take(&dirs.data, pid, "Starting.", &alive(Knowable::Known(true)));
    let run = take(ME).unwrap();
    assert!(!run.app_stays());
    keep_app_stays(&dirs.data, OTHER).unwrap();
    assert!(!run.app_stays());
    keep_app_stays(&dirs.data, ME).unwrap();
    assert!(run.app_stays());
    drop(run);
    assert!(!take(ME).unwrap().app_stays(), "a later run of this id");
}

#[test]
fn a_run_file_that_is_no_record_is_taken_over() {
    let dirs = TestDirs::new();
    std::fs::write(dirs.data.join(RUN_FILE), "not json").unwrap();
    assert_eq!(look(&dirs.data), Look::Unreadable);
    let taken = RunLock::take(&dirs.data, ME, "Starting.", &alive(Knowable::Known(true)));
    assert!(taken.is_ok(), "{taken:?}");
}

#[test]
fn each_step_is_kept_and_the_end_says_how_it_went() {
    let dirs = TestDirs::new();
    let mut lock =
        RunLock::take(&dirs.data, ME, "Starting.", &alive(Knowable::Known(true))).unwrap();
    lock.step("Waiting for Floti to quit.", true);
    assert_eq!(
        look(&dirs.data),
        Look::Running(RunRecord {
            pid: ME,
            line: "Waiting for Floti to quit.".into(),
            waiting_for_app: true
        })
    );
    let at = Timestamp::from_second(1_800_000_000).unwrap();
    lock.end(at, Err("Floti could not be updated. Nothing was updated."));
    assert_eq!(look(&dirs.data), Look::Absent);
    let ended = ended(&dirs.data).unwrap();
    assert_eq!(
        ended,
        EndedRecord {
            pid: ME,
            at: at.to_string(),
            ok: false,
            line: "Floti could not be updated. Nothing was updated.".into()
        }
    );
    assert_eq!(ended.ended_at(), Some(at));
}
