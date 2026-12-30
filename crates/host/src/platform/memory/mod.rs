//! How much memory is free, for what takes a lot of it.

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
    /// How many bytes a program can take now without another's being moved to
    /// the disk, or `None` when the OS would not say.
    fn free(&self) -> Option<u64>;
}

#[cfg(test)]
mod tests {
    use super::{Memory, Native};

    #[test]
    fn some_memory_is_free() {
        let free = Native.free().expect("the OS says");
        assert!(free > 1024 * 1024, "{free}");
        assert!(free < 1 << 50, "{free}");
    }
}
