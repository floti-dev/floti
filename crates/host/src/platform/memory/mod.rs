//! How much memory there is, for what takes a lot of it.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

/// The OS's side of it.
pub trait Memory: Send + Sync {
    /// How many bytes of memory the computer has in all, as the OS counts
    /// them, which is a little less than it was sold with, or `None` when the
    /// OS would not say.
    fn total(&self) -> Option<u64>;
}

#[cfg(test)]
mod tests {
    use super::{Memory, Native};

    #[test]
    fn the_os_says_how_much_memory_there_is() {
        let total = Native.total().expect("the OS says");
        assert!(total > 1 << 28, "{total}");
        assert!(total < 1 << 50, "{total}");
    }
}
