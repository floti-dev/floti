use std::path::Path;

use super::{
    Account, HostStart, HostStartup, OnConnect, START_ON_CONNECT_FILE, SaidLogin, StartupKind,
    linux, macos, windows,
};

const WINDOWS_BINARY: &str = r"C:\Program Files\Floti App\floti.exe";
const UNIX_BINARY: &str = "/opt/Floti App/bin/floti";

/// The text between `<open>` and `</open>`.
fn section<'a>(contents: &'a str, open: &str) -> &'a str {
    let start = contents
        .find(&format!("<{open}>"))
        .unwrap_or_else(|| panic!("no <{open}> in:\n{contents}"));
    let end = contents
        .find(&format!("</{open}>"))
        .unwrap_or_else(|| panic!("no </{open}> in:\n{contents}"));
    &contents[start..end]
}

#[test]
fn windows_registers_nothing_and_names_the_logon_task_an_earlier_floti_left() {
    // Whatever the binary, and with no user to name: nothing is generated.
    for binary in [WINDOWS_BINARY, "floti.exe", ""] {
        assert_eq!(
            windows::Native.host_start(Path::new(binary)).unwrap(),
            HostStart::WhenNeeded {
                leftover: windows::LEFTOVER_TASK
            }
        );
    }
    assert_eq!(windows::LEFTOVER_TASK.name, "Floti host");
    assert_eq!(windows::LEFTOVER_TASK.file_name, "Floti host.xml");
}

#[test]
fn macos_definition_is_a_launch_agent_that_runs_the_path_as_one_argument() {
    let def = macos::launch_agent(Path::new(UNIX_BINARY)).unwrap();
    assert_eq!(def.kind, StartupKind::LaunchAgent);
    assert_eq!(def.name, "dev.floti.host");
    assert_eq!(def.file_name, "dev.floti.host.plist");
    assert_eq!(def.user_folder, "Library/LaunchAgents");
    let plist = &def.contents;

    assert!(
        plist.contains("<key>Label</key>\n\t<string>dev.floti.host</string>"),
        "{plist}"
    );
    // The path is one element of ProgramArguments, spaces and all, then `host`.
    let args = section(plist, "array");
    assert_eq!(
        args.matches("<string>").count(),
        2,
        "two arguments in:\n{args}"
    );
    assert!(
        args.contains("<string>/opt/Floti App/bin/floti</string>\n\t\t<string>host</string>"),
        "{args}"
    );
    assert!(plist.contains("<key>RunAtLoad</key>\n\t<true/>"), "{plist}");
    assert!(
        plist.contains("<key>LimitLoadToSessionType</key>\n\t<string>Aqua</string>"),
        "{plist}"
    );

    // Never a LaunchDaemon: no user or group to run as, no system folder.
    for absent in [
        "LaunchDaemons",
        "<key>UserName</key>",
        "<key>GroupName</key>",
        "<key>InitGroups</key>",
        "root",
    ] {
        assert!(!plist.contains(absent), "found {absent} in:\n{plist}");
    }
}

#[test]
fn macos_definition_escapes_the_path_and_refuses_a_relative_one() {
    let def = macos::launch_agent(Path::new("/Users/someone/R&D <x>/floti")).unwrap();
    assert!(
        def.contents
            .contains("<string>/Users/someone/R&amp;D &lt;x&gt;/floti</string>"),
        "{}",
        def.contents
    );
    assert_eq!(def.file_bytes(), def.contents.as_bytes());
    assert!(macos::launch_agent(Path::new("bin/floti")).is_err());
    assert!(macos::launch_agent(Path::new("/opt/floti\nhost")).is_err());
}

