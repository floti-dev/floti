//! What the host composes for a launch whose rules `floti hook` decides: the
//! rules it writes into the launch folder, and the command the agent is given
//! to run the hook.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use floti_protocol::channels::common::PermissionMode;

use super::EventFormat;
use crate::agent::Composition;
use crate::agent::pictures::SENT_FOLDER;
use crate::agent::rules::{Effect, LaunchRules, PathStyle, Rule, RuleSet, SessionFolders};
use crate::agent::shipped_skills;
use crate::platform::command_shell::CommandShell;
use crate::platform::path_style::{Native as NativePaths, PathSpelling};
use crate::{Error, Result};

/// The hook as one launch runs it: this floti, `hook`, and the agent's
/// format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCommand {
    /// The floti executable.
    pub program: PathBuf,
    /// The format's name.
    pub format: &'static str,
}

impl HookCommand {
    pub fn new(program: impl Into<PathBuf>, format: &dyn EventFormat) -> Self {
        Self {
            program: program.into(),
            format: format.name(),
        }
    }

    /// The arguments after the program.
    pub fn args(&self) -> Vec<OsString> {
        vec!["hook".into(), self.format.into()]
    }

    /// The command as one line `shell` reads back as this program, `hook` and
    /// the format, for an agent that runs its hooks in the user's own kind of
    /// shell (Codex does: Windows PowerShell on Windows, `sh` elsewhere), as
    /// the platform's [`CommandShell`] spells a line for it.
    pub fn command_line(&self, shell: &dyn CommandShell) -> String {
        shell.command_line(&[
            self.program.to_string_lossy().into_owned(),
            "hook".to_owned(),
            self.format.to_owned(),
        ])
    }

    /// The command as one line a POSIX shell reads, for an agent that runs
    /// its hooks through one (Claude Code does, through Git Bash on Windows):
    /// the program with forward slashes and in single quotes, so a space,
    /// `$` or a quote in its path is taken as written.
    pub fn shell_line(&self) -> String {
        let program = self.program.to_string_lossy().replace('\\', "/");
        format!(
            "{} hook {}",
            posix_quote(&program),
            posix_quote(self.format)
        )
    }
}

/// `text` as one word to a POSIX shell.
fn posix_quote(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':'));
    if plain {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// The rules a launch in `folder` with `composition`, whose launch folder is
/// `launch_folder`, is decided by: its mode (Ask when it names none), its
/// folders (`folder`, its further folders and `home`), its agent's allowed
/// and disallowed tools, and each agent tool family's tools and commands it
/// allows up front, and the reading of the skills Floti ships into the launch
/// and of the pictures the user sends the session, which some agents open with
/// a tool of their own.
///
/// `skills` are the skills folders of the projects composed in, as the agent's
/// binding names them ([`super::super::HookBinding::skill_folders`]), which it
/// may read as well.
///
/// Last comes a deny of every write into `launch_folder`, which holds the
/// rules themselves and the status the host reads. Deny wins over every
/// other rule and every mode, Bypass included, so an agent cannot loosen its
/// own rules or speak for its session's status.
///
/// # Errors
///
/// [`Error::Refused`] naming a rule Floti's grammar does not read, or a
/// folder that is not an absolute path this floti can write in its rules.
/// Nothing is dropped: a launch with a rule that cannot be decided does not
/// start.
pub fn launch_rules(
    folder: &Path,
    launch_folder: &Path,
    composition: &Composition,
    skills: &[(PathBuf, PathBuf)],
    home: &Path,
) -> Result<LaunchRules> {
    let text = |path: &Path| {
        path.to_str().map(str::to_owned).ok_or_else(|| {
            Error::Refused(format!(
                "Floti cannot write the folder {} into a launch's rules: its name is not Unicode.",
                path.display()
            ))
        })
    };
    let style = NativePaths.style();
    let additional = composition
        .extra_folders
        .iter()
        .map(|path| text(path))
        .collect::<Result<Vec<_>>>()?;
    let folders = SessionFolders::new(style, text(folder)?, additional, text(home)?)
        .map_err(|err| Error::Refused(format!("A launch's rules cannot be written: {err}.")))?;

    let mut rules = RuleSet::default();
    let mut add = |effect: Effect, list: &str, text: &str| -> Result<()> {
        let rule = Rule::parse(text).map_err(|err| {
            Error::Refused(format!(
                "The {list} rule {text} is not one Floti's rules read: {err}."
            ))
        })?;
        rules.add(effect, rule);
        Ok(())
    };
    for tool in &composition.allowed_tools {
        add(Effect::Allow, "allowed_tools", tool)?;
    }
    for server in &composition.agent_tools {
        for tool in &server.allowed_tools {
            add(
                Effect::Allow,
                "agent tools",
                &format!("tool({}/{tool})", server.name),
            )?;
        }
        for command in &server.allowed_commands {
            add(
                Effect::Allow,
                "agent tools",
                &format!("command({command} *)"),
            )?;
        }
    }
    if composition.artifacts_skill {
        for rule in shipped_skills::read_rules(launch_folder, &shipped_skills::artifacts_folder()) {
            add(Effect::Allow, "shipped skills", &rule)?;
        }
    }
    for (folder, inside) in skills {
        for rule in shipped_skills::read_rules(folder, inside) {
            add(Effect::Allow, "composed skills", &rule)?;
        }
    }
    for rule in shipped_skills::read_rules(launch_folder, Path::new(SENT_FOLDER)) {
        add(Effect::Allow, "sent pictures", &rule)?;
    }
    for tool in &composition.disallowed_tools {
        add(Effect::Deny, "disallowed_tools", tool)?;
    }
    let separator = match style {
        PathStyle::Windows => '\\',
        PathStyle::Posix => '/',
    };
    let own = text(launch_folder)?;
    add(
        Effect::Deny,
        "launch folder",
        &format!("write({}{separator}**)", own.trim_end_matches(['\\', '/'])),
    )?;
    Ok(LaunchRules {
        mode: composition
            .permission_mode
            .unwrap_or(PermissionMode::Manual),
        folders,
        rules,
    })
}
