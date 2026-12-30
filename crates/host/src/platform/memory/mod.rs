//! How much memory there is and is free, for what takes a lot of it.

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

    /// How many bytes a program can take now without another's being moved to
    /// the disk, or `None` when the OS would not say.
    fn free(&self) -> Option<u64>;
}

#[cfg(test)]
mod tests {
    use super::{Memory, Native};

    #[test]
    fn some_of_the_memory_there_is_is_free() {
        let total = Native.total().expect("the OS says");
        let free = Native.free().expect("the OS says");
        assert!(free > 1024 * 1024, "{free}");
        assert!(free < total, "{free} of {total}");
        assert!(total < 1 << 50, "{total}");
    }
}
