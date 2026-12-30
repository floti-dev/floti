//! What Floti adds to a session's first message, for the tests that hold it to
//! a budget on each agent.
//!
//! A plain session is one with Floti's own families and no agent's body, no
//! plugin and nothing of the user's. What an adapter hands over is counted as
//! it composes it; what the agent's program makes of the families (their
//! names, a line for each) is written out here as the program does.
//!
//! A budget is set in tokens and held in characters, as each test says: its
//! tokens at the characters a token of that text was measured to have.

use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use super::workspace::SkillEntry;
use super::{AgentToolServer, Composition, shipped_skills, summary_of};

#[derive(Deserialize)]
struct Family {
    name: String,
    instructions: String,
    tools: Vec<Value>,
}

/// Floti's own families, as their tables have them.
fn families() -> Vec<Family> {
    [
        include_str!("../server/browser_tools.json"),
        include_str!("../server/desktop_tools.json"),
        include_str!("../server/session_tools.json"),
        include_str!("../server/artifact_tools.json"),
        include_str!("../server/floti_agents.json"),
    ]
    .map(|table| serde_json::from_str(table).expect("a family's table"))
    .into()
}

/// The names of `family`'s tools a session no other started is given.
fn names(family: &Family) -> impl Iterator<Item = &str> {
    family
        .tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name"))
        .filter(|name| *name != "agents_report")
}

/// The composition of a plain session given every family of Floti's.
pub(crate) fn plain_session() -> Composition {
    Composition {
        agent_tools: families()
            .into_iter()
            .map(|family| AgentToolServer {
                description: summary_of(&family.instructions),
                allowed_tools: names(&family).map(str::to_owned).collect(),
                name: family.name,
                ..AgentToolServer::default()
            })
            .collect(),
        agent_guide: true,
        title_guide: true,
        desktop_guide: true,
        artifacts_skill: true,
        ..Composition::default()
    }
}

/// A line for each family, as `line` writes it from its name and instructions.
pub(crate) fn servers(line: impl Fn(&str, &str) -> String) -> String {
    let lines: Vec<String> = families()
        .iter()
        .map(|family| line(&family.name, &family.instructions))
        .collect();
    lines.join("\n")
}

/// A line for each tool a session no other started is given, as `line` writes
/// it from its family's name and its own.
pub(crate) fn tools(line: impl Fn(&str, &str) -> String) -> String {
    let mut lines = Vec::new();
    for family in families() {
        lines.extend(names(&family).map(|name| line(&family.name, name)));
    }
    lines.join("\n")
}

/// The whole definition of `tool` of `family`.
pub(crate) fn definition(family: &str, tool: &str) -> String {
    families()
        .iter()
        .filter(|listed| listed.name == family)
        .flat_map(|listed| &listed.tools)
        .find(|listed| listed["name"] == tool)
        .expect("the tool")
        .to_string()
}

/// The skill Floti ships, as an agent that takes skills as text lists it.
pub(crate) fn skill_entry() -> SkillEntry {
    let description = shipped_skills::ARTIFACTS_SKILL
        .lines()
        .find_map(|line| line.strip_prefix("description: "));
    SkillEntry {
        name: shipped_skills::ARTIFACTS.to_owned(),
        description: description.map(str::to_owned),
        file: Path::new("/launches/launch-1234-56789abcdef0/floti-app/skills")
            .join(shipped_skills::ARTIFACTS)
            .join("SKILL.md"),
    }
}

/// The skill's line, for an agent that lists it itself.
pub(crate) fn skill() -> String {
    let skill = skill_entry();
    format!(
        "- {}: {}",
        skill.name,
        skill.description.unwrap_or_default()
    )
}

/// Asserts that `parts` together are within `budget` characters.
#[track_caller]
pub(crate) fn within(budget: usize, parts: &[&str]) {
    let each: Vec<usize> = parts.iter().map(|part| part.chars().count()).collect();
    let all: usize = each.iter().sum();
    assert!(
        all <= budget,
        "Floti's part is {all} characters ({each:?}), over its budget of {budget}. A rule \
         comes before the budget, and is said once: how a tool is used goes in its description."
    );
}

#[test]
fn every_family_says_what_it_is_for_in_one_line_an_agent_shows_whole() {
    for family in families() {
        assert_eq!(
            summary_of(&family.instructions),
            family.instructions,
            "{}",
            family.name
        );
    }
}
