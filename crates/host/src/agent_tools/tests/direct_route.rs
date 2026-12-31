//! The route that is no family's, behind the same checks.

use std::sync::Mutex;

use http_body_util::{BodyExt, Full};

use super::*;

const MOST: usize = 1000;

/// Says back what it was asked, and keeps whose grants left.
#[derive(Default)]
struct Echo {
    left: Mutex<Vec<GrantId>>,
    closed: AtomicBool,
}

impl DirectRoute for Echo {
    fn name(&self) -> &str {
        "echo"
    }

    fn prefix(&self) -> &str {
        "/echo"
    }

    fn max_body(&self) -> usize {
        MOST
    }

    fn answer(&self, request: DirectRequest) -> AnswerFuture<'_> {
        let said = json!({
            "method": request.method.as_str(),
            "path": request.path,
            "session": request.caller.session.map(|SessionId(id)| id),
            "bytes": request.body.len(),
        });
        Box::pin(async move { http::Response::new(Full::new(said.to_string().into()).boxed()) })
    }

    fn left(&self, grant: GrantId) {
        self.left.lock().unwrap().push(grant);
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

fn listener(families: Vec<Arc<dyn ToolFamily>>) -> (AgentToolsListener, Arc<Echo>) {
    let echo = Arc::new(Echo::default());
    let route = Arc::clone(&echo) as Arc<dyn DirectRoute>;
    (
        AgentToolsListener::with_route(families, None, Some(route)),
        echo,
    )
}

const GIVEN: GrantScope = GrantScope {
    reports_to_parent: false,
    direct: true,
};

async fn ask(listener: &AgentToolsListener, method: &str, path: &str, token: &str) -> Reply {
    let auth = format!("Bearer {token}");
    let address = listener.address().expect("it is bound");
    send(address, method, path, &[("Authorization", &auth)], "{}").await
}

#[tokio::test]
async fn a_grant_that_names_the_route_reaches_it_and_nothing_beside_it() {
    let family = TestFamily::new("floti-test", "/mcp/test");
    let (listener, _) = listener(vec![family]);
    let without = listener.grant().unwrap().expect("a family is on");
    assert_eq!(without.direct, None);
    let with = listener.grant_scoped(&[], GIVEN).unwrap().unwrap();
    let access = with.direct.clone().expect("the way to it");
    let address = listener.address().unwrap();
    assert_eq!(
        access.url,
        format!("http://127.0.0.1:{}/echo", address.port())
    );
    assert!(!format!("{access:?}").contains(&access.token));
    listener.bind_session(with.id, SessionId(7));

    let said = ask(&listener, "POST", "/echo/v1/one", &access.token).await;
    assert_eq!(said.status, 200);
    assert_eq!(
        said.json(),
        json!({ "method": "POST", "path": "/v1/one", "session": 7, "bytes": 2 })
    );
    let got = ask(&listener, "GET", "/echo/v1/two", &access.token).await;
    assert_eq!(got.json()["path"], "/v1/two");

    for path in ["/echo", "/echoes/v1/one", "/", "/ECHO/v1/one"] {
        let reply = ask(&listener, "POST", path, &access.token).await;
        assert_eq!(reply.status, 404, "{path}");
    }
    let refused = ask(&listener, "POST", "/echo/v1/one", token(&without)).await;
    assert_eq!(refused.status, 404, "a grant that does not name it");
    let method = ask(&listener, "DELETE", "/echo/v1/one", &access.token).await;
    assert_eq!(method.status, 405);
    assert_eq!(method.header("allow"), Some("GET, POST"));
    listener.stop().await;
}

#[tokio::test]
async fn its_requests_are_checked_as_a_familys_are_before_their_body_is_read() {
    let (listener, _) = listener(Vec::new());
    let grant = listener.grant_scoped(&[], GIVEN).unwrap();
    let access = grant.expect("no family is needed").direct.unwrap();
    let address = listener.address().unwrap();
    let auth = format!("Bearer {}", access.token);
    // Announced and never sent, so whoever answers did not wait for it.
    let announced = |headers: &[(&str, &str)]| head("POST", address, "/echo/v1", headers, 1 << 20);

    let page = [
        ("Authorization", auth.as_str()),
        ("Origin", "https://example.com"),
    ];
    let reply = exchange(address, &announced(&page), b"").await;
    assert_eq!(reply.status, 403);
    let foreign = [("Origin", "https://example.com")];
    let reply = exchange(address, &announced(&foreign), b"").await;
    assert_eq!(reply.status, 403, "where it is from comes before the token");
    for wrong in [None, Some("Bearer 0"), Some("Basic 0")] {
        let headers: Vec<_> = wrong
            .map(|value| ("Authorization", value))
            .into_iter()
            .collect();
        let reply = exchange(address, &announced(&headers), b"").await;
        assert_eq!(reply.status, 401, "{wrong:?}");
    }

    let large = "x".repeat(MOST + 1);
    let headers = [("Authorization", auth.as_str())];
    let reply = send(address, "POST", "/echo/v1", &headers, &large).await;
    assert_eq!(reply.status, 413);
    listener.stop().await;
}

#[tokio::test]
async fn it_hears_of_a_grant_that_is_revoked_and_of_the_end() {
    let (listener, echo) = listener(Vec::new());
    let one = listener.grant_scoped(&[], GIVEN).unwrap().unwrap();
    let two = listener.grant_scoped(&[], GIVEN).unwrap().unwrap();
    listener.revoke(one.id);
    assert_eq!(*echo.left.lock().unwrap(), [one.id]);
    let gone = ask(&listener, "POST", "/echo/v1", &one.direct.unwrap().token).await;
    assert_eq!(gone.status, 401);
    let there = ask(&listener, "POST", "/echo/v1", &two.direct.unwrap().token).await;
    assert_eq!(there.status, 200);
    listener.stop().await;
    assert!(echo.closed.load(Ordering::SeqCst));
}

#[tokio::test]
async fn a_request_whose_session_ends_before_its_body_is_in_is_refused() {
    let (listener, _) = listener(Vec::new());
    let one = listener.grant_scoped(&[], GIVEN).unwrap().unwrap();
    let address = listener.address().unwrap();
    // The listener goes on, for another.
    let _two = listener.grant_scoped(&[], GIVEN).unwrap().unwrap();
    let auth = format!("Bearer {}", one.direct.unwrap().token);
    let headers = [("Authorization", auth.as_str()), ("Expect", "100-continue")];
    let head = head("POST", address, "/echo/v1", &headers, 2);
    let asks = async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(head.as_bytes()).await.unwrap();
        // Said once its head was let through and its body is waited for.
        let go_on = b"HTTP/1.1 100 Continue\r\n\r\n";
        let mut said = vec![0; go_on.len()];
        stream.read_exact(&mut said).await.unwrap();
        assert_eq!(said, go_on);
        listener.revoke(one.id);
        stream.write_all(b"{}").await.unwrap();
        read_reply(&mut stream, true).await
    };
    let reply = tokio::time::timeout(PATIENCE, asks)
        .await
        .expect("an answer");
    assert_eq!(reply.status, 401);
    listener.stop().await;
}

#[tokio::test]
async fn a_session_reaches_it_at_the_same_address_after_the_host_restarted() {
    let (before, _) = listener(Vec::new());
    let grant = before.grant_scoped(&[], GIVEN).unwrap().unwrap();
    let access = grant.direct.expect("the way to it");
    let kept = before.kept(grant.id).expect("what is kept of it");
    let address = before.address().unwrap();
    before.stop().await;

    let (after, _) = listener(Vec::new());
    after
        .take_back(kept.port, &[(SessionId(7), kept)])
        .expect("the port is had again");
    assert_eq!(after.address(), Some(address));
    let said = ask(&after, "POST", "/echo/v1", &access.token).await;
    assert_eq!(said.json()["session"], 7);
    after.stop().await;
}
