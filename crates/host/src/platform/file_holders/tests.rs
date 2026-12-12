use std::fs::File;

use floti_protocol::Knowable;

use super::{FileHolders, Native, proc_locks_holders};
use crate::testkit::TestDirs;

#[test]
fn proc_locks_names_the_holders_of_one_file_by_device_and_inode() {
    // As Linux 6.8 prints it: a flock, its waiter, a POSIX lock, an open file
    // description's lock with no pid, and a lock on another file.
    let text = "\
1: FLOCK  ADVISORY  WRITE 4068 08:01:5678 0 EOF
1: -> FLOCK  ADVISORY  WRITE 4100 08:01:5678 0 EOF
2: POSIX  ADVISORY  READ 4200 08:01:5678 0 EOF
3: OFDLCK ADVISORY  WRITE -1 08:01:5678 0 EOF
4: FLOCK  ADVISORY  WRITE 4300 08:01:9999 0 EOF
5: FLOCK  ADVISORY  WRITE 4400 fd:01:5678 0 EOF
6: FLOCK  ADVISORY  WRITE 4068 08:01:5678 0 EOF
not a line
";
    assert_eq!(proc_locks_holders(text, (8, 1), 5678), [4068, 4200]);
    assert_eq!(proc_locks_holders(text, (0xfd, 1), 5678), [4400]);
    assert!(proc_locks_holders(text, (8, 1), 1).is_empty());
    assert!(proc_locks_holders("", (8, 1), 5678).is_empty());
}

/// On Windows and Linux a file this process holds names this process, and
/// the same file let go names nobody; a file that is not there is held by
/// nobody. macOS cannot be asked yet.
#[test]
fn a_file_this_process_holds_names_it_and_a_file_let_go_names_nobody() {
    let dirs = TestDirs::new();
    let path = dirs.root().join("held file.lock");
    let file = File::create(&path).unwrap();
    file.lock().unwrap();
    let held = Native.holders(&path);
    drop(file);
    let free = Native.holders(&path);
    let gone = Native.holders(&dirs.root().join("never made.lock"));

    if cfg!(target_os = "macos") {
        assert_eq!(held, Knowable::Unknown);
        assert_eq!(free, Knowable::Unknown);
        return;
    }
    let Knowable::Known(holders) = held else {
        panic!("the OS could not be asked");
    };
    assert!(
        holders
            .iter()
            .any(|holder| holder.pid == std::process::id()),
        "{holders:?}"
    );
    if cfg!(windows) {
        assert!(holders.iter().all(|holder| holder.started.is_some()));
    }
    assert_eq!(free, Knowable::Known(Vec::new()));
    assert_eq!(gone, Knowable::Known(Vec::new()));
}

/// Many files are asked in one question: held when any one is, not when
/// none is or none is there.
#[test]
fn any_of_many_files_held_is_one_answer() {
    let dirs = TestDirs::new();
    let free = dirs.root().join("free one.lock");
    let held = dirs.root().join("held one.lock");
    File::create(&free).unwrap();
    let file = File::create(&held).unwrap();
    file.lock().unwrap();
    let gone = dirs.root().join("never made.lock");
    let some = Native.any_held(&[&free, &held, &gone]);
    drop(file);
    let none = Native.any_held(&[&free, &held, &gone]);
    let nothing = Native.any_held(&[]);

    if cfg!(target_os = "macos") {
        assert_eq!(some, Knowable::Unknown);
        return;
    }
    assert_eq!(some, Knowable::Known(true));
    assert_eq!(none, Knowable::Known(false));
    assert_eq!(nothing, Knowable::Known(false));
}
