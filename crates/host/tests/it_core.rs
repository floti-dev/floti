//! Core host integration tests: sessions, keeper, workspace browsing,
//! settings, profiles, templates, files, history, and host lifecycle.
//!
//! Run one module with:
//! `cargo nextest run -p floti-host --test it_core -E 'test(<module>::)'`

#[path = "it/common/mod.rs"]
mod common;

#[path = "it/artifacts.rs"]
mod artifacts;
#[path = "it/attached_devices.rs"]
mod attached_devices;
#[path = "it/carry.rs"]
mod carry;
#[path = "it/command_line.rs"]
mod command_line;
#[path = "it/console.rs"]
mod console;
#[path = "it/content.rs"]
mod content;
#[path = "it/detached.rs"]
mod detached;
#[path = "it/discovery.rs"]
mod discovery;
#[path = "it/end_session.rs"]
mod end_session;
#[path = "it/exe_icon.rs"]
mod exe_icon;
#[path = "it/files.rs"]
mod files;
#[path = "it/forwards.rs"]
mod forwards;
#[path = "it/git_refresh.rs"]
mod git_refresh;
#[path = "it/held_start.rs"]
mod held_start;
#[path = "it/highlighting.rs"]
mod highlighting;
#[path = "it/history.rs"]
mod history;
#[path = "it/host.rs"]
mod host;
#[path = "it/keeper.rs"]
mod keeper;
#[path = "it/local_model_server.rs"]
mod local_model_server;
#[path = "it/local_models.rs"]
mod local_models;
#[path = "it/login_env.rs"]
mod login_env;
#[path = "it/noise_sessions.rs"]
mod noise_sessions;
#[path = "it/notices.rs"]
mod notices;
#[path = "it/os_conditionals.rs"]
mod os_conditionals;
#[path = "it/panels.rs"]
mod panels;
#[path = "it/profiles.rs"]
mod profiles;
#[path = "it/protocol_versions.rs"]
mod protocol_versions;
#[path = "it/resources.rs"]
mod resources;
#[path = "it/session_records.rs"]
mod session_records;
#[path = "it/sessions.rs"]
mod sessions;
#[path = "it/settings.rs"]
mod settings;
#[path = "it/shares.rs"]
mod shares;
#[path = "it/speech.rs"]
mod speech;
#[path = "it/templates.rs"]
mod templates;
#[path = "it/typing_paths.rs"]
mod typing_paths;
#[path = "it/usage.rs"]
mod usage;
#[path = "it/watch_attach.rs"]
mod watch_attach;
#[path = "it/workspace_layers.rs"]
mod workspace_layers;
#[path = "it/worktrees.rs"]
mod worktrees;
