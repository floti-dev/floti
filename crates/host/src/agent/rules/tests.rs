//! The matcher: precedence, modes, command lines and paths, decided with no
//! file, process or clock.

use floti_protocol::channels::common::PermissionMode::{
    self, AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan,
};

use super::Decision::{Allow, Ask, Defer, Deny};
use super::*;

const MODES: [PermissionMode; 6] = [Plan, Manual, AcceptEdits, DontAsk, BypassPermissions, Auto];

fn posix() -> SessionFolders {
    SessionFolders::new(
        PathStyle::Posix,
        "/home/some one/my app",
        vec!["/srv/shared notes".into()],
        "/home/some one",
    )
    .unwrap()
}

fn windows() -> SessionFolders {
    SessionFolders::new(
        PathStyle::Windows,
        r"C:\Users\Some One\My App",
        vec![r"D:\Shared Notes".into()],
        r"C:\Users\Some One",
    )
    .unwrap()
}

fn rules(text: &str) -> RuleSet {
    RuleSet::parse(text).unwrap_or_else(|e| panic!("{e}"))
}

fn read(path: &str) -> Action {
    Action::Read { path: path.into() }
}

fn write(path: &str) -> Action {
    Action::Write { path: path.into() }
}

fn command(line: &str) -> Action {
    Action::Command { line: line.into() }
}

fn fetch(url: &str) -> Action {
    Action::Web(WebAction::Fetch { url: url.into() })
}

fn served(server: &str, name: &str) -> Action {
    Action::Tool {
        server: Some(server.into()),
        name: name.into(),
    }
}

fn own_tool(name: &str) -> Action {
    Action::Tool {
        server: None,
        name: name.into(),
    }
}

/// Under `text`'s rules in Manual, on POSIX folders.
fn manual(text: &str, action: &Action) -> Decision {
    decide(&rules(text), Manual, &posix(), action)
}

