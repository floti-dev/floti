//! `floti`: the one binary. `floti host` runs the daemon that starts at the
//! user's sign-in; `floti host --desktop <program> [--desktop-arg <arg>]...`
//! runs it for the desktop that started it, which it outlives, exiting by
//! itself once nothing runs and no client is attached. `floti bridge`
//! connects a client from its folder to the host on this computer and relays
//! the protocol over standard input and output; `floti bridge <client
//! folder> -- <program> [<arg>...]` reaches a host on another computer
//! instead, through a transport such as `ssh -o BatchMode=yes <target>`, run
//! with `floti connect` as its last argument. A client that has pinned no
//! host learns its key the same way, pins it once the host proves it, and
//! connects; nothing is approved on the host. `floti connect` is what that
//! runs on the host's computer: it copies bytes between its standard input
//! and output and the host's local socket, unchanged, and `floti connect
//! --host-key` prints the host's public key for a client that has pinned
//! none. `--floti <path>` names floti's full path on the other computer, for
//! a login whose `PATH` does not have it; the lines run there are then
//! `<path> connect` and the rest. `floti update-stop <client folder> --ask |
//! --stop` is what an installer runs before it replaces the binary: it says
//! what stopping the host would end, then stops it; without a client folder
//! it is run on the host's own computer, as the host itself, and `--ask`
//! prints how many sessions it runs. `floti end-old-host <client folder>` is
//! what the desktop runs, from the floti it carries, when the user chooses Restart
//! host to update for this PC's host and that host speaks protocol 1.x: only
//! when the host refuses this floti's hello naming protocol 1.x, it ends that
//! host's process alone, as a crash would, leaving its session keeper
//! running for the next host to take back. `floti wait-host-exit` is what
//! The desktop runs after it has asked this PC's host to restart for an update: it
//! waits until no host holds the host's data folder, so the one host the desktop
//! starts next finds it free. `floti doctor` checks that each host
//! this device uses answers, this computer's through its socket and each on
//! another computer through its own ssh or command, and prints one line per
//! host: its floti version and round trip, or the last line ssh or the
//! command wrote and the line to try by hand, and beside them one line for
//! each problem it finds on this computer with the line that fixes it (no
//! start-at-sign-in entry, floti not on the user's PATH, Claude Code missing
//! or out of the tested range); it starts, pins and changes nothing. `floti doctor --record` is how the desktop tells it those hosts,
//! as JSON on standard input. `floti version` prints one line:
//! Floti's version, the protocol version, and this OS and CPU. `floti setup`
//! checks that Claude Code is installed and in the tested range, saying what
//! to run when it is not, registers the host to start at this user's sign-in
//! and starts it in the signed-in session; on a Linux server it first turns lingering on, so the
//! host runs with nobody signed in, and `--linger` or `--no-linger` chooses
//! either way on any Linux computer. `floti install-self` puts the floti
//! that runs it, with the Node beside it, where the install scripts put
//! floti, renaming aside a running copy there rather than ending it and
//! leaving a newer one there unless given `--force`, puts
//! that folder on the user's PATH on Windows, and runs `floti setup` from
//! there: the desktop's installer and the desktop run it from the floti they
//! carry. `floti uninstall` stops the host and its keeper and takes off what
//! installing put there (the sign-in entry, the desktop app, the PATH entry,
//! floti and its Node), keeping the data unless given `--purge`. A host
//! started by the OS's mechanism
//! exits with status 0 whenever it is stopped on purpose, so the systemd
//! unit's restart on failure starts again only a host that crashed or was
//! killed. In WSL, where systemd's user manager does not answer, setup
//! registers nothing and records that the host starts on connect, and
//! `floti connect` then starts the host when nothing answers. `floti bridge
//! ... --as-written -- wsl.exe -d <distro> --` appends the line unquoted, as
//! `wsl.exe` reads it. `floti keep-awake`, run inside a distro by the
//! Windows host's `wsl:keepAwake` hold, follows its own host's sessions and
//! exits once none runs or the host stops, which lets the distro go.
//! `floti keeper <data folder> <runtime folder>` is the
//! session keeper a host starts for itself, which holds its sessions so they
//! outlive it; it is not run by hand. Nor is `floti start-host-at-desktop`,
//! which starts the host in the user's desktop session on Windows for a
//! `floti connect` that runs outside it
//! ([`floti_host::platform::startup::at_desktop`]).
//! `floti agent start --task <text>` and `floti agent stop <name>` are run
//! from a session's own shell: they start and end an agent of that session's,
//! through the address and token the host
//! put in the session's environment, and print the agent's name or the
//! host's refusal (to standard error, with a non-zero status). `floti session
//! title <text>` is run from a session's own shell too: it titles that session.
//! `floti hook <format>` is what an agent runs at a session's start, before
//! each tool, when it is blocked and when a turn ends: it reads the event in
//! that agent's format on standard input, answers from the launch's rules in
//! the launch folder `FLOTI_LAUNCH_DIR` names, and writes the session's
//! status there ([`floti_host::agent::hook`]).
//! `floti add desktop` installs the desktop app from the release of this
//! floti's own version, checked as `floti update` checks a download, where
//! the app is not installed and the session has a display; `floti add` with
//! no name or one it does not know lists what it can add
//! ([`floti_host::add`]).
//! `floti update [--channel <name>]` replaces this floti with its channel's
//! newest release, then the desktop app where it is installed and older: an
//! open app quits for it and opens again. It ends no session and asks
//! nothing; every
//! download is checked against its SHA-256 and its minisign signature with
//! the key built into the binary before it is used, and a failed check stops
//! it with one line and nothing replaced ([`floti_host::update`]).
//! `--channel` chooses a channel, `stable` at first, and is remembered for
//! later runs. `--floti-only` leaves the desktop app and exits 4 when floti
//! is up to date: what another computer's desktop runs over the login.
//! `--from-desktop` is what a host runs for the desktop's Update
//! (`update:install`). `--preview` goes to the newest preview with this
//! computer's files, or to the one named after it, once and whatever the
//! channel. `floti restart` starts this computer's host again on the floti
//! installed now, and the desktop app with it where that is open; sessions
//! and plain terminals run on, and where they would not it names them and
//! asks, or goes on with `--end-sessions` ([`floti_host::restart`]).
//! `floti phone add` shows a code that adds one phone, until
//! it is used, its time is over or the command ends; `floti phone list` and
//! `floti phone remove <name>` are for the phones added so
//! ([`floti_host::phone_cli`]).

