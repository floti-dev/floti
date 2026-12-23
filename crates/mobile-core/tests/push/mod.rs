//! An answer given in a notification, against a real host. How it is tried
//! again and what is said of it is `push::sending`'s, and tested there.

use std::sync::Arc;

use floti_host::testkit::{PATIENCE, eventually};
use floti_mobile_core::push::{Ask, Host, Kept, Outcome, send};
use floti_mobile_core::{ConnectOptions, Pins, SshSigner};
use floti_protocol::channels::common::NotifyLevel;
use floti_protocol::channels::sessions::PromptAnswer;

use super::support::World;
use super::{Followed, Phone, Tells};

const HOST: &str = "studio";

fn kept(phone: &Phone, world: &World, pins: &Pins) -> Kept {
    Kept {
        ssh_public_point: phone.public_point(),
        device_key: phone.device_key.clone(),
        capabilities: vec!["terminal".to_owned()],
        hosts: vec![Host {
            id: HOST.to_owned(),
            name: HOST.to_owned(),
            host: "127.0.0.1".to_owned(),
            port: world.ssh().port(),
            user: "me".to_owned(),
            ssh_host_key: pins.ssh_host_key.clone().unwrap(),
            floti_host_key: pins.floti_host_key.clone().unwrap(),
            floti_path: None,
            route: None,
        }],
        message_key: Vec::new(),
        address: None,
    }
}

fn text(session: u64, text: &str) -> Ask {
    Ask::Text {
        session,
        text: text.to_owned(),
        once: vec![7; 16],
    }
}

/// The prompt a session is waiting on, by `session:activity`.
fn prompt_id(told: &Followed) -> Option<String> {
    let (Followed::Snapshot(sessions) | Followed::Event(sessions)) = told else {
        return None;
    };
    let mut sessions = sessions.as_array()?.iter();
    sessions.find_map(|each| each["prompt"]["id"].as_str().map(str::to_owned))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_and_an_answer_reach_the_session_over_the_apps_connection_or_their_own() {
    let world = World::start(0).await;
    let session = world.start_named("shop", Some("checkout")).await.id;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (app, _told) = phone.connection_with(ConnectOptions {
        host_id: Some(HOST.to_owned()),
        ..phone.options(world.ssh().port(), Pins::default())
    });
    let pins = app.connect().await.unwrap().pins;
    let kept = kept(&phone, &world, &pins);
    let signer = Arc::clone(&phone.keystore) as Arc<dyn SshSigner>;
    let logins = world.ssh().times_asked("connect");

    // The app is there: no second login.
    let level = Ask::Level {
        session,
        level: NotifyLevel::NeedsMe,
    };
    assert!(!world.was_used());
    assert_eq!(
        send(&kept, HOST, &level, &signer, PATIENCE).await,
        Outcome::Done
    );
    eventually("the host hearing of the phone's use", || {
        world.was_used().then_some(())
    })
    .await;
    let listed = world.list().await;
    let notify = listed
        .iter()
        .find(|each| each.id == session)
        .unwrap()
        .notify;
    assert_eq!(notify.map(|now| now.level), Some(NotifyLevel::NeedsMe));
    let sent = send(&kept, HOST, &text(session, "/wait"), &signer, PATIENCE).await;
    assert_eq!(sent, Outcome::Done);
    assert_eq!(world.ssh().times_asked("connect"), logins);
    let (listener, mut activity) = Tells::<Followed>::new();
    app.subscribe("session:activity".to_owned(), None, listener)
        .unwrap();
    let prompt = activity.until(prompt_id).await;

    let answer = |prompt_id: &str| Ask::Prompt {
        session,
        prompt_id: prompt_id.to_owned(),
        answer: PromptAnswer::Deny,
    };
    let another = send(&kept, HOST, &answer("0123456789abcdef"), &signer, PATIENCE).await;
    assert!(matches!(another, Outcome::Refused { .. }), "{another:?}");

    // It is not: a login of their own, over as they are done.
    app.close().await;
    let asking = async {
        loop {
            match send(&kept, HOST, &answer(&prompt), &signer, PATIENCE).await {
                // The host holds a prompt for a moment, so no key meant for the
                // one before answers it.
                Outcome::Refused { reason } if reason.contains("only just opened") => {}
                outcome => break outcome,
            }
        }
    };
    let answered = tokio::time::timeout(PATIENCE, asking).await;
    assert_eq!(answered.expect("the prompt takes an answer"), Outcome::Done);
    assert!(world.ssh().times_asked("connect") > logins);
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_starts_no_host_and_says_that_none_runs() {
    let mut world = World::start(0).await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let (app, connected) = phone.connect(&world, Pins::default()).await.unwrap();
    app.close().await;
    let kept = kept(&phone, &world, &connected.pins);
    world.stop_host().await;
    let signer = Arc::clone(&phone.keystore) as Arc<dyn SshSigner>;
    let logins = world.ssh().times_asked("connect");
    let sent = send(&kept, HOST, &text(1, "go on"), &signer, PATIENCE).await;
    let reason = "Floti is not running on studio.".to_owned();
    assert_eq!(sent, Outcome::NotSent { reason });
    assert_eq!(world.ssh().times_asked("connect"), logins);
    world.stop().await;
}