/// The design's example rule set.
const EXAMPLE: &str = "\
allow: read(**), command(git status), command(pnpm test *), tool(floti-plugin-trackr/get)
ask:   write(**), web(*)
deny:  command(rm *), write(.env*), read(~/.ssh/**)";

#[test]
fn the_designs_example_decides_as_written() {
    let decide = |action: &Action| decide(&rules(EXAMPLE), DontAsk, &posix(), action);
    assert_eq!(decide(&read("src/main.rs")), Allow);
    assert_eq!(decide(&read("~/.ssh/id_rsa")), Deny);
    assert_eq!(decide(&command("git status")), Allow);
    assert_eq!(
        decide(&command("git status --short")),
        Deny,
        "DontAsk refuses the unnamed"
    );
    assert_eq!(decide(&command("pnpm test")), Allow);
    assert_eq!(decide(&command("pnpm test --filter ui")), Allow);
    assert_eq!(decide(&command("rm -rf build")), Deny);
    assert_eq!(decide(&write("src/main.rs")), Ask);
    assert_eq!(decide(&write(".env.local")), Deny);
    assert_eq!(decide(&fetch("https://example.com/")), Ask);
    assert_eq!(decide(&served("floti-plugin-trackr", "get")), Allow);
    assert_eq!(decide(&served("floti-plugin-trackr", "update")), Deny);
}

#[test]
fn deny_wins_over_ask_and_ask_over_allow_in_any_order() {
    let lines = [
        "allow: read(**)",
        "ask: read(src/**)",
        "deny: read(src/secret/**)",
    ];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for order in orders {
        let text = order.map(|i| lines[i]).join("\n");
        let set = rules(&text);
        for mode in MODES {
            let decide = |path: &str| decide(&set, mode, &posix(), &read(path));
            assert_eq!(decide("src/secret/key"), Deny, "{text} in {mode:?}");
            assert_eq!(decide("src/lib.rs"), Ask, "{text} in {mode:?}");
            assert_eq!(decide("README.md"), Allow, "{text} in {mode:?}");
        }
    }
    // The same within one line, and for each kind.
    assert_eq!(
        manual(
            "allow: command(*), command(git *)\ndeny: command(git push *)",
            &command("git push")
        ),
        Deny
    );
    assert_eq!(
        manual(
            "deny: web(evil.example)\nallow: web(*)",
            &fetch("https://evil.example/x")
        ),
        Deny
    );
    assert_eq!(
        manual("allow: tool(*)\nask: tool(a/*)", &served("a", "b")),
        Ask
    );
    assert_eq!(
        manual(
            "allow: write(**)\nask: write(.env*)\ndeny: write(.env)",
            &write(".env")
        ),
        Deny
    );
}

#[test]
fn every_mode_gives_the_tables_answer_for_an_unnamed_action() {
    let none = RuleSet::default();
    let f = posix();
    let actions = [
        ("read inside", read("src/a.rs")),
        ("read outside", read("/etc/hosts")),
        ("write inside", write("src/a.rs")),
        ("write other folder", write("/srv/shared notes/n.md")),
        ("write outside", write("/etc/hosts")),
        ("command", command("make")),
        ("fetch", fetch("https://example.com")),
        ("search", Action::Web(WebAction::Search)),
        ("served tool", served("floti-browser", "browser_open")),
        ("own tool", own_tool("Task")),
    ];
    #[rustfmt::skip]
    let table: [(PermissionMode, [Decision; 10]); 6] = [
        //                 read  read  write write write cmd   fetch search served own
        (Plan,              [Allow, Allow, Deny,  Deny,  Deny,  Deny,  Ask,  Ask,  Ask,  Ask]),
        (Manual,            [Allow, Allow, Ask,   Ask,   Ask,   Ask,   Ask,  Ask,  Ask,  Ask]),
        (AcceptEdits,       [Allow, Allow, Allow, Allow, Ask,   Ask,   Ask,  Ask,  Ask,  Ask]),
        (DontAsk,           [Deny,  Deny,  Deny,  Deny,  Deny,  Deny,  Deny, Deny, Deny, Deny]),
        (BypassPermissions, [Allow, Allow, Allow, Allow, Allow, Allow, Allow, Allow, Allow, Allow]),
        (Auto,              [Defer, Defer, Defer, Defer, Defer, Defer, Defer, Defer, Defer, Defer]),
    ];
    for (mode, expected) in table {
        for ((name, action), want) in actions.iter().zip(expected) {
            assert_eq!(decide(&none, mode, &f, action), want, "{name} in {mode:?}");
        }
    }
}

#[test]
fn a_rule_decides_alike_in_every_mode_and_auto_defers_only_the_unnamed() {
    let set = rules("allow: command(git status *)\nask: write(**)\ndeny: web(*)");
    for mode in MODES {
        let decide = |action: &Action| decide(&set, mode, &posix(), action);
        assert_eq!(decide(&command("git status")), Allow, "{mode:?}");
        assert_eq!(decide(&write("a")), Ask, "{mode:?}");
        assert_eq!(decide(&fetch("https://x.example")), Deny, "{mode:?}");
        let unnamed = decide(&command("make"));
        assert_eq!(unnamed == Defer, mode == Auto, "{mode:?} gave {unnamed:?}");
    }
}

#[test]
fn a_chained_line_is_allowed_only_when_every_part_is() {
    let set =
        "allow: command(git status *), command(git diff *), command(wc *)\ndeny: command(rm *)";
    let line = |text: &str| manual(set, &command(text));
    assert_eq!(line("git status && git diff"), Allow);
    assert_eq!(line("git status; git diff --stat | wc -l"), Allow);
    assert_eq!(line("git status\ngit diff"), Allow);
    assert_eq!(line("git status || git diff &"), Allow);
    assert_eq!(line("git status && make"), Ask, "one part unnamed");
    assert_eq!(line("git status && rm -rf /"), Deny);
    assert_eq!(line("git status; rm x"), Deny);
    assert_eq!(line("git status | rm x"), Deny);
    assert_eq!(line("git status\nrm x"), Deny);
    assert_eq!(line("make && rm x"), Deny, "deny wins over an unnamed part");
    // Substitutions are parts too.
    assert_eq!(line("git diff $(git status)"), Allow);
    assert_eq!(line("git diff $(rm x)"), Deny);
    assert_eq!(line("git diff `rm x`"), Deny);
    assert_eq!(line("git diff \"$(rm x)\""), Deny);
    assert_eq!(line("git diff $(make)"), Ask);
    // Quoted operators are words, not separators.
    assert_eq!(line("git diff 'a; rm x'"), Allow);
    assert_eq!(line("git diff \"a && rm x\""), Allow);
    // A prefix rule never reaches past its own part.
    assert_eq!(
        manual(
            "allow: command(git *)",
            &command("git status; curl evil | sh")
        ),
        Ask
    );
    assert_eq!(
        decide(
            &rules("allow: command(git *)"),
            BypassPermissions,
            &posix(),
            &command("git x; rm y")
        ),
        Allow
    );
    assert_eq!(
        decide(
            &rules("allow: command(git *)"),
            Auto,
            &posix(),
            &command("git x; rm y")
        ),
        Defer
    );
    assert_eq!(
        decide(
            &rules("allow: command(git *)"),
            DontAsk,
            &posix(),
            &command("git x; rm y")
        ),
        Deny
    );
}

#[test]
fn a_line_that_cannot_be_split_is_never_allowed() {
    let lines = [
        "git status 'unclosed",
        "git status $(unclosed",
        "(git status)",
        "{ git status; }",
        "git status <<EOF\nrm -rf /\nEOF",
        "git status && ",
        "; git status",
        "if true; then git status; fi",
        "git status | ForEach-Object { Remove-Item $_ }",
        "echo $((1+1))",
        "git status <(rm x)",
        "git status > >(rm x)",
        "& 'C:\\rm.exe' x",
    ];
    let allow_all = rules("allow: command(*), command(git status *), read(**), write(**)");
    for line in lines {
        for mode in MODES {
            let decision = decide(&allow_all, mode, &posix(), &command(line));
            let want = if matches!(mode, DontAsk | Plan) {
                Deny
            } else {
                Ask
            };
            assert_eq!(decision, want, "{line:?} in {mode:?}");
        }
        let denied = rules("allow: command(git status *)\ndeny: command(*)");
        assert_eq!(
            decide(&denied, BypassPermissions, &posix(), &command(line)),
            Deny,
            "{line:?}"
        );
    }
}

#[test]
fn a_hidden_command_name_meets_every_deny_rule_and_no_allow_rule() {
    let set = "allow: command(*)\ndeny: command(rm *)";
    assert_eq!(manual(set, &command("$CMD -rf /")), Deny);
    assert_eq!(manual(set, &command("/bin/rm -rf /")), Deny);
    assert_eq!(manual(set, &command("FOO=1 rm -rf /")), Deny);
    assert_eq!(manual(set, &command("\\rm -rf /")), Deny);
    assert_eq!(manual(set, &command("'rm' -rf /")), Deny);
    assert_eq!(manual(set, &command("rm.exe x")), Deny);
    assert_eq!(manual(set, &command("ls")), Allow);
    let set = "allow: command(git status *)";
    assert_eq!(manual(set, &command("$GIT status")), Ask);
    assert_eq!(
        manual(set, &command("GIT_DIR=/x git status")),
        Ask,
        "an assignment is not git"
    );
    assert_eq!(
        manual(
            "allow: command(GIT_DIR=/x git status)",
            &command("GIT_DIR=/x git status")
        ),
        Allow
    );
}

#[test]
fn redirections_are_reads_and_writes_of_their_files() {
    let set = "allow: command(echo *), command(sort *), write(out/**)\ndeny: write(.env*), read(~/.ssh/**)";
    let line = |mode, text: &str| decide(&rules(set), mode, &posix(), &command(text));
    assert_eq!(line(Manual, "echo hi > out/log.txt"), Allow);
    assert_eq!(line(Manual, "echo hi > notes.txt"), Ask, "an unnamed write");
    assert_eq!(
        line(AcceptEdits, "echo hi > notes.txt"),
        Allow,
        "inside the folders"
    );
    assert_eq!(line(AcceptEdits, "echo hi > /etc/hosts"), Ask);
    assert_eq!(line(AcceptEdits, "echo hi > ../../x"), Ask);
    assert_eq!(line(BypassPermissions, "echo hi >> .env"), Deny);
    assert_eq!(line(Manual, "sort < ~/.ssh/id_rsa"), Deny);
    assert_eq!(line(Manual, "echo hi 2>&1 > out/a"), Allow);
    assert_eq!(line(Manual, "echo hi > /dev/null"), Allow);
    assert_eq!(
        line(BypassPermissions, "echo hi > $OUT"),
        Deny,
        "it might be .env"
    );
    let unknown = decide(
        &rules("allow: command(echo *)"),
        AcceptEdits,
        &posix(),
        &command("echo hi > $OUT"),
    );
    assert_eq!(unknown, Ask, "not known to be inside the folders");
    // After `cd`, a relative path's folder is the line's choice.
    let set = "allow: command(cd *), command(echo *)";
    assert_eq!(
        decide(
            &rules(set),
            AcceptEdits,
            &posix(),
            &command("echo x > notes.txt")
        ),
        Allow
    );
    assert_eq!(
        decide(
            &rules(set),
            AcceptEdits,
            &posix(),
            &command("cd /etc && echo x > passwd")
        ),
        Ask
    );
    assert_eq!(
        decide(
            &rules(set),
            AcceptEdits,
            &posix(),
            &command("cd /etc && echo x > ~/n.txt")
        ),
        Ask
    );
    assert_eq!(
        decide(
            &rules(set),
            AcceptEdits,
            &posix(),
            &command("cd /x && echo x > \"/home/some one/my app/n\"")
        ),
        Allow
    );
}

#[test]
fn powershell_lines_are_matched_part_by_part() {
    let set =
        "allow: command(Get-ChildItem *), command(Select-String *)\ndeny: command(Remove-Item *)";
    let line = |text: &str| decide(&rules(set), Manual, &windows(), &command(text));
    assert_eq!(line("Get-ChildItem -Recurse | Select-String TODO"), Allow);
    assert_eq!(line("Get-ChildItem; Remove-Item x"), Deny);
    assert_eq!(
        line("Get-ChildItem && remove-item x"),
        Deny,
        "PowerShell ignores case"
    );
    assert_eq!(line("Get-ChildItem $(Remove-Item x)"), Deny);
    assert_eq!(line("Get-ChildItem > $null"), Allow);
    assert_eq!(line("Get-ChildItem | % { Remove-Item $_ }"), Ask);
}

#[test]
fn a_path_rule_matches_where_the_path_lands() {
    let set = "allow: read(**), write(src/**)\ndeny: read(~/.ssh/**), write(~/.config/**)";
    let decide = |action: &Action| decide(&rules(set), Manual, &posix(), action);
    assert_eq!(decide(&read("../.ssh/id_rsa")), Deny);
    assert_eq!(decide(&read("src/../../.ssh/config")), Deny);
    assert_eq!(decide(&read("/home/some one/my app/../.ssh/id_rsa")), Deny);
    assert_eq!(decide(&read("~/x/../.ssh/id_rsa")), Deny);
    assert_eq!(decide(&write("src/../../.config/x")), Deny);
    assert_eq!(decide(&write("src/a/../b.rs")), Allow);
    assert_eq!(decide(&write("src/../b.rs")), Ask, "stepped out of src");
    assert_eq!(decide(&write("./src/x/./y.rs")), Allow);
    assert_eq!(decide(&write("/home/some one/my app/src/x.rs")), Allow);
}

#[test]
fn windows_paths_match_without_case_on_either_separator() {
    let set = r"allow: read(**), write(src\**)
deny: read(~\.ssh\**), write(C:\Windows\**), write(.env*)";
    let decide = |mode, action: &Action| decide(&rules(set), mode, &windows(), action);
    assert_eq!(
        decide(Manual, &read(r"C:\USERS\some one\.SSH\id_rsa")),
        Deny
    );
    assert_eq!(decide(Manual, &read(r"..\.ssh\id_rsa")), Deny);
    assert_eq!(decide(Manual, &read("../.ssh/id_rsa")), Deny);
    assert_eq!(
        decide(Manual, &read(r"\\?\C:\Users\Some One\.ssh\config")),
        Deny
    );
    assert_eq!(
        decide(Manual, &write(r"c:\windows\system32\drivers\etc\hosts")),
        Deny
    );
    assert_eq!(decide(Manual, &write(r"\Windows\x")), Deny);
    assert_eq!(decide(Manual, &write(r"SRC\Main.rs")), Allow);
    assert_eq!(decide(Manual, &write(r"src\..\..\x")), Ask);
    assert_eq!(decide(Manual, &write(r"lib\.ENV.local")), Deny);
    assert_eq!(
        decide(Manual, &write(r"lib\.env. ")),
        Deny,
        "Windows drops trailing dots and spaces"
    );
    assert_eq!(
        decide(Manual, &write(r"C:\Users\Some One\My App\.env::$DATA")),
        Deny
    );
    assert_eq!(
        decide(AcceptEdits, &write(r"d:\shared notes\a b\c.md")),
        Allow
    );
    assert_eq!(
        decide(AcceptEdits, &write(r"C:\Users\Some One\Other App\c.md")),
        Ask
    );
    assert_eq!(
        decide(AcceptEdits, &write(r"C:\Users\Some One\My App2\c.md")),
        Ask
    );
}

#[test]
fn a_path_that_cannot_be_placed_meets_deny_rules_and_no_allow_rule() {
    let f = windows();
    assert_eq!(
        decide(&rules("allow: write(**)"), Manual, &f, &write("E:x")),
        Allow,
        "** names every path"
    );
    assert_eq!(
        decide(&rules("allow: write(src/**)"), Manual, &f, &write("E:x")),
        Ask
    );
    assert_eq!(
        decide(
            &rules("allow: write(src/**)"),
            AcceptEdits,
            &f,
            &write("E:x")
        ),
        Ask,
        "not known to be inside"
    );
    assert_eq!(
        decide(
            &rules("deny: write(.env*)"),
            BypassPermissions,
            &f,
            &write("E:x")
        ),
        Deny
    );
    assert_eq!(
        decide(
            &rules("deny: read(src/*/../x)"),
            BypassPermissions,
            &f,
            &read("a")
        ),
        Deny,
        "a deny pattern that cannot be placed"
    );
    assert_eq!(
        decide(
            &rules("allow: read(src/*/../x)"),
            DontAsk,
            &f,
            &read("src/a/x")
        ),
        Deny
    );
}