mod end_old_host;
mod restart_host;
mod update_stop;
mod wait_host_exit;

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use floti_host::bridge::{
    BridgeExit, Transport, remote_floti_problem, run_bridge, run_bridge_through,
};
use floti_host::connect::{ConnectStep, run_connect};
use floti_host::doctor::{DoctorStep, run_doctor};
use floti_host::keep_awake::run_keep_awake;
use floti_host::platform::login_env;
use floti_host::platform::startup::at_desktop;
use floti_host::version;
use floti_host::{ALREADY_RUNNING_EXIT, DesktopCommand, Error, HostOptions, log_line};

const USAGE: &str = "usage: floti host [--desktop <program> [--desktop-arg <arg>]...] [--after <pid>]\n       floti bridge <client folder>\n       floti bridge <client folder> [--floti <path>] [--as-written] -- <program> [<arg>...]\n       floti connect [--host-key]\n       floti keep-awake\n       floti doctor [--record]\n       floti version\n       floti setup [--linger | --no-linger] [--desktop | --no-desktop]\n       floti install-self [--force]\n       floti add [desktop]\n       floti update [--channel <name>] [--from-desktop | --floti-only]\n       floti update --preview [<version>]\n       floti update --desktop-to-floti\n       floti restart [--end-sessions]\n       floti uninstall [--purge]\n       floti update-stop [<client folder>] --ask | --stop\n       floti end-old-host <client folder>\n       floti wait-host-exit\n       floti phone add\n       floti phone list\n       floti phone remove <name>\n       floti agent start --task <text> [--agent <name>] [--backend <id>] [--folder <path>] [--profile <name>] [--name <name>] [--model <model>] [--effort <level>] [--standalone] [--outlive] [--can-start] [--json]\n       floti agent rename [--json] <name> <new name>\n       floti agent stop [--keep] [--json] <name>\n       floti session title <text>\n       floti session send [--now] [--wait] <session number> [--] <text>\n       floti session notify [--asked] [--] <text>\n       floti session share [--public] <port>|--artifact <id>\n       floti session unshare <port>|--artifact <id>\n       floti session read [--output] [--before <place>] [--search <text>] <session number>|past <past>\n       floti session history [--search <text>] [--folder <text>] [--since <day>] [--until <day>] [--limit <n>] [<title>]\n       floti session resume <past>\n       floti session rename <session number>|past <past> <name>\n       floti session stop [--turn|--background] <session>\n       floti session level [<session>] [every|needsMe|off|default]\n       floti session projects [--rescan]\n       floti session profiles [save <name> [--<choice> <value>]... | delete <name>]\n       floti session workspace <folder> [--template <name>]\n       floti hook <format>\n       floti desktop open <file|folder|project|history|settings> ... [--json]\n       floti desktop settings [--json]\n       floti desktop set <name> <value>... [--host <id>] [--json]\n       floti desktop status [--json]\n       floti desktop log [<word>] [--lines <n>] [--plugin <id>] [--json]\n       floti desktop panels [--session <n> | --group <id>] [--json]\n       floti desktop arrange <steps> [--json]\n       floti desktop retry --plugin <id>|--host <id> [--json]\n       floti desktop plugin add <folder>|remove <plugin> [--json]\n       floti desktop pi [<what> <value>] [--json]";

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // First, and nothing set up for it: an agent runs it before every tool.
    if args.first().is_some_and(|first| first == "hook") {
        let args: Vec<String> = args[1..]
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        return ExitCode::from(floti_host::agent::hook::run(&args));
    }
    // What the keeper's read of the login shell runs in the shell's place.
    if args
        .first()
        .is_some_and(|first| first == login_env::SUBCOMMAND)
    {
        return match &args[1..] {
            [marker] => ExitCode::from(login_env::print(&marker.to_string_lossy())),
            _ => usage(),
        };
    }
    // What a plain terminal runs a command of Pi's through.
    if args
        .first()
        .is_some_and(|first| first == floti_host::shown_command::SUBCOMMAND)
    {
        return match &args[1..] {
            [program, args @ ..] => ExitCode::from(floti_host::shown_command::run(program, args)),
            _ => usage(),
        };
    }
    if args.first().is_some_and(|first| first == "keeper") {
        return match &args[1..] {
            [data, runtime] if !data.is_empty() && !runtime.is_empty() => {
                keeper(Path::new(data), Path::new(runtime))
            }
            _ => usage(),
        };
    }
    if args.first().is_some_and(|first| first == "bridge") && args.len() > 2 {
        return match bridge_through(&args[1..]) {
            Some((folder, transport)) => {
                ExitCode::from(run_bridge_through(Path::new(&folder), &transport).code())
            }
            None => usage(),
        };
    }
    if args.first().is_some_and(|first| first == "host") {
        return match host_options(&args[1..]) {
            Some(options) => host(options),
            None => usage(),
        };
    }
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["bridge", folder] if !folder.is_empty() => {
            ExitCode::from(run_bridge(Path::new(folder)).code())
        }
        ["connect"] => ExitCode::from(run_connect(ConnectStep::Relay).code()),
        ["connect", "--host-key"] => ExitCode::from(run_connect(ConnectStep::HostKey).code()),
        [at_desktop::STEP, ..] => ExitCode::from(at_desktop::run_step(&args[1..])),
        ["keep-awake"] => ExitCode::from(run_keep_awake()),
        ["doctor"] => ExitCode::from(run_doctor(DoctorStep::Check).code()),
        ["doctor", "--record"] => ExitCode::from(run_doctor(DoctorStep::Record).code()),
        ["update-stop", ..] => match update_stop::parse(&args[1..]) {
            Some((asker, step)) => ExitCode::from(update_stop::run(&asker, step)),
            None => usage(),
        },
        ["end-old-host", ..] => match end_old_host::parse(&args[1..]) {
            Some(folder) => ExitCode::from(end_old_host::run(&folder)),
            None => usage(),
        },
        ["wait-host-exit"] => ExitCode::from(wait_host_exit::run()),
        ["add", ..] => ExitCode::from(floti_host::add::run(&args[1..])),
        ["update", ..] => match floti_host::update::parse(&args[1..]) {
            Some(options) => ExitCode::from(floti_host::update::run(
                options,
                &update_stop::relaunch_host,
                &update_stop::follow_in_host,
            )),
            None => usage(),
        },
        ["restart", ..] => match floti_host::restart::parse(&args[1..]) {
            Some(options) => ExitCode::from(restart_host::run(&options)),
            None => usage(),
        },
        ["uninstall", ..] => match floti_host::uninstall::parse(&args[1..]) {
            Some(options) => ExitCode::from(floti_host::uninstall::run(
                options,
                &update_stop::stop_for_uninstall,
            )),
            None => usage(),
        },
        ["phone", ..] => match floti_host::phone_cli::parse(&args[1..]) {
            Some(command) => ExitCode::from(floti_host::phone_cli::run(&command)),
            None => usage(),
        },
        ["agent", ..] => agent(&args[1..]),
        ["session", ..] => session(&args[1..]),
        ["desktop", ..] => desktop(&args[1..]),
        ["version"] => {
            println!("{}", version::version_line());
            ExitCode::SUCCESS
        }
        ["install-self", ..] => match floti_host::install_self::parse(&args[1..]) {
            Some(force) => ExitCode::from(floti_host::install_self::run(force)),
            None => usage(),
        },
        ["setup", flags @ ..] => match floti_host::setup::parse(flags) {
            Some(options) => ExitCode::from(floti_host::setup::run_setup(options)),
            None => usage(),
        },
        ["--version"] | ["-V"] => {
            println!("floti {}", version::FLOTI_VERSION);
            ExitCode::SUCCESS
        }
        ["--help"] | ["-h"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(BridgeExit::Usage.code())
}

