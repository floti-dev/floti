use std::path::Path;

use super::{Drives, Medium, Native, from_macos, from_windows, linux};
use crate::platform::links::{FolderLinks, Native as Links};
use crate::testkit::TestDirs;

#[test]
fn a_drive_that_does_not_say_is_told_from_a_folder_that_could_not_be_looked_at() {
    let dirs = TestDirs::new();
    assert!(Native.medium(dirs.root()).is_some());
    assert_eq!(Native.medium(&dirs.root().join("not there")), None);
}

#[test]
fn windows_bus_and_seek_penalty_make_the_medium() {
    let (sata, usb, nvme, raid) = (Some(11), Some(7), Some(17), Some(8));
    assert_eq!(from_windows(sata, Some(true)), Medium::HardDisk);
    assert_eq!(from_windows(sata, Some(false)), Medium::SolidState);
    assert_eq!(from_windows(nvme, None), Medium::SolidState);
    assert_eq!(from_windows(usb, None), Medium::Unsaid);
    assert_eq!(from_windows(usb, Some(true)), Medium::HardDisk);
    assert_eq!(from_windows(raid, Some(false)), Medium::Unsaid);
    assert_eq!(from_windows(None, None), Medium::Unsaid);
}

#[test]
fn macos_medium_type_makes_the_medium() {
    let medium = |interconnect, medium| from_macos(Some(interconnect), medium);
    assert_eq!(medium("SATA", Some("Rotational")), Medium::HardDisk);
    assert_eq!(
        medium("Apple Fabric", Some("Solid State")),
        Medium::SolidState
    );
    assert_eq!(medium("USB", None), Medium::Unsaid);
    assert_eq!(
        medium("Virtual Interface", Some("Solid State")),
        Medium::Unsaid
    );
}

/// A block device at `at` under `/sys/devices`, linked from the class folder
/// as the kernel links it.
fn device(root: &Path, at: &str, rotational: Option<&str>) {
    let folder = root.join("sys/devices").join(at);
    std::fs::create_dir_all(folder.join("queue")).unwrap();
    if let Some(rotational) = rotational {
        std::fs::write(folder.join("queue/rotational"), rotational).unwrap();
    }
    let classes = root.join("sys/class/block");
    std::fs::create_dir_all(&classes).unwrap();
    Links
        .link_folder(&folder, &classes.join(folder.file_name().unwrap()))
        .unwrap();
}

fn partition(root: &Path, disk: &str, name: &str) {
    let folder = root.join("sys/devices").join(disk).join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("partition"), "1").unwrap();
    Links
        .link_folder(&folder, &root.join("sys/class/block").join(name))
        .unwrap();
}

#[test]
fn linux_follows_a_mount_to_its_disk() {
    let dirs = TestDirs::new();
    let root = dirs.root();
    assert_eq!(linux::medium_under(root, "/home"), None);
    let table = "\
1 0 8:1 / / rw - ext4 /dev/sda1 rw
2 1 0:50 / /mnt/share rw - nfs server:/share rw
3 1 8:16 / /mnt/old\\040disk rw shared:1 - ext4 /dev/sdb rw
4 1 253:0 / /home rw - ext4 /dev/dm-0 rw
5 1 8:32 / /mnt/stick rw - ext4 /dev/sdc rw
6 1 252:0 / /mnt/virtual rw - ext4 /dev/vda rw
7 1 9:0 / /mnt/raid rw - ext4 /dev/md0 rw
";
    std::fs::create_dir_all(root.join("proc/self")).unwrap();
    std::fs::write(root.join("proc/self/mountinfo"), table).unwrap();
    device(root, "pci0/ata1/block/sda", Some("0\n"));
    partition(root, "pci0/ata1/block/sda", "sda1");
    device(root, "pci0/ata2/block/sdb", Some("1\n"));
    device(root, "pci0/usb1/1-1/block/sdc", Some("1\n"));
    device(root, "pci0/virtio0/block/vda", Some("1\n"));
    device(root, "virtual/block/md0", Some("1\n"));
    std::fs::create_dir_all(root.join("sys/devices/virtual/block/md0/md")).unwrap();
    device(root, "virtual/block/dm-0", Some("1\n"));
    std::fs::create_dir_all(root.join("sys/devices/virtual/block/dm-0/slaves/sda1")).unwrap();

    let medium = |folder| linux::medium_under(root, folder);
    assert_eq!(medium("/srv/models"), Some(Medium::SolidState));
    assert_eq!(medium("/mnt/old disk/models"), Some(Medium::HardDisk));
    assert_eq!(medium("/home/a"), Some(Medium::SolidState));
    for folder in ["/mnt/share/m", "/mnt/stick", "/mnt/virtual", "/mnt/raid"] {
        assert_eq!(medium(folder), Some(Medium::Unsaid), "{folder}");
    }
}
