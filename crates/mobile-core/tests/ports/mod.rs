//! A session's port opened at the phone's own loopback, to a server that the
//! fake agent's `/serve` child runs.

use floti_mobile_core::{ConnectOptions, OpenPort, Pins, PortError, open_port};
use floti_protocol::channels::common::SessionRecord;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::support::World;
use super::{Connection, Followed, Phone, Streamed, Tells, request};

/// Has `session`'s program serve HTTP, and answers the port it serves on.
async fn serve_in(connection: &Connection, session: &SessionRecord) -> u16 {
    let (listener, mut terminal) = Tells::new();
    let open = json!({ "id": session.id }).to_string();
    let stream = connection
        .open_stream("session:data".to_owned(), open, listener)
        .unwrap();
    assert!(stream.write(b"/serve 0\r"));
    let mut screen = String::new();
    loop {
        if let Some(port) = served(&screen) {
            return port;
        }
        let more = |told: &Streamed| match told {
            Streamed::Data(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
            Streamed::Ended(_) => None,
        };
        screen += &terminal.until(more).await;
    }
}

/// The port that `serving <port>` names in `screen`, once something follows it.
fn served(screen: &str) -> Option<u16> {
    let (_, said) = screen.split_once("serving ")?;
    let end = said.find(|c: char| !c.is_ascii_digit())?;
    said[..end].parse().ok()
}

/// What the server answers to a page's request for `path`.
async fn got(open: &OpenPort, path: &str) -> String {
    let mut page = TcpStream::connect(("127.0.0.1", open.local()))
        .await
        .unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    page.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    // One that is refused may be reset.
    let _ = page.read_to_string(&mut answer).await;
    answer
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sessions_server_is_opened_on_the_phone_and_outlives_a_connection() {
    let world = World::start(0).await;
    let idle = world.start_session("no server").await;
    let session = world.start_session("a server").await;
    let phone = Phone::new(1);
    phone.install_on(&world);
    let options = |pins: Pins| ConnectOptions {
        host_id: Some("ports".to_owned()),
        ..phone.options(world.ssh().port(), pins)
    };
    let (first, _) = phone.connection_with(options(Pins::default()));
    let pins = first.connect().await.unwrap().pins;
    let port = serve_in(&first, &session).await;

    let ask = |sessions: Vec<u64>| open_port("ports".to_owned(), sessions, port);
    assert_eq!(
        ask(vec![idle.id]).await.unwrap_err(),
        PortError::NotListening
    );
    let open = ask(vec![idle.id, session.id]).await.unwrap();
    assert_eq!(open.session(), session.id);
    // The server has that number on this computer already.
    assert_ne!(open.local(), port);
    let answer = got(&open, "/a%20page?q=1&r=2").await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(
        answer.contains("fake dev server: GET /a%20page?q=1&r=2"),
        "{answer}"
    );

    // The app made another connection meanwhile.
    first.close().await;
    let (second, _) = phone.connection_with(options(pins));
    second.connect().await.unwrap();
    assert!(got(&open, "/again").await.contains("GET /again"));

    // The host carries nothing for a session that has ended.
    let (listener, mut exits) = Tells::new();
    second
        .subscribe("session:exit".to_owned(), None, listener)
        .unwrap();
    let end = json!({ "id": session.id, "force": true });
    request(&second, "session:close", end).await;
    let ended = |told: &Followed| match told {
        Followed::Event(record) => (record["id"] == session.id).then_some(()),
        _ => None,
    };
    exits.until(ended).await;
    assert_eq!(got(&open, "/").await, "");
    open.close();
    second.close().await;
    world.stop().await;
}