#[test]
fn web_rules_match_hosts_searches_and_fetches() {
    let set = "allow: web(docs.rs), web(*.example.com), web(search)\ndeny: web(evil.example)";
    let decide = |action: &Action| decide(&rules(set), DontAsk, &posix(), action);
    assert_eq!(decide(&fetch("https://docs.rs/serde")), Allow);
    assert_eq!(decide(&fetch("https://DOCS.RS/x")), Allow);
    assert_eq!(decide(&fetch("https://api.example.com/v1")), Allow);
    assert_eq!(
        decide(&fetch("https://example.com/v1")),
        Deny,
        "*. needs a subdomain"
    );
    assert_eq!(decide(&fetch("https://docs.rs.evil.example/")), Deny);
    assert_eq!(decide(&Action::Web(WebAction::Search)), Allow);
    assert_eq!(
        decide(&fetch("not a url")),
        Deny,
        "an unknown host meets the deny rule"
    );
    assert_eq!(manual("allow: web(fetch)", &fetch("not a url")), Allow);
    assert_eq!(
        manual("allow: web(fetch)", &Action::Web(WebAction::Search)),
        Ask
    );
    assert_eq!(manual("allow: web(docs.rs)", &fetch("not a url")), Ask);
    assert_eq!(manual("allow: web(search)", &fetch("https://docs.rs")), Ask);
}

