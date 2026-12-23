//! `floti phone`: the phones added by a code, from a terminal.
//!
//! `floti phone add` shows a code as the desktop's page does, says when a
//! phone was added with it, and ends. The code ends with the command, since it
//! works only while the connection that asked for it is open. `floti phone
//! list` prints the phones, and `floti phone remove <name>` removes one.
//!
//! It is a client of the host on this computer with a key made for the one
//! run. `add` and `remove` refuse inside an agent's session, a command it
//! runs with `floti agent run` included: a code lets whoever has it in, what a
//! session prints is kept in its records, and who gets in is the user's to
//! say. `list` runs there: it shows no code and changes nothing.

use std::fmt::Write;
use std::time::Duration;

use floti_protocol::channel::{EventChannel, RequestChannel, from_payload};
use floti_protocol::channels::phones::{
    AddedPhone, CODE_MINUTES, PhonesChanged, PhonesCode, PhonesRemove, RemovePhone, ShownCode,
};
use floti_protocol::message::{ClientKind, Subscribe};
use floti_protocol::noise::KeyPair;
use floti_protocol::{Message, Payload};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::agent_cli::{SESSIONS_URL_VAR, TOKEN_VAR, URL_VAR};
use crate::client::{self, ClientError, Connection};
use crate::platform::folders::{self, UserEnv};
use crate::platform::terminal_size::{Colors, Native};
use crate::qr;
use crate::server::{host_public_key, local_endpoint};
use crate::session::{LAUNCH_DIR_ENV, SESSION_ENV};

/// What says a program runs in a session: the mark every session has, and what
/// an agent's session has besides, for one that a host without the mark
/// started and the keeper carried over.
const SESSION_VARS: [&str; 5] = [
    SESSION_ENV,
    LAUNCH_DIR_ENV,
    TOKEN_VAR,
    URL_VAR,
    SESSIONS_URL_VAR,
];

/// The subscription the command follows the list on.
const LIST: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Add,
    List,
    /// By its name, or its id where several have one name.
    Remove(String),
}

/// What follows `phone`. A name of several words needs no quotes.
pub fn parse(args: &[String]) -> Option<Command> {
    match args {
        [add] if add == "add" => Some(Command::Add),
        [list] if list == "list" => Some(Command::List),
        [remove, name @ ..] if remove == "remove" => {
            let name = name.join(" ").trim().to_owned();
            (!name.is_empty() && !name.starts_with("--")).then_some(Command::Remove(name))
        }
        _ => None,
    }
}

/// Runs `command`, and answers its exit status.
pub fn run(command: &Command) -> u8 {
    let env = UserEnv::from_process();
    let done = refused_in_a_session(command, &env).map_or_else(
        || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|err| format!("could not start: {err}"))?;
            runtime.block_on(perform(&env, command))
        },
        |why| Err(why.to_owned()),
    );
    match done {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("floti phone: {why}");
            1
        }
    }
}

/// Why `command` does not run where `env` is the environment of an agent's
/// session.
fn refused_in_a_session(command: &Command, env: &UserEnv) -> Option<&'static str> {
    let inside = SESSION_VARS.iter().any(|name| env.var(name).is_some());
    (inside && *command != Command::List)
        .then_some("it does not run in an agent's session. Run it in a terminal of your own.")
}

async fn perform(env: &UserEnv, command: &Command) -> Result<(), String> {
    let mut host = connect(env).await?;
    let phones = listed(&mut host).await?;
    let done = match command {
        Command::Add => add(&mut host, phones).await,
        Command::List => {
            print!("{}", table(&phones, &TimeZone::system()));
            Ok(())
        }
        Command::Remove(name) => match named(&phones, name) {
            Ok(phone) => {
                let id = phone.id.clone();
                let removed = ask::<PhonesRemove>(&mut host, &RemovePhone { id }).await;
                removed.map(|()| println!("Removed {}.", phone.name))
            }
            Err(why) => Err(why),
        },
    };
    host.close().await;
    done
}

/// The host on this computer, and this command welcomed by it.
async fn connect(env: &UserEnv) -> Result<Connection, String> {
    const NO_HOST: &str = "no host is running on this computer.";
    let folders = folders::resolve(env).map_err(|err| err.to_string())?;
    let host = host_public_key(&folders.data).map_err(|err| err.to_string())?;
    let host = host.ok_or(NO_HOST)?;
    let device = KeyPair::generate().map_err(|err| err.to_string())?;
    let mut connection = match client::connect(&local_endpoint(&folders), &device, &host).await {
        Ok(connection) => connection,
        Err(ClientError::Unreachable { .. }) => return Err(NO_HOST.to_owned()),
        Err(err) => return Err(err.to_string()),
    };
    let welcomed = connection.say_hello("floti phone", ClientKind::Tui).await;
    welcomed.map_err(|err| err.to_string())?;
    Ok(connection)
}

