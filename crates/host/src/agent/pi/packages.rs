//! The packages Pi has installed, which every session of it loads: `packages`
//! in the user's `settings.json` and in the project's. A profile or a role may
//! name one of them too. Pi keeps what `-e` names in another folder than what
//! is installed, so it would load a second copy of it, and does not start when
//! the two register the same tool. So a launch is given only what is not
//! loaded already ([`not_loaded`]).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::agent_config::normalize;

/// A host `git:` takes a name for, and the one it stands for.
const HOSTED: [(&str, &str); 3] = [
    ("github:", "github.com/"),
    ("gitlab:", "gitlab.com/"),
    ("bitbucket:", "bitbucket.org/"),
];

/// What makes two sources one package, as Pi tells: never its version.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Identity {
    Npm(String),
    /// Its host and path.
    Git(String),
    Local(PathBuf),
}

impl Identity {
    /// The package `source` names, a path being one from `folder`.
    fn of(source: &str, folder: &Path) -> Self {
        let source = source.trim();
        if let Some(spec) = source.strip_prefix("npm:") {
            let spec = spec.trim();
            // The first character may be the `@` of a scope.
            let version = spec
                .char_indices()
                .skip(1)
                .find_map(|(at, c)| (c == '@').then_some(at));
            return Self::Npm(spec[..version.unwrap_or(spec.len())].to_owned());
        }
        match source.strip_prefix("git:") {
            Some(url) if !url.starts_with("//") => Self::Git(repository(url.trim())),
            _ if source.contains("://") => Self::Git(repository(source)),
            _ => Self::Local(normalize(&folder.join(source))),
        }
    }
}

/// Whether `source`, a path in it being one from `folder`, names the package
/// that `entry` of the settings in `agent_dir` does, whatever its version.
pub fn is_same(source: &str, folder: &Path, entry: &str, agent_dir: &Path) -> bool {
    Identity::of(source, folder) == Identity::of(entry, agent_dir)
}

/// `source`, as an entry of the settings in `folder` names it, in a form that
/// names the same package from any folder.
pub fn from_anywhere(source: &str, folder: &Path) -> String {
    match Identity::of(source, folder) {
        Identity::Local(path) => path.to_string_lossy().into_owned(),
        _ => source.trim().to_owned(),
    }
}

