//! Free memory on Linux: what `/proc/meminfo` calls available.

use super::Memory;

/// The Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Memory for Native {
    fn free(&self) -> Option<u64> {
        available(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }
}

fn available(told: &str) -> Option<u64> {
    let mut lines = told.lines();
    let line = lines.find_map(|line| line.strip_prefix("MemAvailable:"))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes * 1024)
}

#[cfg(test)]
mod tests {
    use super::available;

    #[test]
    fn what_is_available_is_read_and_not_what_is_unused() {
        let told = "MemTotal:       16384 kB\nMemFree:  12 kB\nMemAvailable:    2048 kB\n";
        assert_eq!(available(told), Some(2048 * 1024));
        assert_eq!(available("MemTotal: 5 kB\n"), None);
    }
}
