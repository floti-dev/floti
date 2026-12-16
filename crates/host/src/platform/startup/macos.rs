//! Starting at sign-in on macOS: the LaunchAgent `dev.floti.host`, a property
//! list for the user's `~/Library/LaunchAgents`, so launchd loads it in the
//! user's own GUI session at sign-in. Never a LaunchDaemon: it names no user
//! or group to run as and is never placed in a system folder.

use std::path::Path;

use super::{
    Account, HostStart, HostStartup, Login, OnConnect, StartupDefinition, StartupKind, binary_text,
    on_connect_where_recorded, refused_outside_sign_in, xml_escape,
};
use crate::Result;
use crate::platform::folders::UserEnv;

/// The launchd label (design I11).
pub const LABEL: &str = "dev.floti.host";

/// Where the property list goes, relative to the user's home.
pub const USER_FOLDER: &str = "Library/LaunchAgents";

/// The macOS implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl HostStartup for Native {
    fn host_start(&self, binary: &Path) -> Result<HostStart> {
        launch_agent(binary).map(HostStart::AtSignIn)
    }

    /// It starts at the user's sign-in, so not from an SSH session, and
    /// never as root.
    fn launch_refusal(&self, env: &UserEnv, account: Account) -> Option<String> {
        refused_outside_sign_in(env, account)
    }

    /// Only where setup recorded it, which it does only in a WSL distro, so
    /// never on a Mac.
    fn on_connect(&self, data: &Path, _login: &dyn Login) -> OnConnect {
        on_connect_where_recorded(data)
    }
}

/// The LaunchAgent that runs `binary host` when it is loaded, which launchd
/// does at sign-in. The path is one element of `ProgramArguments`, so spaces
/// in it need no quoting. `LimitLoadToSessionType` `Aqua` keeps it to the
/// graphical sign-in, so an SSH sign-in never loads it.
///
/// At a bootout launchd sends the host SIGTERM, on which it lets go of its
/// session keeper, then kills what is left in the job's process group. The
/// keeper is not there: it starts in a session and process group of its own
/// (`ProcessTree::prepare_orphan_root`), so it and every session run on for
/// the next host, with no `AbandonProcessGroup` needed.
pub fn launch_agent(binary: &Path) -> Result<StartupDefinition> {
    let path = xml_escape(binary_text(binary, |path| path.starts_with('/'))?);
    let label = xml_escape(LABEL);
    let contents = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{label}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{path}</string>
		<string>host</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
    );

    Ok(StartupDefinition {
        kind: StartupKind::LaunchAgent,
        name: LABEL.to_owned(),
        file_name: format!("{LABEL}.plist"),
        user_folder: USER_FOLDER,
        contents,
    })
}
