use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use super::{LlamaCache, linux, macos, windows};
use crate::local_models::Finder;
use crate::platform::folders::UserEnv;
use crate::testkit::TestDirs;

fn env(home: PathBuf, vars: &[(&str, &PathBuf)]) -> UserEnv {
    UserEnv {
        home: Some(home),
        vars: vars
            .iter()
            .map(|(name, path)| ((*name).into(), path.as_os_str().to_owned()))
            .collect(),
    }
}

#[test]
fn each_os_keeps_llama_cpps_cache_in_its_own_place() {
    let dirs = TestDirs::new();
    let home = dirs.home.clone();
    let plain = env(home.clone(), &[]);
    assert_eq!(
        windows::Native.default_folder(&plain),
        Some(home.join("AppData/Local/llama.cpp"))
    );
    assert_eq!(
        macos::Native.default_folder(&plain),
        Some(home.join("Library/Caches/llama.cpp"))
    );
    assert_eq!(
        linux::Native.default_folder(&plain),
        Some(home.join(".cache/llama.cpp"))
    );

    let local = dirs.root().join("local");
    let cache = dirs.root().join("cache");
    let set = env(
        home,
        &[("LOCALAPPDATA", &local), ("XDG_CACHE_HOME", &cache)],
    );
    assert_eq!(
        windows::Native.default_folder(&set),
        Some(local.join("llama.cpp"))
    );
    assert_eq!(
        linux::Native.default_folder(&set),
        Some(cache.join("llama.cpp"))
    );
}

/// Makes `link` a link to the file `target`; `false` where this account may
/// not, as on Windows without developer mode.
fn link_file(target: &std::path::Path, link: &std::path::Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    made.is_ok()
}

#[test]
fn a_snapshots_link_to_its_blob_is_followed() {
    let dirs = TestDirs::new();
    let repository = dirs.home.join(".cache/huggingface/hub/models--o--r");
    let blob = repository.join("blobs/0123");
    let snapshot = repository.join("snapshots/abc");
    std::fs::create_dir_all(&snapshot).unwrap();
    std::fs::create_dir_all(blob.parent().unwrap()).unwrap();
    // A header alone: no tensors, so in two parts to be no vocabulary.
    let mut header = b"GGUF".to_vec();
    header.extend(3u32.to_le_bytes());
    header.extend(0u64.to_le_bytes());
    header.extend(1u64.to_le_bytes());
    for text in ["general.architecture", "llama"] {
        header.extend((text.len() as u64).to_le_bytes());
        header.extend(text.as_bytes());
        if text == "general.architecture" {
            header.extend(8u32.to_le_bytes());
        }
    }
    std::fs::write(&blob, &header).unwrap();
    let parts = ["m-00001-of-00002.gguf", "m-00002-of-00002.gguf"];
    std::fs::write(snapshot.join(parts[1]), &header).unwrap();
    if !link_file(&blob, &snapshot.join(parts[0])) {
        return;
    }
    let found = Finder::default()
        .look(&env(dirs.home.clone(), &[]), &[], &AtomicBool::new(false))
        .unwrap();
    assert_eq!(found.models.len(), 1, "{found:?}");
    assert_eq!(found.models[0].bytes, 2 * header.len() as u64);
}
