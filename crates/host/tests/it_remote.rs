//! Remote host, bridge, WSL, setup, install, uninstall, and self-update
//! integration tests.
//!
//! Run one module with:
//! `cargo nextest run -p floti-host --test it_remote -E 'test(<module>::)'`

#[path = "it/common/mod.rs"]
mod common;

#[path = "it/add.rs"]
mod add;
#[path = "it/bridge.rs"]
mod bridge;
#[path = "it/install_self.rs"]
mod install_self;
#[path = "it/phones.rs"]
mod phones;
#[path = "it/remote.rs"]
mod remote;
#[path = "it/restart.rs"]
mod restart;
#[path = "it/route.rs"]
mod route;
#[path = "it/setup.rs"]
mod setup;
#[path = "it/uninstall.rs"]
mod uninstall;
#[path = "it/update.rs"]
mod update;
#[path = "it/update_stop.rs"]
mod update_stop;
#[path = "it/wsl.rs"]
mod wsl;
