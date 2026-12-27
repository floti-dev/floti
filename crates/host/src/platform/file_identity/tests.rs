use std::fs::File;

use super::{FileIdentities, Native};
use crate::testkit::TestDirs;

#[test]
fn a_file_is_itself_by_any_name_and_open_or_not_and_no_other() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("a folder");
    let (one, link, other) = (
        folder.join("one"),
        folder.join("link"),
        folder.join("other"),
    );
    std::fs::write(&one, "x").unwrap();
    std::fs::write(&other, "x").unwrap();
    std::fs::hard_link(&one, &link).unwrap();
    let identity = Native.at(&one).unwrap();
    assert_eq!(Native.at(&link).unwrap(), identity);
    assert_eq!(Native.of(&File::open(&link).unwrap()).unwrap(), identity);
    assert_ne!(Native.at(&other).unwrap(), identity);
    assert!(Native.at(&folder.join("none")).is_err());
}
