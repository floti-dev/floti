//! A session's agent tools called over HTTP, as an MCP client speaks to the
//! host's listener, with the URL and bearer token the session was given.

use std::net::SocketAddr;

use floti_host::testkit::PATIENCE;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// A tool's answer: whether it failed, and the blocks of text it gave.
#[derive(Debug)]
pub struct Called {
    pub failed: bool,
    pub blocks: Vec<String>,
}

impl Called {
    /// The JSON block of an answer that succeeded.
    pub fn done(&self) -> Value {
        assert!(!self.failed, "the call was refused: {self:?}");
        serde_json::from_str(self.blocks.get(1).expect("a JSON block")).expect("JSON")
    }
}

/// One call of `tool` with `arguments` at `url`, with `token`.
pub async fn call(url: &str, token: &str, tool: &str, arguments: Value) -> Called {
    let reply = post(
        url,
        token,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                 "params": { "name": tool, "arguments": arguments } }),
    )
    .await;
    assert_eq!(reply.status, 200, "{reply:?}");
    // A call that may wait answers as an event stream: one `data:` line
    // holds the JSON-RPC answer.
    let text = String::from_utf8_lossy(&reply.body);
    let body = text
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("data:"))
        .map_or(text.as_ref(), str::trim);
    let answer: Value = serde_json::from_str(body).unwrap_or_else(|err| panic!("{err}: {text}"));
    assert!(answer.get("error").is_none(), "{answer}");
    let result = &answer["result"];
    Called {
        failed: result["isError"].as_bool().unwrap_or(false),
        blocks: result["content"]
            .as_array()
            .expect("content")
            .iter()
            .filter_map(|block| block["text"].as_str().map(str::to_owned))
            .collect(),
    }
}

/// The status `url` answers a listing of its tools with, for `token`.
pub async fn status_of(url: &str, token: &str) -> u16 {
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    post(url, token, &list).await.status
}

#[derive(Debug)]
struct Reply {
    status: u16,
    body: Vec<u8>,
}

/// `http://<address><path>` split.
fn split_url(url: &str) -> (SocketAddr, String) {
    let rest = url.strip_prefix("http://").expect("an http URL");
    let (address, path) = rest.split_at(rest.find('/').expect("a path"));
    (address.parse().expect("an address"), path.to_owned())
}

/// One POST of `body` to `url` with `token`.
async fn post(url: &str, token: &str, body: &Value) -> Reply {
    let (address, path) = split_url(url);
    let body = body.to_string();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\
         Accept: application/json, text/event-stream\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nAuthorization: Bearer {token}\r\n\r\n",
        body.len()
    );
    tokio::time::timeout(PATIENCE, async {
        let mut stream = TcpStream::connect(address).await.expect("connect");
        stream.write_all(head.as_bytes()).await.expect("send");
        stream.write_all(body.as_bytes()).await.expect("send");
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.expect("read");
        parse_reply(&answer)
    })
    .await
    .expect("an answer within the patience")
}

fn parse_reply(answer: &[u8]) -> Reply {
    let end = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("a head");
    let head = String::from_utf8_lossy(&answer[..end]).into_owned();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("a status");
    let chunked = head.lines().any(|line| {
        line.to_ascii_lowercase()
            .starts_with("transfer-encoding: chunked")
    });
    let mut body = answer[end + 4..].to_vec();
    if chunked {
        let mut plain = Vec::new();
        let mut rest = body.as_slice();
        while let Some(at) = rest.windows(2).position(|window| window == b"\r\n") {
            let size = usize::from_str_radix(std::str::from_utf8(&rest[..at]).unwrap().trim(), 16)
                .expect("a chunk size");
            if size == 0 {
                break;
            }
            plain.extend_from_slice(&rest[at + 2..at + 2 + size]);
            rest = &rest[at + 2 + size + 2..];
        }
        body = plain;
    }
    Reply { status, body }
}