/// `floti agent start` and `floti agent stop`, run from a session's own shell.
fn agent(args: &[String]) -> ExitCode {
    match floti_host::agent_cli::parse(args) {
        Ok(command) => ExitCode::from(floti_host::agent_cli::run(&command)),
        Err(reason) => {
            eprintln!("{reason}\n{}", floti_host::agent_cli::USAGE);
            ExitCode::from(BridgeExit::Usage.code())
        }
    }
}

/// `floti session title`, `send`, `notify`, `share`, `unshare`, `read`,
/// `history`, `resume`, `rename`, `projects`, `profiles` and `workspace`, run from a session's own shell.
fn session(args: &[String]) -> ExitCode {
    match floti_host::agent_cli::parse_session(args) {
        Ok(command) => ExitCode::from(floti_host::agent_cli::run_session(&command)),
        Err(reason) => {
            eprintln!("{reason}\n{}", floti_host::agent_cli::SESSION_USAGE);
            ExitCode::from(BridgeExit::Usage.code())
        }
    }
}

/// `floti desktop open`, `settings`, `set`, `status` and `log`, run from a
/// session's own shell.
/// A relative path is read from the shell's own folder.
fn desktop(args: &[String]) -> ExitCode {
    let here = std::env::current_dir().unwrap_or_default();
    match floti_host::desktop_cli::parse(args, &here) {
        Ok(command) => ExitCode::from(floti_host::desktop_cli::run(&command)),
        Err(reason) => {
            eprintln!("{reason}\n{}", floti_host::desktop_cli::USAGE);
            ExitCode::from(BridgeExit::Usage.code())
        }
    }
}