async fn ask<C: RequestChannel>(
    host: &mut Connection,
    request: &C::Request,
) -> Result<C::Response, String> {
    match host.request::<C>(1, request).await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(refused)) => Err(refused.message),
        Err(err) => Err(err.to_string()),
    }
}

/// The phones now, with the list followed from here on.
async fn listed(host: &mut Connection) -> Result<Vec<AddedPhone>, String> {
    let subscribe = Message::Subscribe(Subscribe {
        subscription: LIST,
        channel: PhonesChanged::NAME.to_owned(),
        key: None,
    });
    host.send(&subscribe).await.map_err(|err| err.to_string())?;
    loop {
        match next(host).await? {
            Message::Snapshot(snapshot) if snapshot.subscription == LIST => {
                return phones_in(&snapshot.state);
            }
            Message::SubscriptionError(refused) => return Err(refused.message),
            _ => {}
        }
    }
}

async fn next(host: &mut Connection) -> Result<Message, String> {
    match host.next().await {
        Ok(Some(message)) => Ok(message),
        Ok(None) => Err("the host stopped.".to_owned()),
        Err(err) => Err(err.to_string()),
    }
}

fn phones_in(state: &Payload) -> Result<Vec<AddedPhone>, String> {
    from_payload(state).map_err(|err| format!("the host's list cannot be read: {err}"))
}

/// Shows a code until a phone that is not among `before` was added, or its
/// time is over.
async fn add(host: &mut Connection, before: Vec<AddedPhone>) -> Result<(), String> {
    let code = ask::<PhonesCode>(host, &()).await?;
    // A terminal that does not take colors still has the text to paste.
    let _ = Native.take_colors();
    print!("{}", shown(&code, &TimeZone::system()));
    let added = async {
        loop {
            let Message::Event(event) = next(host).await? else {
                continue;
            };
            if event.subscription == LIST
                && let Some(phone) = new_in(&before, phones_in(&event.payload)?)
            {
                return Ok::<_, String>(phone.name);
            }
        }
    };
    let time = Duration::from_secs(CODE_MINUTES * 60);
    match tokio::time::timeout(time, added).await {
        Ok(added) => {
            println!("Added {}.", added?);
            Ok(())
        }
        Err(_) => Err("the code expired. Run floti phone add for a new one.".to_owned()),
    }
}

/// The code and what is said with it.
fn shown(code: &ShownCode, zone: &TimeZone) -> String {
    format!(
        "{}{}\nWorks until {}.\n",
        qr::drawn(&code.rows),
        code.text,
        local(&code.expires_at, "%H:%M", zone)
    )
}

/// The phone of `now` that was added since `before`, for the first time or
/// again.
fn new_in(before: &[AddedPhone], now: Vec<AddedPhone>) -> Option<AddedPhone> {
    let known = |phone: &AddedPhone| {
        (before.iter()).any(|was| was.id == phone.id && was.added_at == phone.added_at)
    };
    now.into_iter().find(|phone| !known(phone))
}

/// The one phone `name` names.
fn named<'a>(phones: &'a [AddedPhone], name: &str) -> Result<&'a AddedPhone, String> {
    if let Some(phone) = phones.iter().find(|phone| phone.id == name) {
        return Ok(phone);
    }
    let same = |phone: &&AddedPhone| phone.name.to_lowercase() == name.to_lowercase();
    let found: Vec<&AddedPhone> = phones.iter().filter(same).collect();
    match found.as_slice() {
        [phone] => Ok(phone),
        [] => Err(format!("no phone is called {name}.")),
        several => Err(several.iter().fold(
            format!(
                "{} phones are called {name}. Name one by its id:",
                several.len()
            ),
            |said, phone| format!("{said}\n  {}", phone.id),
        )),
    }
}

/// The phones, a line each.
fn table(phones: &[AddedPhone], zone: &TimeZone) -> String {
    if phones.is_empty() {
        return "No phones.\n".to_owned();
    }
    const DAY: &str = "%Y-%m-%d %H:%M";
    let width = |phone: &AddedPhone| phone.name.chars().count();
    let width = phones.iter().map(width).max().unwrap_or(0).max(4);
    let mut table = format!("{:width$}  {:16}  Last here\n", "Name", "Added");
    for phone in phones {
        let last = if phone.connected {
            "Connected".to_owned()
        } else {
            local(&phone.last_seen_at, DAY, zone)
        };
        let added = local(&phone.added_at, DAY, zone);
        let _ = writeln!(table, "{:width$}  {added:16}  {last}", phone.name);
    }
    table
}

