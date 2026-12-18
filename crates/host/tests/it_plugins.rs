//! Plugin runtime, registry, background, exec, fetch, pages, secrets,
//! services, and host plugin-tools integration tests.
//!
//! Run one module with:
//! `cargo nextest run -p floti-host --test it_plugins -E 'test(<module>::)'`

#[path = "it/host_plugin_tools.rs"]
mod host_plugin_tools;
#[path = "it/plugin_background.rs"]
mod plugin_background;
#[path = "it/plugin_exec.rs"]
mod plugin_exec;
#[path = "it/plugin_fetch.rs"]
mod plugin_fetch;
#[path = "it/plugin_pages.rs"]
mod plugin_pages;
#[path = "it/plugin_runtime.rs"]
mod plugin_runtime;
#[path = "it/plugin_secrets.rs"]
mod plugin_secrets;
#[path = "it/plugin_services.rs"]
mod plugin_services;
#[path = "it/plugins.rs"]
mod plugins;
