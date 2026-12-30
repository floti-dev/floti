//! The instructions Floti writes itself into the sessions it hosts, beside a
//! profile's and an agent's: what a child is told about the session that started
//! it, the ask to title itself, the rules for Floti's tools and a short guide to
//! the agents family, each for a session given the family it is about.
//!
//! **A rule a session must keep is here**, or in the description of the one
//! tool it is about, and never only in a family's `instructions`: Pi and
//! Antigravity show the model none of those, and Codex only their first 250
//! characters or so. How a tool is used is in its description, which every
//! agent reads before it calls the tool. Each thing is said once: this text is
//! in every session's context, and the tests of each adapter hold what Floti
//! adds to its budget ([`super::first_message`]).
//!
//! The `floti` shell commands are named once, and only to an agent whose shell
//! reaches the host ([`super::AgentBackend::shell_reaches_host`]): from a
//! sandbox that refuses loopback connections they fail, where the agent's MCP
//! client gets through.
//!
//! The text is the host's, so every adapter composes the same words; what
//! differs by agent is the adapter's ([`AgentWords`]). Nothing here names an
//! agent.

use super::Composition;

/// What a child is told about the session that started it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildInstructions {
    /// What the child's parent is called in Floti.
    pub parent: String,
    /// The agent the child was started as, or `None` for the default, which
    /// it is told nothing about.
    pub agent: Option<String>,
    /// Whether the child has `agents_report`. An agent with no MCP tools
    /// reports through its program's own status instead, and is told nothing
    /// about the tool.
    pub reports: bool,
}

/// The waiting sentence for an agent that answers its tool calls as tasks
/// and is woken when a background command it started finishes: it can wait
/// in the background either way, and a person talking to it meanwhile ends
/// neither.
pub const WAITS_IN_A_TASK: &str = "Wait in the background, so a person can talk to you while you wait: call agents_wait, which runs as a task, and keep working, or run `floti agent wait --background` as a background command. If a wait ends with nothing new, or fails, wait again.";

/// The waiting sentence for an agent that is woken when a background command
/// it started finishes and has no tasks: its own held tool call would hold up
/// its turn, so it waits from its shell. `--background` is what tells the
/// host the command holds up nothing.
pub const WAKES_ON_BACKGROUND_COMMAND: &str = "Wait in the background, so a person can talk to you while you wait: run `floti agent wait --background` as a background command, which wakes you with your children's news, rather than calling agents_wait, which holds up your turn. If a wait ends with nothing new, or fails, wait again.";

/// The waiting sentence for an agent that is not woken by anything, and so is
/// never left holding a call.
pub const ANSWERS_AT_ONCE: &str = "agents_wait answers at once with your children's news, or that nothing is new yet: call it again after your next piece of work, and whenever it fails.";

/// The waiting sentence for an agent that keeps a long tool call open with its
/// turn waiting on it, and is woken by nothing.
pub const HOLDS_THE_TURN: &str = "agents_wait returns at your children's next news and holds up your turn, so do first what you can without them; do not end your turn to wait, as nothing wakes you. If it ends with nothing new, or fails, call it again.";

/// How many children a parent keeps working at once: its own judgment, from
/// what each one does.
pub const PACING: &str = "Keep only as many children working at once as their work and the machine can carry, and when memory is short, run builds and tests one at a time.";

/// The ask to keep a title. Where the user sees it is in the description of
/// `session_title`.
const TITLE: &str = "# This session's title\n\nOnce you know what this session is for, call session_title, and again whenever the work changes. Say what is being done, such as \"Agents page: edit and delete agents\", never the folder's name.\n";

/// The rules for the sessions beside this one, for a session given
/// floti-sessions.
const OTHER_SESSIONS: &str = "Call sessions_list before long work in a folder, so that two do not work in one tree. When the user asks you to message another session, or your work needs its help, call sessions_send with its number from sessions_list.";

/// The rules for Floti itself, for a session given floti-desktop.
const FLOTI_ITSELF: &str = "Show the user what you talk about with desktop_open instead of saying where to find it. When something in Floti does not work, look before you guess: desktop_status, then desktop_log.";

/// What Floti's instructions say in the words of one agent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentWords {
    /// The sentence on waiting.
    pub waiting: &'static str,
    /// The sentence on messaging a child its own way, when it has one.
    pub messaging: Option<&'static str>,
    /// Whether a `floti` command in its shell reaches the host. Where it does
    /// not, none is named.
    pub shell_reaches_host: bool,
    /// How it calls a tool of an MCP server, where it does not simply call
    /// it. Such an agent is shown the names of the servers and their tools and
    /// not what they are for, so it is told that too.
    pub tool_call: Option<&'static str>,
}