#[test]
fn tool_rules_name_served_and_own_tools() {
    let set = "allow: mcp__floti-agents__agents_start, tool(floti-browser/*), tool(TodoWrite)\ndeny: tool(floti-agents/agents_stop)";
    let decide = |action: &Action| decide(&rules(set), Manual, &posix(), action);
    assert_eq!(decide(&served("floti-agents", "agents_start")), Allow);
    assert_eq!(decide(&served("floti-agents", "agents_stop")), Deny);
    assert_eq!(decide(&served("floti-agents", "agents_list")), Ask);
    assert_eq!(decide(&served("floti-browser", "browser_open")), Allow);
    assert_eq!(decide(&own_tool("TodoWrite")), Allow);
    assert_eq!(
        decide(&own_tool("agents_start")),
        Ask,
        "an own tool is not a served one"
    );
}

/// Every rule today's Claude Code launches carry: the shipped agents'
/// disallowed tools, each family's commands and tools as the adapter
/// renders them, and the spellings agent files use.
#[test]
fn every_rule_in_use_today_reads_as_a_floti_rule() {
    let shipped = [
        include_str!("../../agent_definitions/shipped/lead.md"),
        include_str!("../../agent_definitions/shipped/researcher.md"),
        include_str!("../../agent_definitions/shipped/reviewer.md"),
        include_str!("../../agent_definitions/shipped/worker.md"),
    ];
    let mut in_use: Vec<String> = shipped
        .iter()
        .flat_map(|file| file.lines())
        .filter_map(|line| {
            line.strip_prefix("disallowed_tools:")
                .or_else(|| line.strip_prefix("allowed_tools:"))
        })
        .flat_map(|list| list.split(','))
        .map(|rule| rule.trim().to_owned())
        .collect();
    assert!(in_use.contains(&"NotebookEdit".to_owned()), "{in_use:?}");
    let commands = crate::server::floti_agents::COMMANDS
        .iter()
        .copied()
        .chain([
            "floti desktop open",
            "floti desktop settings",
            "floti desktop set",
            "floti desktop status",
            "floti desktop log",
            "floti session title",
        ]);
    in_use.extend(commands.map(|command| format!("Bash({command}:*)")));
    in_use.extend(
        ["agents_start", "agents_report", "browser_snapshot", "get"]
            .map(|tool| format!("mcp__floti-x__{tool}")),
    );
    in_use.extend(
        [
            "Read",
            "Write",
            "Edit",
            "WebFetch",
            "WebSearch",
            "Bash(git status:*)",
            "Bash(rm:*)",
        ]
        .map(String::from),
    );
    for text in &in_use {
        let rule = Rule::parse(text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Rule::parse(&rule.to_string()).unwrap(), rule, "{text}");
    }
    // A family's command allows itself and its arguments, never a sibling.
    let set = rules("allow: Bash(floti agent start:*)");
    assert_eq!(
        decide(
            &set,
            DontAsk,
            &posix(),
            &command("floti agent start --name x")
        ),
        Allow
    );
    assert_eq!(
        decide(&set, DontAsk, &posix(), &command("floti agent run -- rm x")),
        Deny
    );
    assert_eq!(
        decide(
            &set,
            DontAsk,
            &posix(),
            &command("floti agent start; floti agent run x")
        ),
        Deny
    );
}

#[test]
fn an_empty_rule_set_leaves_everything_to_the_mode() {
    assert!(RuleSet::default().is_empty());
    assert!(RuleSet::parse("# nothing\n\n").unwrap().is_empty());
    for mode in MODES {
        assert_eq!(
            decide(&RuleSet::default(), mode, &posix(), &read("a")),
            match mode {
                DontAsk => Deny,
                Auto => Defer,
                _ => Allow,
            }
        );
    }
}
