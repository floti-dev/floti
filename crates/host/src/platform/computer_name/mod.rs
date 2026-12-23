//! The name the user knows this computer by, which a host tells its clients
//! at connect: a phone that was added by a code calls the host by it.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

/// The OS's way to read this computer's name.
pub trait ComputerName {
    /// The name as the OS's own settings show it, read now; `None` when it
    /// has none or cannot be read.
    fn read(&self) -> Option<String>;
}

/// `name` without the blanks around it, or `None` when nothing is left.
fn named(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{ComputerName, Native, named};

    #[test]
    fn this_computer_has_a_name_and_a_blank_one_is_none() {
        let name = Native.read().expect("this computer has a name");
        assert_eq!(name, name.trim());
        assert!(!name.contains('\0'), "{name:?}");
        assert_eq!(named(" build box\n").as_deref(), Some("build box"));
        assert_eq!(named(" "), None);
    }
}