/// The host and path of the repository at `url`, in any form Pi takes one:
/// without who signs in, the port, the ref or `.git`.
fn repository(url: &str) -> String {
    let named = HOSTED
        .iter()
        .find_map(|(short, host)| Some(format!("{host}{}", url.strip_prefix(short)?)));
    let url = named.as_deref().unwrap_or(url);
    let (host, path) = if let Some((_, rest)) = url.split_once("://") {
        let (place, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = place.rsplit('@').next().unwrap_or(place);
        (host.split(':').next().unwrap_or(host), path)
    } else if let Some((host, path)) = url.strip_prefix("git@").and_then(|at| at.split_once(':')) {
        (host, path)
    } else {
        match url.split_once('/') {
            Some((host, path)) if host.contains('.') || host == "localhost" => (host, path),
            _ => ("github.com", url),
        }
    };
    let path = path.split(['@', '#']).next().unwrap_or(path);
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    format!("{}/{path}", host.to_lowercase())
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawSettings {
    packages: Vec<serde_json::Value>,
}

/// One entry of `packages`.
struct Installed {
    package: Identity,
    /// It only changes what the user's own entry loads.
    delta: bool,
    /// None of its extensions load, by the entry's own word.
    without_extensions: bool,
}

/// The packages in the settings of `folder`: Pi's own, or a project's `.pi`.
/// One that is missing, or that Pi would ignore, has none.
fn installed(folder: &Path) -> Vec<Installed> {
    let settings: RawSettings = std::fs::read_to_string(folder.join("settings.json"))
        .ok()
        .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    let entries = settings.packages.iter();
    entries
        .filter_map(|entry| {
            let source = entry.as_str().or_else(|| entry["source"].as_str())?;
            let extensions = entry["extensions"].as_array();
            let delta = entry["autoload"].as_bool() == Some(false);
            Some(Installed {
                package: Identity::of(source, folder),
                delta,
                without_extensions: extensions.map_or(delta, Vec::is_empty),
            })
        })
        .collect()
}

/// The `extensions` of one launch in `cwd` that Pi does not load by itself, as
/// written. A package named twice is given once, as it was named last. One the
/// user installed with its extensions left out is given: it is not loaded.
pub fn not_loaded(extensions: &[String], agent_dir: &Path, cwd: &Path) -> Vec<String> {
    if extensions.is_empty() {
        return Vec::new();
    }
    let users = installed(agent_dir);
    let projects = installed(&cwd.join(".pi"));
    let loaded = |package: &Identity| {
        let of = |entries: &[Installed]| {
            let found = entries.iter().find(|entry| entry.package == *package)?;
            Some((found.delta, !found.without_extensions))
        };
        // The project's entry stands for the user's, unless it only adds to it.
        match (of(&projects), of(&users)) {
            (Some((false, loads)), _) => loads,
            (project, user) => [project, user]
                .into_iter()
                .flatten()
                .any(|(_, loads)| loads),
        }
    };
    let packages: Vec<Identity> = extensions
        .iter()
        .map(|extension| Identity::of(extension, cwd))
        .collect();
    extensions
        .iter()
        .enumerate()
        .filter(|(at, _)| !packages[at + 1..].contains(&packages[*at]) && !loaded(&packages[*at]))
        .map(|(_, extension)| extension.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    #[test]
    fn a_package_is_the_same_in_every_form_and_version_pi_takes_it_in() {
        let folder = std::env::temp_dir();
        let same = |one: &str, other: &str| {
            assert_eq!(
                Identity::of(one, &folder),
                Identity::of(other, &folder),
                "{one} {other}"
            );
        };
        same("npm:pi-notes", "npm:pi-notes@^1.2.0");
        same("npm:@example/notes", "npm:@example/notes@2");
        for form in [
            "git:github.com/example/review@v2",
            "git:git@github.com:example/review.git",
            "git:example/review",
            "git:github:example/review#main",
            "https://github.com/example/review.git",
            "https://GitHub.com/example/review@main",
            "ssh://git@github.com:22/example/review",
            "git://github.com/example/review",
        ] {
            same("git:github.com/example/review", form);
        }
        same("./tools/../own.ts", "own.ts");
        for (one, other) in [
            ("npm:pi-notes", "npm:pi-notes-more"),
            ("npm:@example/notes", "npm:notes"),
            ("git:github.com/a/b", "git:gitlab.com/a/b"),
            ("npm:pi-notes", "pi-notes"),
        ] {
            assert_ne!(Identity::of(one, &folder), Identity::of(other, &folder));
        }
    }

    #[test]
    fn what_pi_loads_by_itself_is_left_out_and_the_rest_is_as_it_was_written() {
        let dirs = TestDirs::new();
        let (user, cwd) = (dirs.folder("pi agent"), dirs.folder("my project"));
        let given = |asked: &[&str]| {
            let asked: Vec<String> = asked.iter().map(|&each| each.to_owned()).collect();
            not_loaded(&asked, &user, &cwd)
        };
        assert_eq!(given(&["npm:a@1", "./own.ts"]), ["npm:a@1", "./own.ts"]);
        assert_eq!(given(&["npm:a", "npm:b", "npm:a@2"]), ["npm:b", "npm:a@2"]);

        std::fs::write(
            user.join("settings.json"),
            r#"{ "packages": [
                "npm:a@1.2.0",
                { "source": "git:github.com/example/review", "skills": [] },
                { "source": "npm:quiet", "extensions": [] },
                7,
                "../my tools"
            ] }"#,
        )
        .unwrap();
        let local = user.parent().unwrap().join("my tools");
        assert_eq!(
            given(&[
                "npm:a@2",
                "https://github.com/example/review.git",
                "npm:quiet",
                &local.to_string_lossy(),
                "npm:new",
            ]),
            ["npm:quiet", "npm:new"]
        );

        // The project's own word on a package comes before the user's.
        std::fs::create_dir(cwd.join(".pi")).unwrap();
        std::fs::write(
            cwd.join(".pi").join("settings.json"),
            r#"{ "packages": [
                "npm:quiet",
                { "source": "npm:a", "extensions": [] },
                { "source": "git:example/review", "autoload": false }
            ] }"#,
        )
        .unwrap();
        assert_eq!(
            given(&["npm:a", "npm:quiet", "git:example/review"]),
            ["npm:a"]
        );

        // Pi ignores settings that do not parse, and loads nothing of them.
        std::fs::write(user.join("settings.json"), "{ not json").unwrap();
        assert_eq!(given(&["npm:new", "npm:quiet"]), ["npm:new"]);
    }
}
