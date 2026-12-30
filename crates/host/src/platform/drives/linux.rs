//! The drive on Linux: what `/proc/self/mountinfo` mounts at the folder, and
//! what `/sys` says of that block device. It reads files only, under a root
//! it is given, so it is compiled and tested on every OS.

use std::path::{Path, PathBuf};

use super::{Drives, Medium};

/// The Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Drives for Native {
    fn medium(&self, folder: &Path) -> Option<Medium> {
        let folder = std::fs::canonicalize(folder).ok()?;
        medium_under(Path::new("/"), folder.to_str()?)
    }
}

/// How far a device that is made of another is followed, as an encrypted
/// volume on a partition.
const DEPTH: usize = 4;

/// What is mounted at `folder`.
#[derive(Debug, PartialEq, Eq)]
struct Mount<'a> {
    point: String,
    /// The device number, as `8:1`, whose first part is 0 for what is no one
    /// block device.
    number: &'a str,
    source: String,
}

/// The drive `folder`, a full path with no links in it, is on, read from the
/// files under `root`.
pub fn medium_under(root: &Path, folder: &str) -> Option<Medium> {
    let table = std::fs::read_to_string(root.join("proc/self/mountinfo")).ok()?;
    let mount = mount_of(&table, folder)?;
    let device = match mount.source.strip_prefix('/') {
        // A link such as `/dev/mapper/home` names the device it leads to.
        Some(path) if path.starts_with("dev/") => std::fs::canonicalize(root.join(path))
            .ok()
            .or_else(|| {
                (!mount.number.starts_with("0:"))
                    .then(|| root.join("sys/dev/block").join(mount.number))
                    .and_then(|at| std::fs::canonicalize(at).ok())
            })
            .or_else(|| Some(PathBuf::from(path))),
        _ => None,
    };
    // Anything else mounted, as a share on the network, is no drive here.
    let name = device.as_deref().and_then(Path::file_name);
    Some(
        name.and_then(|name| name.to_str())
            .map_or(Medium::Unsaid, |name| block(root, name, DEPTH)),
    )
}

/// The mount `folder` is under: the one mounted deepest, and of those at one
/// place the last, which covers the others.
fn mount_of<'a>(table: &'a str, folder: &str) -> Option<Mount<'a>> {
    table
        .lines()
        .filter_map(|line| {
            // The fields after the lone `-` are the type and the source.
            let (before, after) = line.split_once(" - ")?;
            let mut before = before.split(' ');
            let number = before.nth(2)?;
            let point = unescape(before.nth(1)?);
            let source = unescape(after.split(' ').nth(1)?);
            Some(Mount {
                point,
                number,
                source,
            })
        })
        .filter(|mount| Path::new(folder).starts_with(&mount.point))
        .max_by_key(|mount| mount.point.len())
}

/// A field of the table, where a space is `\040` and so on.
fn unescape(field: &str) -> String {
    let mut parts = field.split('\\');
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        match part
            .get(..3)
            .and_then(|octal| u8::from_str_radix(octal, 8).ok())
        {
            Some(byte) => {
                text.push(char::from(byte));
                text.push_str(&part[3..]);
            }
            None => {
                text.push('\\');
                text.push_str(part);
            }
        }
    }
    text
}

/// What the block device `name` is.
fn block(root: &Path, name: &str, depth: usize) -> Medium {
    let classes = root.join("sys/class/block");
    let (Ok(mut at), Ok(sys)) = (
        std::fs::canonicalize(classes.join(name)),
        std::fs::canonicalize(root.join("sys")),
    ) else {
        return Medium::Unsaid;
    };
    // Held in memory, or a file on another drive.
    if ["loop", "ram", "zram"]
        .iter()
        .any(|kind| name.starts_with(kind))
    {
        return Medium::Unsaid;
    }
    if at.join("partition").exists() {
        at.pop();
    }
    // Software RAID.
    if at.join("md").exists() {
        return Medium::Unsaid;
    }
    let under: Vec<_> = std::fs::read_dir(at.join("slaves"))
        .map(|entries| entries.flatten().map(|entry| entry.file_name()).collect())
        .unwrap_or_default();
    match &under[..] {
        [] if name.starts_with("dm-") => return Medium::Unsaid,
        [] => {}
        [one] if depth > 0 => {
            return one
                .to_str()
                .map_or(Medium::Unsaid, |one| block(root, one, depth - 1));
        }
        _ => return Medium::Unsaid,
    }
    // Which buses the device is behind.
    let behind = |bus: &str| {
        at.strip_prefix(&sys).is_ok_and(|path| {
            path.components().any(|part| {
                let part = part.as_os_str().to_string_lossy();
                part.to_ascii_lowercase().starts_with(bus)
            })
        })
    };
    // A virtual machine's disks say they turn, whatever holds them.
    if behind("virtio") || behind("vmbus") {
        return Medium::Unsaid;
    }
    match std::fs::read_to_string(at.join("queue/rotational")) {
        Ok(text) if text.trim() == "0" => Medium::SolidState,
        // The kernel takes a USB drive that does not say for one that turns.
        Ok(text) if text.trim() == "1" && !behind("usb") => Medium::HardDisk,
        _ => Medium::Unsaid,
    }
}
