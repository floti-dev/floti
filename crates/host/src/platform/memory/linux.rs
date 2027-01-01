//! Memory on Linux, from `/proc/meminfo`.

use super::Memory;

/// The Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Memory for Native {
    fn total(&self) -> Option<u64> {
        let told = std::fs::read_to_string("/proc/meminfo").ok()?;
        bytes(&told, "MemTotal:")
    }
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
    fn a_figure_is_read_by_its_name_in_bytes() {
        let told = "MemFree:  12 kB\nMemTotal:       16384 kB\n";
        assert_eq!(bytes(told, "MemTotal:"), Some(16384 * 1024));
        assert_eq!(bytes("MemFree: 5 kB\n", "MemTotal:"), None);
    }
}
