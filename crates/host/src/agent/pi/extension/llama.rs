//! Setting up llama.cpp in Pi, and asking whether it is.
//!
//! `pi auth` knows only the providers Pi has without its extensions, and
//! llama.cpp is one of a built-in extension's. So Pi itself is run, with that
//! extension and Floti's (`llama.ts`) and no other: in a terminal it opens at
//! its question for the server's address, and with `--print` it says whether
//! there is one. Neither keeps a session or asks a model anything.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::agent::launch_folder::write_whole;
use crate::agent::pi::setup::commands::LLAMA_CPP;
use crate::{Error, Result};

/// The extension's file name in the host's data folder.
pub const FILE: &str = "pi-llama-cpp.ts";

/// The extension's source.
pub const SOURCE: &str = include_str!("llama.ts");

/// Puts the extension into the host's data folder `data`, where it is not
/// there as this floti has it, and answers its path.
///
/// # Errors
///
/// The file cannot be written.
pub fn write(data: &Path) -> Result<PathBuf> {
    let path = data.join(FILE);
    if std::fs::read(&path).is_ok_and(|there| there == SOURCE.as_bytes()) {
        return Ok(path);
    }
    write_whole(&path, SOURCE.as_bytes()).map_err(|source| Error::path("write", &path, source))?;
    Ok(path)
}

/// Pi's arguments that open it at its question for the server's address, with
/// the extension at `extension`.
pub fn set_up_args(extension: &Path) -> Vec<OsString> {
    let builtin = format!("builtin:{LLAMA_CPP}");
    vec![
        "--no-extensions".into(),
        "-e".into(),
        builtin.into(),
        "-e".into(),
        extension.into(),
        "--no-session".into(),
        "--no-approve".into(),
    ]
}

/// Pi's arguments that have it say whether llama.cpp is set up.
pub fn state_args(extension: &Path) -> Vec<OsString> {
    let mut args = vec!["--print".into(), "--offline".into()];
    args.extend(set_up_args(extension));
    args
}

/// What Pi said of it among the rest of `stderr`: whether llama.cpp is set up,
/// or `None` where it did not say.
pub fn state(stderr: &str) -> Option<bool> {
    #[derive(serde::Deserialize)]
    struct Said {
        provider: String,
        configured: bool,
    }
    stderr
        .lines()
        .filter_map(|line| serde_json::from_str::<Said>(line.trim()).ok())
        .find(|said| said.provider == LLAMA_CPP)
        .map(|said| said.configured)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn it_is_put_in_the_data_folder_and_one_of_another_floti_replaced() {
        let dirs = TestDirs::new();
        let data = dirs.folder("a data folder");
        let path = write(&data).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SOURCE);
        std::fs::write(&path, "older").unwrap();
        assert_eq!(write(&data).unwrap(), path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SOURCE);
        assert_eq!(std::fs::read_dir(&data).unwrap().count(), 1);
        assert!(write(&data.join("missing")).is_err());
    }

    #[test]
    fn only_what_pi_says_of_llama_cpp_is_its_state() {
        let said = |configured: bool| {
            format!(
                "Warning: No models available.\n{{\"provider\":\"llama.cpp\",\"configured\":{configured}}}\n"
            )
        };
        assert_eq!(state(&said(true)), Some(true));
        assert_eq!(state(&said(false)), Some(false));
        assert_eq!(
            state("{\"provider\":\"other\",\"configured\":true}\n"),
            None
        );
        assert_eq!(state("Error: Unknown option: --print"), None);
    }
}