#[test]
fn linux_definition_is_a_user_unit_wanted_by_default_target_with_the_path_quoted() {
    let def = linux::user_unit(Path::new(UNIX_BINARY)).unwrap();
    assert_eq!(def.kind, StartupKind::SystemdUserUnit);
    assert_eq!(def.name, "floti.service");
    assert_eq!(def.file_name, "floti.service");
    assert_eq!(def.user_folder, ".config/systemd/user");
    let unit = &def.contents;

    let exec: Vec<&str> = unit
        .lines()
        .filter(|line| line.starts_with("ExecStart="))
        .collect();
    assert_eq!(
        exec,
        [r#"ExecStart="/opt/Floti App/bin/floti" host"#],
        "{unit}"
    );

    let wanted: Vec<&str> = unit
        .lines()
        .filter(|line| line.starts_with("WantedBy="))
        .collect();
    assert_eq!(wanted, ["WantedBy=default.target"], "{unit}");

    // The host alone is signalled and killed, so the session keeper in the
    // unit's control group outlives a host that dies, and only a host that
    // ended with a failure (a crash or a kill) is started again.
    let service: Vec<&str> = unit
        .lines()
        .filter(|line| {
            [
                "KillMode=",
                "Restart=",
                "RestartSec=",
                "SuccessExitStatus=",
                "RestartPreventExitStatus=",
            ]
            .iter()
            .any(|key| line.starts_with(key))
        })
        .collect();
    // A host that exits because another already runs on its folders is not
    // a failure, and is not started again every second.
    assert_eq!(
        service,
        [
            "KillMode=process",
            "Restart=on-failure",
            "RestartSec=1",
            "SuccessExitStatus=3",
            "RestartPreventExitStatus=3"
        ],
        "{unit}"
    );
    assert_eq!(crate::ALREADY_RUNNING_EXIT, 3);

    for absent in [
        "User=",
        "Group=",
        "multi-user.target",
        "graphical.target",
        "sysinit.target",
        "RequiredBy=",
    ] {
        assert!(!unit.contains(absent), "found {absent} in:\n{unit}");
    }
}

#[test]
fn linux_definition_escapes_what_systemd_would_expand() {
    let def = linux::user_unit(Path::new(r#"/home/someone/50% "$HOME" \x/floti"#)).unwrap();
    assert!(
        def.contents
            .contains(r#"ExecStart="/home/someone/50%% \"$$HOME\" \\x/floti" host"#),
        "{}",
        def.contents
    );
    assert_eq!(def.file_bytes(), def.contents.as_bytes());
    assert!(linux::user_unit(Path::new("floti")).is_err());
    assert!(linux::user_unit(Path::new("/opt/floti\nExecStartPre=/bin/x")).is_err());
}

#[test]
fn macos_and_linux_start_the_host_at_sign_in_through_their_definitions() {
    let binary = Path::new(UNIX_BINARY);
    assert_eq!(
        macos::Native.host_start(binary).unwrap(),
        HostStart::AtSignIn(macos::launch_agent(binary).unwrap())
    );
    assert_eq!(
        linux::Native.host_start(binary).unwrap(),
        HostStart::AtSignIn(linux::user_unit(binary).unwrap())
    );
    assert!(linux::Native.host_start(Path::new("floti")).is_err());
}

#[test]
fn native_start_runs_this_binary_where_it_starts_at_sign_in() {
    let binary = std::env::current_exe().unwrap();
    match super::Native.host_start(&binary).unwrap() {
        HostStart::AtSignIn(def) => {
            assert!(def.contents.contains("host"), "{}", def.contents);
        }
        HostStart::WhenNeeded { leftover } => assert_eq!(leftover, windows::LEFTOVER_TASK),
    }
}

/// Generating a definition registers nothing: the generators compose text and
/// reach neither the file system, nor a process, nor the OS's own tools.
#[test]
fn generating_any_definition_registers_nothing_with_the_os() {
    let sources = [
        ("mod.rs", include_str!("mod.rs")),
        ("windows.rs", include_str!("windows.rs")),
        ("macos.rs", include_str!("macos.rs")),
        ("linux.rs", include_str!("linux.rs")),
    ];
    let forbidden = [
        "std::process",
        "Command::new",
        "std::fs",
        "fs::",
        "tokio::",
        "std::net",
        "unsafe",
        "windows_sys",
        "libc::",
        "schtasks",
        "launchctl",
        "systemctl",
    ];
    for (file, source) in sources {
        for (number, line) in source.lines().enumerate() {
            for word in forbidden {
                assert!(
                    !line.contains(word),
                    "startup/{file}:{} uses {word}: {line}",
                    number + 1
                );
            }
        }
    }
}

fn env_with(vars: &[(&str, &str)]) -> crate::platform::folders::UserEnv {
    crate::platform::folders::UserEnv {
        home: None,
        vars: vars
            .iter()
            .map(|(name, value)| ((*name).into(), (*value).into()))
            .collect(),
    }
}

/// One sentence, ending at its only full stop.
fn assert_one_sentence(text: &str) {
    assert_eq!(text.matches(". ").count(), 0, "{text}");
    assert!(text.ends_with('.'), "{text}");
}

/// One sentence that says where the host starts.
fn assert_one_sentence_about_sign_in(refusal: &str) {
    assert!(
        refusal.starts_with("The Floti host starts at your sign-in"),
        "{refusal}"
    );
    assert_one_sentence(refusal);
}

/// The OSes whose host starts at the user's sign-in.
fn at_sign_in() -> [(&'static str, &'static dyn HostStartup); 2] {
    [("macOS", &macos::Native), ("Linux", &linux::Native)]
}

/// Each SSH server's variables, set as one sets them.
const SSH_LOGINS: [(&str, &str); 3] = [
    ("SSH_CONNECTION", "203.0.113.9 50022 192.0.2.1 22"),
    ("SSH_CLIENT", "203.0.113.9 50022 22"),
    ("SSH_TTY", "/dev/pts/3"),
];

#[test]
fn s5_on_macos_and_linux_a_start_from_an_ssh_session_is_refused_in_one_sentence() {
    for (os, startup) in at_sign_in() {
        for var in SSH_LOGINS {
            let refusal = startup
                .launch_refusal(&env_with(&[var]), Account::User)
                .unwrap_or_else(|| panic!("{os}: {} set, yet the host would start", var.0));
            assert_one_sentence_about_sign_in(&refusal);
            assert!(refusal.contains("SSH"), "{refusal}");
        }
        assert_eq!(
            startup.launch_refusal(&env_with(&[("SSH_CONNECTION", "")]), Account::User),
            None,
            "{os}: an empty variable is no SSH session"
        );
    }
}

#[test]
fn on_windows_a_start_from_an_ssh_session_is_not_refused() {
    // `floti connect` over the user's own ssh is how another computer starts
    // the host there.
    for var in SSH_LOGINS {
        assert_eq!(
            windows::Native.launch_refusal(&env_with(&[var]), Account::User),
            None,
            "{} set",
            var.0
        );
    }
}

#[test]
fn s5_a_start_as_root_or_a_service_account_is_refused_in_one_sentence_on_every_os() {
    for (os, startup) in at_sign_in() {
        // From an SSH session or not.
        for env in [env_with(&[]), env_with(&[SSH_LOGINS[0]])] {
            let refusal = startup
                .launch_refusal(&env, Account::Privileged("root"))
                .unwrap_or_else(|| panic!("{os}: running as root, yet the host would start"));
            assert_one_sentence_about_sign_in(&refusal);
        }
        let refusal = startup
            .launch_refusal(&env_with(&[]), Account::Privileged("root"))
            .unwrap();
        assert!(refusal.contains("root"), "{os}: {refusal}");
    }
    for name in [
        "the SYSTEM account",
        "the LOCAL SERVICE account",
        "the NETWORK SERVICE account",
    ] {
        for env in [env_with(&[]), env_with(&[SSH_LOGINS[0]])] {
            let refusal = windows::Native
                .launch_refusal(&env, Account::Privileged(name))
                .unwrap_or_else(|| panic!("running as {name}, yet the host would start"));
            assert_eq!(
                refusal,
                format!("The Floti host runs as you, not as {name}, so it was not started.")
            );
            assert_one_sentence(&refusal);
        }
    }
}

#[test]
fn s5_a_start_as_the_user_is_not_refused() {
    let every_os: [&dyn HostStartup; 3] = [&macos::Native, &linux::Native, &windows::Native];
    for startup in every_os {
        for account in [Account::User, Account::Unknown] {
            assert_eq!(startup.launch_refusal(&env_with(&[]), account), None);
        }
    }
    // The tests run as an ordinary user, never root or a service account.
    assert!(
        !matches!(super::account(), Account::Privileged(_)),
        "{:?}",
        super::account()
    );
}

// ---------------------------------------------------------------------------
// Whether floti connect starts a host
// ---------------------------------------------------------------------------

/// A data folder with `floti setup`'s start-on-connect record in it, or
/// without.
fn data_folder(recorded: bool) -> crate::testkit::TestDirs {
    let dirs = crate::testkit::TestDirs::new();
    std::fs::create_dir_all(&dirs.data).unwrap();
    if recorded {
        std::fs::write(dirs.data.join(START_ON_CONNECT_FILE), "on connect").unwrap();
    }
    dirs
}

/// Every login a test can say: elevated or not or unknown, with a desktop
/// session or not or unknown.
fn every_login() -> Vec<SaidLogin> {
    let mut logins = Vec::new();
    for elevated in [Some(false), Some(true), None] {
        for desktop_session in [Some(false), Some(true), None] {
            logins.push(SaidLogin {
                elevated,
                desktop_session,
            });
        }
    }
    logins
}

#[test]
fn s5_on_macos_and_linux_connect_starts_a_host_only_where_setup_recorded_it_whatever_the_login() {
    for (os, startup) in at_sign_in() {
        for login in every_login() {
            assert_eq!(
                startup.on_connect(&data_folder(false).data, &login),
                OnConnect::NoHost,
                "{os}, {login:?}"
            );
            // As it was: the host starts with the connection's environment.
            assert_eq!(
                startup.on_connect(&data_folder(true).data, &login),
                OnConnect::Start { env_remove: &[] },
                "{os}, {login:?}"
            );
        }
    }
}

#[test]
fn on_windows_with_nobody_at_the_desktop_the_login_starts_a_host_without_the_ssh_variables() {
    let start = OnConnect::Start {
        env_remove: &["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"],
    };
    for recorded in [false, true] {
        let dirs = data_folder(recorded);
        for login in [
            // Nobody signed in at the desktop, elevated or not.
            SaidLogin {
                elevated: Some(false),
                desktop_session: Some(false),
            },
            SaidLogin {
                elevated: Some(true),
                desktop_session: Some(false),
            },
            // Not told of a desktop session, a login that is not elevated
            // starts one.
            SaidLogin {
                elevated: Some(false),
                desktop_session: None,
            },
            SaidLogin {
                elevated: None,
                desktop_session: None,
            },
        ] {
            assert_eq!(
                windows::Native.on_connect(&dirs.data, &login),
                start,
                "recorded: {recorded}, {login:?}"
            );
        }
    }
}

#[test]
fn on_windows_with_the_user_at_the_desktop_the_host_starts_there_and_an_elevated_login_never_starts_it_itself()
 {
    for recorded in [false, true] {
        for (elevated, desktop_session, or_from_login) in [
            (Some(true), Some(true), None),
            // Elevated, and not told whether the user is there.
            (Some(true), None, None),
            (Some(false), Some(true), Some(&super::SSH_VARS[..])),
            (None, Some(true), Some(&super::SSH_VARS[..])),
        ] {
            let login = SaidLogin {
                elevated,
                desktop_session,
            };
            assert_eq!(
                windows::Native.on_connect(&data_folder(recorded).data, &login),
                OnConnect::StartAtDesktop { or_from_login },
                "recorded: {recorded}, {login:?}"
            );
        }
    }
}

#[test]
fn the_test_login_variable_says_the_login_connect_decides_by() {
    for (said, elevated, desktop_session) in [
        ("plain", false, false),
        ("at-desktop", false, true),
        ("elevated", true, false),
        ("elevated-at-desktop", true, true),
    ] {
        let login = super::this_login(&env_with(&[(super::LOGIN_TEST_VAR, said)]));
        assert_eq!(login.elevated(), Some(elevated), "{said}");
        assert_eq!(login.desktop_session().unwrap(), desktop_session, "{said}");
    }
}

// ---------------------------------------------------------------------------
// Taking an entry out again, for floti uninstall
// ---------------------------------------------------------------------------

mod unregistering {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::io;
    use std::path::{Path, PathBuf};

    use super::super::register::{
        HandedOver, HostHandOver, LeftoverRemoved, Linger, OsCommand, Ran, SignInSystem, Started,
        WANTS_FOLDER, leftovers_at_start, leftovers_line, lingering_on, register_and_start,
        remove_leftover_task, remove_leftovers, start_registered, unregister,
    };
    use super::super::{HostStart, StartupDefinition, linux, macos, windows};
    use super::UNIX_BINARY;
    use crate::platform::folders::{CONFIG_READ_ONLY_VAR, UserEnv};
    use crate::testkit::TestDirs;

    /// An OS that answers each command line it is given from `answers`,
    /// succeeding with nothing written where it has none, and records every
    /// command it was given.
    #[derive(Default)]
    struct FakeOs {
        answers: HashMap<String, Ran>,
        ran: RefCell<Vec<String>>,
    }

    impl FakeOs {
        /// Each command line with whether it succeeds and what it prints;
        /// one that fails says `<line> refused` on standard error.
        fn answering(answers: &[(&str, bool, &str)]) -> Self {
            Self {
                answers: answers
                    .iter()
                    .map(|(line, success, stdout)| {
                        let ran = Ran {
                            success: *success,
                            stdout: (*stdout).to_owned(),
                            stderr: if *success {
                                String::new()
                            } else {
                                format!("{line} refused")
                            },
                        };
                        ((*line).to_owned(), ran)
                    })
                    .collect(),
                ran: RefCell::default(),
            }
        }

        fn ran(&self) -> Vec<String> {
            self.ran.borrow().clone()
        }
    }

    impl SignInSystem for FakeOs {
        fn run(&self, command: &OsCommand) -> io::Result<Ran> {
            let line = command.described();
            self.ran.borrow_mut().push(line.clone());
            Ok(self.answers.get(&line).cloned().unwrap_or(Ran {
                success: true,
                ..Ran::default()
            }))
        }

        fn desktop_session(&self) -> io::Result<bool> {
            Ok(true)
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    const QUERY: &str = "schtasks /Query /FO CSV /NH";
    const DELETE: &str = "schtasks /Delete /TN Floti host /F";
    const LISTED: &str =
        "\"\\Floti host\",\"N/A\",\"Running\"\r\n\"\\Other\",\"N/A\",\"Ready\"\r\n";

    const TASK: super::super::LeftoverTask = windows::LEFTOVER_TASK;

    const BOTH: LeftoverRemoved = LeftoverRemoved {
        task: true,
        file: true,
    };
    const NEITHER: LeftoverRemoved = LeftoverRemoved {
        task: false,
        file: false,
    };

    /// Never `schtasks /End` or `/Run`: deleting a task leaves the host it
    /// started running, and starts nothing.
    fn assert_only_query_and_delete(os: &FakeOs) {
        for line in os.ran() {
            assert!(line == QUERY || line == DELETE, "ran {line}");
        }
    }

    #[test]
    fn a_listed_leftover_logon_task_is_deleted_and_its_xml_and_folder_go() {
        let dirs = TestDirs::new();
        let xml = dirs.data.join("startup").join("Floti host.xml");
        write(&xml, "<Task/>");
        let os = FakeOs::answering(&[(QUERY, true, LISTED)]);

        assert_eq!(remove_leftover_task(&os, &TASK, &dirs.data), Ok(BOTH));
        assert_eq!(os.ran(), [QUERY, DELETE]);
        assert!(!xml.exists());
        assert!(!dirs.data.join("startup").exists(), "its emptied folder");
        assert_only_query_and_delete(&os);
    }

    #[test]
    fn a_leftover_task_that_is_not_listed_is_not_found_and_nothing_is_deleted() {
        let dirs = TestDirs::new();
        let os = FakeOs::answering(&[(QUERY, true, "\"\\Other\",\"N/A\",\"Ready\"\r\n")]);
        assert_eq!(remove_leftover_task(&os, &TASK, &dirs.data), Ok(NEITHER));
        assert_eq!(os.ran(), [QUERY]);
        // A startup folder holding something else stays.
        let note = dirs.data.join("startup").join("note.txt");
        write(&note, "mine");
        assert_eq!(remove_leftover_task(&os, &TASK, &dirs.data), Ok(NEITHER));
        assert!(note.exists());
    }

    #[test]
    fn a_leftover_xml_whose_task_is_gone_still_goes() {
        let dirs = TestDirs::new();
        let xml = dirs.data.join("startup").join("Floti host.xml");
        write(&xml, "<Task/>");
        let os = FakeOs::answering(&[(QUERY, true, "")]);
        assert_eq!(
            remove_leftover_task(&os, &TASK, &dirs.data),
            Ok(LeftoverRemoved {
                task: false,
                file: true
            })
        );
        assert_eq!(os.ran(), [QUERY]);
        assert!(!xml.exists());

        // Said as what it was: the XML, not the task.
        write(&xml, "<Task/>");
        let gone = FakeOs::answering(&[(QUERY, true, "")]);
        assert_eq!(
            leftovers_line(&gone, &HostStart::WhenNeeded { leftover: TASK }, &dirs.data),
            Some(format!(
                "Deleted {}, the XML of the logon task \"Floti host\" an earlier floti registered, whose task was gone already.",
                xml.display()
            ))
        );
    }

    #[test]
    fn a_refused_delete_or_listing_says_schtasks_own_last_line() {
        let dirs = TestDirs::new();
        let os = FakeOs::answering(&[(QUERY, true, LISTED), (DELETE, false, "")]);
        assert_eq!(
            remove_leftover_task(&os, &TASK, &dirs.data),
            Err(format!("{DELETE} refused"))
        );
        let os = FakeOs::answering(&[(QUERY, false, "")]);
        assert_eq!(
            remove_leftover_task(&os, &TASK, &dirs.data),
            Err(format!("{QUERY} refused"))
        );
    }

    #[test]
    fn deleting_the_leftover_task_is_said_in_one_line_and_a_refusal_is_a_warning_naming_the_fix() {
        let dirs = TestDirs::new();
        let when_needed = HostStart::WhenNeeded { leftover: TASK };
        let os = FakeOs::answering(&[(QUERY, true, LISTED)]);
        assert_eq!(
            leftovers_line(&os, &when_needed, &dirs.data).as_deref(),
            Some(
                "Deleted the logon task \"Floti host\" an earlier floti registered; the Floti host starts when Floti or a connection needs it."
            )
        );
        let nothing = FakeOs::answering(&[(QUERY, true, "")]);
        assert_eq!(leftovers_line(&nothing, &when_needed, &dirs.data), None);
        let refused = FakeOs::answering(&[(QUERY, true, LISTED), (DELETE, false, "")]);
        assert_eq!(
            leftovers_line(&refused, &when_needed, &dirs.data).as_deref(),
            Some(
                "Warning: the logon task \"Floti host\" an earlier floti registered was not deleted (schtasks /Delete /TN Floti host /F refused); schtasks /Delete /TN \"Floti host\" /F deletes it."
            )
        );
        assert_only_query_and_delete(&refused);
        let at_sign_in = FakeOs::answering(&[]);
        assert_eq!(
            leftovers_line(&at_sign_in, &HostStart::AtSignIn(unit()), &dirs.data),
            None
        );
        assert!(at_sign_in.ran().is_empty());
    }

    #[test]
    fn a_host_deletes_the_leftover_task_at_its_start_unless_it_runs_read_only() {
        let dirs = TestDirs::new();
        let when_needed = HostStart::WhenNeeded { leftover: TASK };
        let user = |vars: &[(&str, &str)]| UserEnv {
            home: None,
            vars: vars
                .iter()
                .map(|(name, value)| ((*name).into(), (*value).into()))
                .collect(),
        };

        // A development or check host beside the installed Floti asks nothing.
        let read_only = FakeOs::answering(&[(QUERY, true, LISTED)]);
        let env = user(&[(CONFIG_READ_ONLY_VAR, "1")]);
        assert_eq!(
            leftovers_at_start(&read_only, &when_needed, &dirs.data, &env),
            None
        );
        assert!(read_only.ran().is_empty(), "{:?}", read_only.ran());

        let os = FakeOs::answering(&[(QUERY, true, LISTED)]);
        let line = leftovers_at_start(&os, &when_needed, &dirs.data, &user(&[])).unwrap();
        assert!(
            line.starts_with("Deleted the logon task \"Floti host\""),
            "{line}"
        );
        assert_eq!(os.ran(), [QUERY, DELETE]);
        assert_only_query_and_delete(&os);
    }

    #[test]
    fn only_a_start_when_needed_has_leftovers_to_remove() {
        let dirs = TestDirs::new();
        let os = FakeOs::answering(&[(QUERY, true, LISTED)]);
        let at_sign_in = HostStart::AtSignIn(unit());
        assert_eq!(remove_leftovers(&os, &at_sign_in, &dirs.data), Ok(NEITHER));
        assert!(os.ran().is_empty(), "{:?}", os.ran());
        let when_needed = HostStart::WhenNeeded { leftover: TASK };
        assert_eq!(
            remove_leftovers(&os, &when_needed, &dirs.data),
            Ok(LeftoverRemoved {
                task: true,
                file: false
            })
        );
        assert_eq!(os.ran(), [QUERY, DELETE]);
    }

    fn agent() -> StartupDefinition {
        macos::launch_agent(Path::new(UNIX_BINARY)).unwrap()
    }

    fn plist(dirs: &TestDirs) -> PathBuf {
        dirs.home
            .join("Library")
            .join("LaunchAgents")
            .join("dev.floti.host.plist")
    }

    #[test]
    fn a_loaded_launch_agent_is_booted_out_and_its_property_list_goes() {
        let dirs = TestDirs::new();
        write(&plist(&dirs), "<plist/>");
        let os = FakeOs::answering(&[("id -u", true, "501\n")]);

        assert_eq!(unregister(&os, &agent(), &dirs.home), Ok(true));
        assert_eq!(
            os.ran(),
            [
                "id -u",
                "launchctl print gui/501",
                "launchctl print gui/501/dev.floti.host",
                "launchctl bootout gui/501/dev.floti.host"
            ]
        );
        assert!(!plist(&dirs).exists());
    }

    #[test]
    fn with_nobody_at_the_screen_the_property_list_still_goes_and_nothing_else_runs() {
        let dirs = TestDirs::new();
        write(&plist(&dirs), "<plist/>");
        let os = FakeOs::answering(&[
            ("id -u", true, "501\n"),
            ("launchctl print gui/501", false, ""),
        ]);
        assert_eq!(unregister(&os, &agent(), &dirs.home), Ok(true));
        assert_eq!(os.ran(), ["id -u", "launchctl print gui/501"]);
        assert!(!plist(&dirs).exists());
        // Again: neither loaded nor there.
        assert_eq!(unregister(&os, &agent(), &dirs.home), Ok(false));
    }

    #[test]
    fn a_launch_agent_launchd_has_not_loaded_is_not_booted_out() {
        let dirs = TestDirs::new();
        let os = FakeOs::answering(&[
            ("id -u", true, "501\n"),
            ("launchctl print gui/501/dev.floti.host", false, ""),
        ]);
        assert_eq!(unregister(&os, &agent(), &dirs.home), Ok(false));
        assert!(!os.ran().iter().any(|line| line.contains("bootout")));
    }

    fn unit() -> StartupDefinition {
        linux::user_unit(Path::new(UNIX_BINARY)).unwrap()
    }

    /// The unit's file and the link `systemctl enable` makes for it.
    fn unit_files(dirs: &TestDirs) -> (PathBuf, PathBuf) {
        let folder = dirs.home.join(".config").join("systemd").join("user");
        (
            folder.join("floti.service"),
            folder.join(WANTS_FOLDER).join("floti.service"),
        )
    }

    #[test]
    fn an_enabled_unit_is_disabled_and_stopped_its_file_goes_and_the_manager_reloads() {
        let dirs = TestDirs::new();
        let (file, wants) = unit_files(&dirs);
        write(&file, "[Unit]");
        write(&wants, "the link systemctl enable made");
        let os = FakeOs::default();

        assert_eq!(unregister(&os, &unit(), &dirs.home), Ok(true));
        assert_eq!(
            os.ran(),
            [
                "systemctl --user show-environment",
                "systemctl --user disable --now floti.service",
                "systemctl --user daemon-reload"
            ]
        );
        assert!(!file.exists() && !wants.exists());
        // Again: nothing there, nothing run.
        let again = FakeOs::default();
        assert_eq!(unregister(&again, &unit(), &dirs.home), Ok(false));
        assert!(again.ran().is_empty());
    }

    #[test]
    fn with_no_user_manager_the_unit_and_its_link_go_by_hand() {
        let dirs = TestDirs::new();
        let (file, wants) = unit_files(&dirs);
        write(&file, "[Unit]");
        write(&wants, "the link systemctl enable made");
        let os = FakeOs::answering(&[("systemctl --user show-environment", false, "")]);

        assert_eq!(unregister(&os, &unit(), &dirs.home), Ok(true));
        assert_eq!(os.ran(), ["systemctl --user show-environment"]);
        assert!(!file.exists() && !wants.exists());
    }

    #[test]
    fn a_link_left_without_its_unit_goes_without_asking_systemctl() {
        let dirs = TestDirs::new();
        let (_, wants) = unit_files(&dirs);
        write(&wants, "a link to a unit that is gone");
        let os = FakeOs::default();
        assert_eq!(unregister(&os, &unit(), &dirs.home), Ok(true));
        assert!(os.ran().is_empty(), "{:?}", os.ran());
        assert!(!wants.exists());
    }

    /// A running host as registering meets it: asking it to hand over is
    /// recorded among the OS's commands, as `hand over`, so the order of the
    /// two shows; it hands over, or refuses with `refused`.
    struct FakeHost<'a> {
        os: &'a FakeOs,
        answers: Result<HandedOver, &'static str>,
    }

    const HAND_OVER: &str = "hand over";

    impl HostHandOver for FakeHost<'_> {
        fn hand_over(&self) -> Result<HandedOver, String> {
            self.os.ran.borrow_mut().push(HAND_OVER.to_owned());
            self.answers.map_err(str::to_owned)
        }
    }

    const LOADED_AGENT: &str = "launchctl print gui/501/dev.floti.host";

    #[test]
    fn a_loaded_agent_that_changed_is_booted_out_only_once_its_running_host_has_handed_over_and_exited()
     {
        let dirs = TestDirs::new();
        write(&plist(&dirs), "<plist>an earlier floti's</plist>");
        let os = FakeOs::answering(&[("id -u", true, "501\n")]);
        let host = FakeHost {
            os: &os,
            answers: Ok(HandedOver::Exited),
        };

        assert_eq!(
            register_and_start(&os, &host, &agent(), &dirs.home, Linger::ByComputer),
            Ok(Started::Running)
        );
        assert_eq!(
            os.ran(),
            [
                "id -u",
                "launchctl print gui/501",
                LOADED_AGENT,
                HAND_OVER,
                "launchctl bootout gui/501/dev.floti.host",
                format!("launchctl bootstrap gui/501 {}", plist(&dirs).display()).as_str(),
                "launchctl kickstart gui/501/dev.floti.host",
            ]
        );
        assert_eq!(std::fs::read(plist(&dirs)).unwrap(), agent().file_bytes());
    }

    #[test]
    fn with_no_host_running_a_changed_agent_is_replaced_as_before() {
        let dirs = TestDirs::new();
        let os = FakeOs::answering(&[("id -u", true, "501\n")]);
        let host = FakeHost {
            os: &os,
            answers: Ok(HandedOver::NoHost),
        };
        assert_eq!(
            register_and_start(&os, &host, &agent(), &dirs.home, Linger::ByComputer),
            Ok(Started::Running)
        );
        let ran = os.ran();
        let asked = ran.iter().position(|line| line == HAND_OVER).unwrap();
        let bootout = ran
            .iter()
            .position(|line| line.contains("bootout"))
            .unwrap();
        assert!(asked < bootout, "{ran:?}");
    }

    #[test]
    fn a_registered_service_starts_the_host_and_nothing_is_registered_for_it() {
        let dirs = TestDirs::new();
        let os = FakeOs::answering(&[("id -u", true, "501\n"), (LOADED_AGENT, false, "")]);
        assert_eq!(start_registered(&os, &agent(), &dirs.home), Ok(false));
        assert!(!plist(&dirs).exists());

        write(
            &plist(&dirs),
            std::str::from_utf8(&agent().file_bytes()).unwrap(),
        );
        assert_eq!(start_registered(&os, &agent(), &dirs.home), Ok(true));
        let ran = os.ran();
        assert!(
            ran.iter()
                .any(|line| line.starts_with("launchctl bootstrap gui/501 ")),
            "{ran:?}"
        );
        assert_eq!(
            ran.last().unwrap(),
            "launchctl kickstart gui/501/dev.floti.host"
        );
    }

    #[test]
    fn a_host_that_does_not_hand_over_leaves_the_loaded_agent_and_its_property_list_as_they_were() {
        let dirs = TestDirs::new();
        write(&plist(&dirs), "<plist>an earlier floti's</plist>");
        let os = FakeOs::answering(&[("id -u", true, "501\n")]);
        let host = FakeHost {
            os: &os,
            answers: Err("the host did not answer within 60s"),
        };

        assert_eq!(
            register_and_start(&os, &host, &agent(), &dirs.home, Linger::ByComputer),
            Err("the running host did not hand its sessions over, so the LaunchAgent was not replaced: the host did not answer within 60s".to_owned())
        );
        assert_eq!(
            os.ran(),
            ["id -u", "launchctl print gui/501", LOADED_AGENT, HAND_OVER]
        );
        // Unchanged on disk, so the next setup still finds it changed.
        assert_eq!(
            std::fs::read_to_string(plist(&dirs)).unwrap(),
            "<plist>an earlier floti's</plist>"
        );
    }

    #[test]
    fn an_unchanged_or_unloaded_agent_and_the_user_unit_ask_no_host_to_hand_over() {
        let dirs = TestDirs::new();
        let os = FakeOs::answering(&[("id -u", true, "501\n")]);
        let host = FakeHost {
            os: &os,
            answers: Err("asked"),
        };
        write(
            &plist(&dirs),
            std::str::from_utf8(&agent().file_bytes()).unwrap(),
        );
        assert_eq!(
            register_and_start(&os, &host, &agent(), &dirs.home, Linger::ByComputer),
            Ok(Started::Running)
        );

        let unloaded = FakeOs::answering(&[("id -u", true, "501\n"), (LOADED_AGENT, false, "")]);
        let host = FakeHost {
            os: &unloaded,
            answers: Err("asked"),
        };
        std::fs::remove_file(plist(&dirs)).unwrap();
        assert_eq!(
            register_and_start(&unloaded, &host, &agent(), &dirs.home, Linger::ByComputer),
            Ok(Started::Running)
        );

        // `systemctl --user start` leaves a running host running.
        let linux = FakeOs::answering(&[("systemctl get-default", true, "graphical.target\n")]);
        let host = FakeHost {
            os: &linux,
            answers: Err("asked"),
        };
        assert_eq!(
            register_and_start(&linux, &host, &unit(), &dirs.home, Linger::ByComputer),
            Ok(Started::Running)
        );
        for os in [&os, &unloaded, &linux] {
            assert!(
                !os.ran().iter().any(|line| line == HAND_OVER),
                "{:?}",
                os.ran()
            );
            assert!(
                !os.ran().iter().any(|line| line.contains("bootout")),
                "{:?}",
                os.ran()
            );
        }
    }

    #[test]
    fn lingering_is_only_read_and_on_only_when_loginctl_says_yes() {
        const SHOW: &str = "loginctl show-user 1000 --property=Linger --value";
        let on = FakeOs::answering(&[("id -u", true, "1000\n"), (SHOW, true, "yes\n")]);
        assert!(lingering_on(&on));
        assert_eq!(on.ran(), ["id -u", SHOW]);
        let off = FakeOs::answering(&[("id -u", true, "1000\n"), (SHOW, true, "no\n")]);
        assert!(!lingering_on(&off));
        let unknown = FakeOs::answering(&[("id -u", false, "")]);
        assert!(!lingering_on(&unknown));
    }
}

// ---------------------------------------------------------------------------
// What the OS's stop requests ask of the host
// ---------------------------------------------------------------------------

#[test]
fn sigterm_from_the_service_manager_hands_the_sessions_to_the_keeper_and_only_a_stop_for_good_ends_them()
 {
    use super::{StopAsks, StopRequest};
    use floti_protocol::channels::host::HostStopReason;

    let asks = |asks| StopRequest { what: "it", asks }.reason();
    assert_eq!(asks(StopAsks::HandOver), HostStopReason::Restart);
    assert_eq!(asks(StopAsks::ForGood), HostStopReason::Stop);
    assert_eq!(asks(StopAsks::SessionEnding), HostStopReason::Update);
}
