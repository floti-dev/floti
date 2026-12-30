//! Memory on Linux, from `/proc/meminfo`: the total, and as free what it calls
//! available.

use super::Memory;

/// The Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Memory for Native {
    fn total(&self) -> Option<u64> {
        bytes(&meminfo()?, "MemTotal:")
    }

    fn free(&self) -> Option<u64> {
        bytes(&meminfo()?, "MemAvailable:")
    }
}

fn meminfo() -> Option<String> {
    std::fs::read_to_string("/proc/meminfo").ok()
}

/// The figure `told` gives under `name`, in bytes.
fn bytes(told: &str, name: &str) -> Option<u64> {
    let mut lines = told.lines();
    let line = lines.find_map(|line| line.strip_prefix(name))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes * 1024)
}

#[cfg(test)]
mod tests {
    use super::bytes;

    #[test]
    fn what_is_available_is_read_and_not_what_is_unused() {
        let told = "MemTotal:       16384 kB\nMemFree:  12 kB\nMemAvailable:    2048 kB\n";
        assert_eq!(bytes(told, "MemAvailable:"), Some(2048 * 1024));
        assert_eq!(bytes(told, "MemTotal:"), Some(16384 * 1024));
        assert_eq!(bytes("MemTotal: 5 kB\n", "MemAvailable:"), None);
    }
}
