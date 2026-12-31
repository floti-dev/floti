//! Agent backend, hook, agent-tools, fake-agent, and backend contract
//! integration tests.
//!
//! Run one module with:
//! `cargo nextest run -p floti-host --test it_agents -E 'test(<module>::)'`

#[path = "it/common/mod.rs"]
mod common;

#[path = "it/agent_config.rs"]
mod agent_config;
#[path = "it/agent_definitions.rs"]
mod agent_definitions;
#[path = "it/agent_tools.rs"]
mod agent_tools;
#[path = "it/agents.rs"]
mod agents;
#[path = "it/contract/mod.rs"]
mod contract;
#[path = "it/fake_agent.rs"]
mod fake_agent;
#[path = "it/fake_agent_input.rs"]
mod fake_agent_input;
#[path = "it/fake_antigravity.rs"]
mod fake_antigravity;
#[path = "it/fake_opencode.rs"]
mod fake_opencode;
#[path = "it/fake_pi.rs"]
mod fake_pi;
#[path = "it/hearing.rs"]
mod hearing;
#[path = "it/hook.rs"]
mod hook;
#[path = "it/pi_setup.rs"]
mod pi_setup;