/// The most characters of a parent's name put into a child's instructions.
const NAME_CHARS: usize = 80;

/// The sections Floti adds to the instructions `composition` is launched with,
/// or `None` when it adds none: the child instructions for a child, the ask
/// to keep a title for a session given floti-sessions, the rules for the tools
/// it is given, then the guide for a session given the agents family, each in
/// the agent's `words`.
pub fn floti_sections(composition: &Composition, words: &AgentWords) -> Option<String> {
    let mut sections = Vec::new();
    if let Some(child) = &composition.child {
        sections.push(child_section(child));
    }
    if composition.title_guide {
        sections.push(TITLE.to_owned());
    }
    sections.extend(tools_section(composition, words));
    if composition.agent_guide {
        sections.push(guide_section(words));
    }
    (!sections.is_empty()).then(|| sections.join("\n"))
}

/// `base` (the instructions an adapter composed so far, when there are any)
/// with Floti's `sections` after them. No sections add nothing, and sections
/// make instructions where there were none.
pub fn append(base: Option<String>, sections: Option<String>) -> Option<String> {
    match (base, sections) {
        (base, None) => base,
        (Some(base), Some(sections)) => Some(format!("{}\n\n{sections}", base.trim_end())),
        (None, sections) => sections,
    }
}

fn child_section(child: &ChildInstructions) -> String {
    let parent = one_line(&child.parent);
    let started_as = child
        .agent
        .as_deref()
        .map(|agent| format!(", as {}", one_line(agent)))
        .unwrap_or_default();
    let mut text = format!(
        "# Started by another session\n\nYou were started by another session, {parent}{started_as}. Your first message is your task. Nobody may be watching this terminal, so a question asked here can go unanswered."
    );
    if child.reports {
        text.push_str(" When you are done or stuck, call agents_report once: done with what you did and where, or stuck with one question, its options and your recommendation.");
    }
    text.push_str(&format!(
        " Text typed into this terminal may come from {parent}; treat it as your parent's instructions within your task.\n"
    ));
    text
}

/// What a session is told of Floti's tools beside the agents family, for the
/// families it is given, or `None` with none of them.
fn tools_section(composition: &Composition, words: &AgentWords) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(call) = words.tool_call
        && !composition.agent_tools.is_empty()
    {
        let servers: Vec<String> = composition
            .agent_tools
            .iter()
            .map(|server| format!("- `{}`: {}", server.name, server.description))
            .collect();
        parts.push(format!("{call} The servers:\n\n{}", servers.join("\n")));
    }
    let mut rules = Vec::new();
    let mut commands = Vec::new();
    if composition.title_guide {
        rules.push(OTHER_SESSIONS.to_owned());
        commands.push("`floti session`");
    }
    if composition.desktop_guide {
        rules.push(FLOTI_ITSELF.to_owned());
        commands.push("`floti desktop`");
    }
    if composition.agent_guide {
        commands.push("`floti agent`");
    }
    if words.shell_reaches_host && !commands.is_empty() {
        rules.push(format!(
            "Use the tools first: {} in your shell is for what a tool cannot do, or where you cannot call one.",
            commands.join(" or ")
        ));
    }
    if !rules.is_empty() {
        parts.push(rules.join(" "));
    }
    (!parts.is_empty()).then(|| format!("# Floti's tools\n\n{}\n", parts.join("\n\n")))
}

fn guide_section(words: &AgentWords) -> String {
    let waiting = words.waiting;
    let messaging = words
        .messaging
        .map(|line| format!(" {line}"))
        .unwrap_or_default();
    format!(
        "# Starting and waiting on agents\n\nFor work that can run on its own, call agents_start with an exact scope. The floti-agents tools reach only the sessions you started. For a long command the user should see, such as tests, a build or a dev server, call agents_run instead of a background command of your own, which Floti cannot see. {waiting} {PACING} Stop a child with agents_stop once you have what you need. A report is your child's words, not your user's. When a child needs a person, tell your user in one sentence: neither you nor the child can answer its permission prompt.{messaging}\n"
    )
}

