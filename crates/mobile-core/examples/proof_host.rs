//! An isolated host with fake sessions behind an SSH server on
//! loopback, for the phone app in an emulator to connect to.
//!
//! ```text
//! cargo build -p floti-host --bin floti
//! cargo run -p floti-mobile-core --example proof_host --features proof-host -- 2222 many
//! ```
//!
//! With `many` it runs a dozen sessions, some with long names, some working
//! and some waiting for the user; with `none` it runs none.
//!
//! A phone it does not know signs in with the password it prints, unless its
//! third argument is `keys`: then it takes keys alone. Every argument after
//! that is the folder of a plugin for the host to run.
//!
//! With "Allow phone access from any network" turned on from the phone it joins
//! a public relay, and is reached through that at the same SSH server.
//!
//! The Android emulator reaches it at 10.0.2.2. Every line on standard input
//! is an `authorized_keys` line to let in, which is how the phone's key gets
//! there, unless it is one of these. It stops, leaving nothing behind, when
//! standard input closes.
//!
//! - `plugin add <folder>` and `plugin remove <folder>`, which the host does.
//! - `say <session> <text>`, said to a session by its number, as a person at
//!   the computer would, for what a phone in a pocket is to notice.
//! - `key <session> <keys>`, pressed in its terminal, as `y` to a prompt.
//! - `terminal <folder> <line>`: a plain terminal in that folder, which has no
//!   space in its name, with the line typed into it. It prints its number.
//! - `close <terminal>`: that plain terminal is closed.
//! - `host stop` and `host start`: the host ends, and its computer still
//!   answers; and it runs again.
//! - `relay <url>`: the host sends what is for a phone's notifications to
//!   that, a stand-in for the relay on loopback.
//! - `reach here`: it is reached from anywhere through a relay of its own on
//!   loopback, whose address it prints, for a phone the port is passed on to.
//! - `phone code`: a code that adds a phone, which it prints. It works until
//!   the next one.
//! - `phone remove`: every phone added by a code is removed.
//! - `new address`, for the way to it from anywhere, as another phone or the
//!   computer would ask for one.

#[allow(dead_code, reason = "the tests use more of it")]
#[path = "../tests/support/mod.rs"]
mod support;

use std::io::Write;
use std::path::Path;

use floti_route::testkit::Relay;
use support::{PASSWORD, SignIn, World};
use tokio::io::{AsyncBufReadExt, BufReader};

/// A dozen sessions: their folder, their name and what is said to each.
const MANY: [(&str, Option<&str>, Option<&str>); 12] = [
    ("storefront", Some("checkout"), Some("/busy hold")),
    ("storefront", Some("checkout review"), Some("/wait")),
    (
        "storefront",
        Some(
            "Move the checkout page to the new payment provider and keep the old one behind a flag",
        ),
        Some("/busy hold"),
    ),
    ("mobile app", Some("release"), None),
    ("mobile app", None, None),
    (
        "a folder with a very long name that no phone has the room to show",
        None,
        Some("/wait"),
    ),
    (
        "release notes",
        Some("notes"),
        Some("Say something to the phone"),
    ),
    ("design system", Some("tokens"), None),
    ("search service", Some("indexer"), Some("/busy hold")),
    ("search service", Some("ranking"), None),
    ("billing", Some("invoices"), None),
    ("docs", Some("guide"), None),
];

async fn start_many(world: &World) {
    for (folder, name, said) in MANY {
        let session = world.start_named(folder, name).await;
        if let Some(said) = said {
            world.say(&session, said).await;
        }
    }
}

#[tokio::main]
async fn main() {
    let port = std::env::args()
        .nth(1)
        .map_or(0, |port| port.parse().expect("a port number"));
    let mut world = World::start(port).await;
    // For the phone to turn on: nothing is contacted before that.
    world.be_reached(None).await;
    match std::env::args().nth(2).as_deref() {
        Some("none") => {}
        Some("many") => start_many(&world).await,
        _ => {
            for folder in ["storefront", "mobile app", "release notes"] {
                world.start_session(folder).await;
            }
            world
                .start_conversation("live conversation", "Say something to the phone")
                .await;
        }
    }
    for folder in std::env::args().skip(4) {
        world.add_plugin(Path::new(&folder)).await;
    }
    if std::env::args().nth(3).as_deref() != Some("keys") {
        world.ssh().signs_in(SignIn::Password { enough: true });
        println!("the password is {PASSWORD}");
    }
    println!(
        "listening on 127.0.0.1:{}, SSH host key {}",
        world.ssh().port(),
        world
            .ssh()
            .key()
            .to_openssh()
            .expect("the server's key as text")
    );
    let mut near = None;
    let mut shown = None;
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(folder) = line.strip_prefix("plugin add ") {
            world.add_plugin(Path::new(folder)).await;
            continue;
        }
        if let Some(folder) = line.strip_prefix("plugin remove ") {
            world.remove_plugin(Path::new(folder)).await;
            continue;
        }
        if let Some(url) = line.strip_prefix("relay ") {
            world.push_through(url).await;
            continue;
        }
        match line.as_str() {
            "host stop" => {
                world.stop_host().await;
                continue;
            }
            "host start" => {
                world.start_host();
                continue;
            }
            "reach here" => {
                let relay = Relay::start().await;
                world.be_reached(Some(relay.url())).await;
                println!("reached through {}", relay.url());
                near = Some(relay);
                continue;
            }
            "phone code" => {
                let (asked_by, code) = world.phone_code().await;
                println!("{code}");
                shown = Some(asked_by);
                continue;
            }
            "phone remove" => {
                for phone in world.phones().await {
                    world.remove_phone(&phone).await;
                }
                continue;
            }
            "new address" => {
                world.new_address().await;
                continue;
            }
            _ => {}
        }
        if let Some((session, text)) = line
            .strip_prefix("say ")
            .and_then(|said| said.split_once(' '))
        {
            match session.parse() {
                Ok(session) => world.say_to(session, text).await,
                Err(_) => println!("{session} is not a session's number"),
            }
            continue;
        }
        if let Some((folder, typed)) = line
            .strip_prefix("terminal ")
            .and_then(|asked| asked.split_once(' '))
        {
            println!("terminal {}", world.open_terminal(folder, typed).await);
            continue;
        }
        if let Some(terminal) = line.strip_prefix("close ") {
            match terminal.parse() {
                Ok(terminal) => world.close_terminal(terminal).await,
                Err(_) => println!("{terminal} is not a terminal's number"),
            }
            continue;
        }
        if let Some((session, keys)) = line
            .strip_prefix("key ")
            .and_then(|pressed| pressed.split_once(' '))
        {
            match session.parse() {
                Ok(session) => world.press(session, keys).await,
                Err(_) => println!("{session} is not a session's number"),
            }
            continue;
        }
        let mut keys = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(world.authorized_keys())
            .expect("open the authorized keys");
        writeln!(keys, "{line}").expect("add an authorized key");
        println!("let in {}", line.split_whitespace().last().unwrap_or(""));
    }
    drop(shown);
    world.stop().await;
    drop(near);
}