/// A time the host said, as `zone` has it.
fn local(time: &str, format: &str, zone: &TimeZone) -> String {
    time.parse::<Timestamp>().map_or_else(
        |_| time.to_owned(),
        |time| time.to_zoned(zone.clone()).strftime(format).to_string(),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use floti_protocol::phone_code::PhoneCode;

    use super::*;

    fn phone(id: &str, name: &str, connected: bool) -> AddedPhone {
        AddedPhone {
            id: id.into(),
            name: name.into(),
            added_at: "2027-01-02T08:05:00Z".into(),
            last_seen_at: "2027-01-03T18:30:00.5Z".into(),
            connected,
        }
    }

    #[test]
    fn the_command_line_is_add_list_or_remove_and_a_name() {
        let parsed = |line: &str| {
            let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
            parse(&words)
        };
        assert_eq!(parsed("add"), Some(Command::Add));
        assert_eq!(parsed("list"), Some(Command::List));
        assert_eq!(
            parsed("remove My Pixel"),
            Some(Command::Remove("My Pixel".into()))
        );
        for line in ["", "add now", "remove", "remove --all", "show"] {
            assert_eq!(parsed(line), None, "{line}");
        }
    }

    #[test]
    fn an_agents_session_may_only_list_by_any_mark_it_has() {
        let env = |vars: &[&str]| UserEnv {
            home: None,
            vars: (vars.iter())
                .map(|name| ((*name).into(), "x".into()))
                .collect::<BTreeMap<_, _>>(),
        };
        for command in [Command::Add, Command::Remove("Pixel".into())] {
            assert_eq!(refused_in_a_session(&command, &env(&["PATH"])), None);
            for name in SESSION_VARS {
                let inside = env(&["PATH", name]);
                assert!(refused_in_a_session(&command, &inside).is_some());
                assert_eq!(refused_in_a_session(&Command::List, &inside), None);
            }
        }
    }

    #[test]
    fn a_code_and_what_is_said_with_it_fit_an_80_by_30_terminal() {
        let code = PhoneCode {
            endpoint: [7; 32],
            host: KeyPair::generate().unwrap().public(),
            secret: [9; 32],
            relays: Vec::new(),
        };
        let text = code.text();
        let code = ShownCode {
            rows: qr::rows(&text).unwrap(),
            text: text.clone(),
            expires_at: "2027-01-02T08:05:00Z".into(),
        };
        let shown = shown(&code, &TimeZone::UTC);
        assert!(shown.contains(&text) && shown.ends_with("Works until 08:05.\n"));
        let columns = |line: &str| {
            let plain = line.split('\x1b').enumerate().map(|(at, part)| {
                let after = part.split_once('m').map_or("", |(_, after)| after);
                let text = if at == 0 { part } else { after };
                text.chars().count()
            });
            plain.sum::<usize>()
        };
        let lines: usize = shown.lines().map(|line| columns(line).div_ceil(80)).sum();
        // One more for `Added`, and one for the prompt after it.
        assert!(lines + 2 <= 30, "{lines}");
        assert!(shown.lines().next().is_some_and(|line| columns(line) <= 80));
    }

    #[test]
    fn the_phone_added_is_the_one_new_on_the_list_or_added_again() {
        let before = [phone("a", "One", false), phone("b", "Two", false)];
        assert_eq!(new_in(&before, before.to_vec()), None);
        let mut now = before.to_vec();
        now[0].connected = true;
        assert_eq!(new_in(&before, now.clone()), None);
        now[1].added_at = "2027-01-04T08:05:00Z".into();
        assert_eq!(new_in(&before, now).unwrap().id, "b");
        let new = phone("c", "Three", true);
        let now = [&before[..], std::slice::from_ref(&new)].concat();
        assert_eq!(new_in(&before, now), Some(new));
    }

    #[test]
    fn a_phone_is_named_by_its_name_in_any_case_and_by_its_id_among_several() {
        let phones = [
            phone("aa", "Pixel", false),
            phone("bb", "iPhone", false),
            phone("cc", "iphone", false),
        ];
        assert_eq!(named(&phones, "pixel").unwrap().id, "aa");
        assert_eq!(named(&phones, "cc").unwrap().id, "cc");
        assert!(named(&phones, "Galaxy").unwrap_err().contains("Galaxy"));
        let several = named(&phones, "iPhone").unwrap_err();
        assert!(several.contains("\n  bb\n  cc"), "{several}");
    }

    #[test]
    fn the_list_has_a_line_for_each_phone() {
        assert_eq!(table(&[], &TimeZone::UTC), "No phones.\n");
        let phones = [phone("a", "Pixel 11", true), phone("b", "One", false)];
        assert_eq!(
            table(&phones, &TimeZone::UTC),
            "Name      Added             Last here\n\
             Pixel 11  2027-01-02 08:05  Connected\n\
             One       2027-01-02 08:05  2027-01-03 18:30\n"
        );
    }
}