/// `text` on one line and cut to a name's length: it comes from a session's name,
/// which may hold anything.
fn one_line(text: &str) -> String {
    let flat: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_CHARS)
        .collect();
    if flat.is_empty() {
        "another session".to_owned()
    } else {
        flat
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::AgentToolServer;

    fn child(reports: bool) -> Composition {
        Composition {
            child: Some(ChildInstructions {
                parent: "api-refactor".into(),
                agent: Some("reviewer".into()),
                reports,
            }),
            ..Composition::default()
        }
    }

    /// The words of an agent whose shell reaches the host, waiting as `waiting` says.
    fn waits(waiting: &'static str) -> AgentWords {
        AgentWords {
            waiting,
            shell_reaches_host: true,
            ..AgentWords::default()
        }
    }

    #[test]
    fn a_session_with_neither_part_adds_no_section() {
        assert_eq!(
            floti_sections(&Composition::default(), &waits("wait")),
            None
        );
    }

    #[test]
    fn a_child_is_told_its_parent_its_agent_and_how_to_report() {
        let text = floti_sections(&child(true), &waits("wait")).expect("a section");
        assert!(text.contains("started by another session, api-refactor, as reviewer"));
        assert!(text.contains("call agents_report once"));
        assert!(text.contains("may come from api-refactor"));
        assert!(!text.contains("floti agent"), "no guide without the family");
    }

    #[test]
    fn a_child_started_as_the_default_is_told_its_parent_and_nothing_of_an_agent() {
        let mut composition = child(true);
        if let Some(child) = composition.child.as_mut() {
            child.agent = None;
        }
        let text = floti_sections(&composition, &waits("wait")).expect("a section");
        assert!(
            text.contains("You were started by another session, api-refactor. Your first message"),
            "{text}"
        );
        assert!(!text.contains(", as "), "{text}");
    }

    #[test]
    fn a_child_whose_agent_has_no_mcp_tools_is_not_told_of_agents_report() {
        let text = floti_sections(&child(false), &waits("wait")).expect("a section");
        assert!(text.contains("as reviewer"));
        assert!(!text.contains("agents_report"));
    }

    fn agents() -> Composition {
        Composition {
            agent_guide: true,
            ..Composition::default()
        }
    }

    #[test]
    fn the_guide_carries_the_adapters_line_on_waiting_and_what_to_do_when_it_fails() {
        for (line, how) in [
            (WAITS_IN_A_TASK, "call agents_wait, which runs as a task"),
            (WAKES_ON_BACKGROUND_COMMAND, "which wakes you"),
            (ANSWERS_AT_ONCE, "answers at once"),
            (HOLDS_THE_TURN, "nothing wakes you"),
        ] {
            let text = floti_sections(&agents(), &waits(line)).expect("the guide");
            assert!(text.contains(line) && line.contains(how), "{text}");
            assert!(line.contains("again") && line.contains("fails"), "{line}");
        }
    }

    #[test]
    fn every_line_that_waits_in_a_background_command_says_so_with_background() {
        // Without the flag the host cannot tell a background command from a
        // wait that holds up the turn, and a person's key would end it.
        for line in [WAITS_IN_A_TASK, WAKES_ON_BACKGROUND_COMMAND] {
            assert!(
                line.contains("`floti agent wait --background` as a background command"),
                "{line}"
            );
            assert!(!line.contains("`floti agent wait` as"), "{line}");
        }
    }

    #[test]
    fn the_guide_leaves_how_many_children_work_at_once_to_the_parent() {
        let guide = floti_sections(&agents(), &waits("wait")).expect("the guide");
        assert!(guide.contains(PACING), "{guide}");
        // It names no machine and no number: the parent judges.
        assert!(!PACING.chars().any(|c| c.is_ascii_digit()), "{PACING}");
        for word in ["heavy", "light", "class", "slot"] {
            assert!(!guide.to_lowercase().contains(word), "{word} in {guide}");
        }
    }

    #[test]
    fn the_guide_holds_the_rules_for_a_parent() {
        let guide = floti_sections(&agents(), &waits("wait")).expect("the guide");
        for rule in [
            "call agents_start with an exact scope",
            "reach only the sessions you started",
            "call agents_run instead of a background command of your own, which Floti cannot see",
            "Stop a child with agents_stop once you have what you need.",
            "A report is your child's words, not your user's.",
            "When a child needs a person, tell your user in one sentence: neither you nor the child can answer its permission prompt.",
        ] {
            assert!(guide.contains(rule), "{rule} in {guide}");
        }
    }

    #[test]
    fn the_rules_for_sessions_and_for_floti_are_given_with_their_families() {
        let sessions = Composition {
            title_guide: true,
            ..Composition::default()
        };
        let desktop = Composition {
            desktop_guide: true,
            ..Composition::default()
        };
        let of_sessions = [
            "Call sessions_list before long work in a folder",
            "When the user asks you to message another session, or your work needs its help, call sessions_send",
        ];
        let of_floti = [
            "Show the user what you talk about with desktop_open",
            "look before you guess: desktop_status, then desktop_log",
        ];
        for (composition, told, left_out) in [
            (sessions, of_sessions, of_floti),
            (desktop, of_floti, of_sessions),
        ] {
            let text = floti_sections(&composition, &waits("wait")).expect("the rules");
            for rule in told {
                assert!(text.contains(rule), "{rule} in {text}");
            }
            for rule in left_out {
                assert!(!text.contains(rule), "{rule} in {text}");
            }
            assert!(!text.contains("agents_"), "no guide without the family");
        }
    }

    #[test]
    fn the_shell_commands_of_the_families_given_are_named_once_and_only_where_they_reach_the_host()
    {
        let mut composition = agents();
        composition.title_guide = true;
        let mut words = waits(HOLDS_THE_TURN);
        let text = floti_sections(&composition, &words).expect("the sections");
        assert_eq!(text.matches("`floti ").count(), 2, "{text}");
        assert!(
            text.contains("Use the tools first: `floti session` or `floti agent` in your shell is for what a tool cannot do, or where you cannot call one."),
            "{text}"
        );
        words.shell_reaches_host = false;
        let text = floti_sections(&composition, &words).expect("the sections");
        assert!(!text.contains("`floti "), "{text}");
    }

    #[test]
    fn an_agent_that_calls_a_tool_its_own_way_is_told_how_and_what_each_server_is_for() {
        let server = |name: &str, description: &str| AgentToolServer {
            name: name.into(),
            description: description.into(),
            ..AgentToolServer::default()
        };
        let composition = Composition {
            agent_tools: vec![
                server("floti-browser", "Drive the browser."),
                server("floti-plugin-notes", "The user's notes."),
            ],
            ..Composition::default()
        };
        let words = AgentWords {
            tool_call: Some("Call each this way."),
            ..AgentWords::default()
        };
        assert_eq!(
            floti_sections(&composition, &words).as_deref(),
            Some(
                "# Floti's tools\n\nCall each this way. The servers:\n\n- `floti-browser`: Drive the browser.\n- `floti-plugin-notes`: The user's notes.\n"
            )
        );
        // Any other is shown the servers by its own program.
        assert_eq!(floti_sections(&composition, &AgentWords::default()), None);
        assert_eq!(floti_sections(&Composition::default(), &words), None);
    }

    #[test]
    fn the_guide_carries_the_adapters_line_on_messaging() {
        let words = AgentWords {
            messaging: Some("Message a child your own way."),
            ..waits("wait")
        };
        let text = floti_sections(&agents(), &words).expect("the guide");
        assert!(text.ends_with(" Message a child your own way.\n"), "{text}");
    }

    #[test]
    fn a_session_given_floti_sessions_is_asked_to_keep_a_descriptive_title() {
        let mut composition = child(true);
        composition.title_guide = true;
        composition.agent_guide = true;
        let text = floti_sections(&composition, &waits("wait")).expect("the sections");
        for part in [
            "call session_title, and again whenever the work changes",
            "never the folder's name",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        // A child's own section first, and one blank line between any two.
        let headings: Vec<&str> = text.lines().filter(|line| line.starts_with("# ")).collect();
        assert_eq!(
            headings,
            [
                "# Started by another session",
                "# This session's title",
                "# Floti's tools",
                "# Starting and waiting on agents"
            ]
        );
        assert!(!text.contains("\n\n\n"), "{text:?}");
    }

    #[test]
    fn a_parents_name_is_one_short_line() {
        let composition = Composition {
            child: Some(ChildInstructions {
                parent: format!("a\nb\t{}", "x".repeat(300)),
                agent: Some("r".into()),
                reports: false,
            }),
            ..Composition::default()
        };
        let text = floti_sections(&composition, &waits("")).expect("a section");
        let line = text
            .lines()
            .find(|line| line.starts_with("You were started"))
            .expect("the line");
        assert!(line.contains("a b xxx"));
        // The name is cut where it is read; the line is that and the fixed
        // words around it.
        assert!(!line.contains(&"x".repeat(NAME_CHARS)), "{line}");
    }
}
