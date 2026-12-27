//! The skills Floti ships in its own binary, given to a session by the host
//! and never kept in the user's skills, their project or an agent's config.
//!
//! There is one, `floti-artifacts`, for a session given the artifacts tools
//! ([`artifacts_on`]). Each launch writes it into its own launch folder, laid
//! out as a plugin folder:
//!
//! ```text
//! <launch>/floti-app/
//! ├── .claude-plugin/plugin.json
//! └── skills/floti-artifacts/{SKILL.md, starter.html}
//! ```
//!
//! Claude Code is pointed at the plugin folder. Every other agent is given it
//! through the portable layer ([`super::workspace::PortableLayer::shipped`]):
//! as a line of the skill index, or for Antigravity as a link in the launch's
//! `.agents/skills`. A read of it raises no question in any mode
//! ([`read_rules`]), and the rules name the very folders Floti gave, since a
//! launch folder also links into the repositories composed into it.
//!
//! A skill's name and description are in every session's context, so the
//! description stays one short line, and what it says is loaded only when used.

use std::path::{Path, PathBuf};

use super::workspace::SkillEntry;
use super::{AgentToolServer, Composition, LaunchFolder};
use crate::{Error, Result};

/// The plugin folder's name, which Claude Code puts before the skill's. No
/// project composed into a launch is given it
/// ([`super::workspace::project_names`]). It is not `floti`, a name a
/// project's folder may well have and would lose.
pub const PLUGIN: &str = "floti-app";

/// The tool family whose sessions are given the artifacts skill, and the
/// skill's own name.
pub const ARTIFACTS: &str = "floti-artifacts";

/// The artifacts skill's `SKILL.md`.
pub const ARTIFACTS_SKILL: &str = include_str!("floti-artifacts/SKILL.md");

/// Every file of the artifacts skill, by name.
const ARTIFACTS_FILES: [(&str, &str); 2] = [
    ("SKILL.md", ARTIFACTS_SKILL),
    ("starter.html", include_str!("floti-artifacts/starter.html")),
];

/// A file in a test host's data folder that turns the artifacts skill on for
/// every session, whatever its tool families. Only a test build looks for it.
#[cfg(any(test, feature = "testkit"))]
pub const TEST_ARTIFACTS_MARKER: &str = "floti-test-artifacts-skill";

/// Whether a session given the tool families `servers`, on the host over the
/// data folder `data`, is given the artifacts skill: it has the artifacts
/// family.
pub fn artifacts_on(servers: &[AgentToolServer], data: &Path) -> bool {
    servers.iter().any(|server| server.name == ARTIFACTS) || asked_by_a_test(data)
}

#[cfg(any(test, feature = "testkit"))]
fn asked_by_a_test(data: &Path) -> bool {
    data.join(TEST_ARTIFACTS_MARKER).is_file()
}

#[cfg(not(any(test, feature = "testkit")))]
fn asked_by_a_test(_data: &Path) -> bool {
    false
}

/// The shipped skills one launch was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShippedSkills {
    /// The plugin folder that holds them.
    pub plugin: PathBuf,
    pub skills: Vec<SkillEntry>,
}

/// Writes the skills `composition` is given into `folder`; `None`, and
/// nothing written, for one given none.
///
/// # Errors
///
/// A file or folder that cannot be written.
pub fn write(folder: &LaunchFolder, composition: &Composition) -> Result<Option<ShippedSkills>> {
    if !composition.artifacts_skill {
        return Ok(None);
    }
    let plugin = folder.path().join(PLUGIN);
    let manifest = serde_json::json!({
        "name": PLUGIN,
        "version": "0.0.0",
        "description": "Floti's own skills",
    });
    write_file(
        &plugin.join(".claude-plugin").join("plugin.json"),
        &format!("{manifest:#}\n"),
    )?;
    let skill = folder.path().join(artifacts_folder());
    for (name, text) in ARTIFACTS_FILES {
        write_file(&skill.join(name), text)?;
    }
    Ok(Some(ShippedSkills {
        skills: SkillEntry::read(ARTIFACTS.to_owned(), &skill)
            .into_iter()
            .collect(),
        plugin,
    }))
}

/// Where in a launch folder [`write`] puts the artifacts skill.
pub fn artifacts_folder() -> PathBuf {
    Path::new(PLUGIN).join("skills").join(ARTIFACTS)
}

/// The rules that let an agent read what is in `given` unasked: a folder of
/// the launch folder `launch_folder`, by its path inside it, that Floti itself
/// made there. There is one, and a second where the launch folder resolves to
/// another path (a link or a Windows short name above it), which is how some
/// agents name what they read.
pub fn read_rules(launch_folder: &Path, given: &Path) -> Vec<String> {
    let mut folders = vec![launch_folder.to_path_buf()];
    if let Ok(resolved) = std::fs::canonicalize(launch_folder) {
        let resolved = crate::plugins::exec::program::plain(&resolved);
        if resolved != launch_folder {
            folders.push(resolved);
        }
    }
    folders
        .iter()
        .map(|folder| format!("read({})", folder.join(given).join("**").display()))
        .collect()
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| Error::path("create", parent, source))?;
    }
    std::fs::write(path, text).map_err(|source| Error::path("write", path, source))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TestDirs;

    fn server(name: &str) -> AgentToolServer {
        AgentToolServer {
            name: name.to_owned(),
            ..AgentToolServer::default()
        }
    }

    #[test]
    fn the_artifacts_skill_goes_with_its_tool_family_alone() {
        let dirs = TestDirs::new();
        let on = |names: &[&str]| {
            let servers: Vec<_> = names.iter().map(|name| server(name)).collect();
            artifacts_on(&servers, &dirs.data)
        };
        assert!(on(&["floti-sessions", "floti-artifacts"]));
        assert!(!on(&["floti-sessions", "floti-plugin-floti-artifacts"]));
        assert!(!on(&[]));
    }

    #[test]
    fn a_launch_is_written_the_skill_only_when_it_is_given_it() {
        let dirs = TestDirs::new();
        let folder = LaunchFolder::create(&dirs.data).unwrap();
        assert_eq!(write(&folder, &Composition::default()).unwrap(), None);
        assert!(!folder.path().join(PLUGIN).exists());

        let given = Composition {
            artifacts_skill: true,
            ..Composition::default()
        };
        let shipped = write(&folder, &given).unwrap().expect("the skill");
        let [skill] = shipped.skills.as_slice() else {
            panic!("one skill: {shipped:?}");
        };
        // Its name is its folder's and its family's, and it says what it is for.
        assert_eq!(skill.name, ARTIFACTS);
        assert!(skill.description.is_some());
        assert_eq!(
            skill.file,
            shipped
                .plugin
                .join("skills")
                .join(ARTIFACTS)
                .join("SKILL.md")
        );
        let manifest = shipped.plugin.join(".claude-plugin").join("plugin.json");
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(manifest).unwrap()).unwrap();
        assert_eq!(manifest["name"], PLUGIN);
    }
}