/// What follows `bridge` when it reaches a host through a transport: the
/// client folder, then, optionally, `--floti <path>`, the full path of floti
/// on the host's computer, then, optionally, `--as-written` for a program
/// that reads the line from its own command line as written (`wsl.exe` on
/// this PC), then `--` and the program with its arguments, each kept as the
/// OS gave it.
fn bridge_through(args: &[OsString]) -> Option<(OsString, Transport)> {
    let (folder, mut rest) = args.split_first()?;
    let mut floti: Option<String> = None;
    if let [flag, path, more @ ..] = rest
        && flag == "--floti"
    {
        let path = path.to_str()?;
        if let Some(problem) = remote_floti_problem(path) {
            eprintln!("floti bridge: {problem}");
            return None;
        }
        floti = Some(path.to_owned());
        rest = more;
    }
    let mut as_written = false;
    if let [flag, more @ ..] = rest
        && flag == "--as-written"
    {
        as_written = true;
        rest = more;
    }
    let [separator, program, args @ ..] = rest else {
        return None;
    };
    (!folder.is_empty() && separator == "--" && !program.is_empty()).then(|| {
        (
            folder.clone(),
            Transport {
                program: program.clone(),
                args: args.to_vec(),
                floti,
                as_written,
            },
        )
    })
}

/// What follows `host`: nothing, or `--desktop <program>` and any number of
/// `--desktop-arg <arg>`, each a path or argument kept as the OS gave it,
/// and `--after <pid>` from a host relaunching itself on a new floti.
fn host_options(args: &[OsString]) -> Option<HostOptions> {
    let mut args = args.iter();
    let mut desktop: Option<DesktopCommand> = None;
    let mut after = None;
    while let Some(flag) = args.next() {
        let value = args.next().filter(|value| !value.is_empty())?.clone();
        if flag == "--after" && after.is_none() {
            after = Some(value.to_str()?.parse().ok()?);
        } else if flag == "--desktop" && desktop.is_none() {
            desktop = Some(DesktopCommand {
                program: value,
                args: Vec::new(),
            });
        } else if flag == "--desktop-arg" {
            desktop.as_mut()?.args.push(value);
        } else {
            return None;
        }
    }
    Some(HostOptions { desktop, after })
}

fn keeper(data: &Path, runtime: &Path) -> ExitCode {
    match floti_host::keeper::run_keeper(data, runtime) {
        Ok(()) => ExitCode::SUCCESS,
        Err((status, err)) => {
            log_line!("floti keeper: {err}");
            ExitCode::from(status)
        }
    }
}

fn host(options: HostOptions) -> ExitCode {
    match floti_host::run_host(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err @ Error::AlreadyRunning(_)) => {
            log_line!("floti host: {err}");
            ExitCode::from(ALREADY_RUNNING_EXIT)
        }
        Err(err) => {
            log_line!("floti host: {err}");
            ExitCode::FAILURE
        }
    }
}
