//! An isolated host with fake sessions behind an SSH server on
//! loopback, for the phone app in an emulator to connect to.
//!
//! ```text
//! cargo build -p floti-host --bin floti
//! cargo run -p floti-mobile-core --example proof_host --features proof-host -- 2222
//! ```
//!
//! The Android emulator reaches it at 10.0.2.2. Every line on standard input
//! is an `authorized_keys` line to let in, which is how the phone's key gets
//! there; it stops, leaving nothing behind, when standard input closes.

#[allow(dead_code, reason = "the tests use more of it")]
#[path = "../tests/support/mod.rs"]
mod support;

use std::io::Write;

use support::World;
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() {
    let port = std::env::args()
        .nth(1)
        .map_or(0, |port| port.parse().expect("a port number"));
    let world = World::start(port).await;
    for folder in ["storefront", "mobile app", "release notes"] {
        world.start_session(folder).await;
    }
    world
        .start_conversation("live conversation", "Say something to the phone")
        .await;
    println!(
        "listening on 127.0.0.1:{}, SSH host key {}",
        world.ssh().port(),
        world
            .ssh()
            .key()
            .to_openssh()
            .expect("the server's key as text")
    );
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let mut keys = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(world.authorized_keys())
            .expect("open the authorized keys");
        writeln!(keys, "{line}").expect("add an authorized key");
        println!("let in {}", line.split_whitespace().last().unwrap_or(""));
    }
    world.stop().await;
}
