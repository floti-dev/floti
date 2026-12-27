//! The push relay, but for the push service behind it: it takes what a host
//! hands over, on loopback, and gives it to the test.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::PATIENCE;

/// One message a host handed over.
#[derive(Debug)]
pub struct Handed {
    /// The phone's address.
    pub to: String,
    pub sealed: Vec<u8>,
    pub urgent: bool,
}

pub struct PushRelay {
    url: String,
    status: Arc<AtomicU16>,
    handed: mpsc::UnboundedReceiver<Handed>,
    serving: JoinHandle<()>,
}

impl PushRelay {
    /// One that answers 202 to everything.
    pub async fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let status = Arc::new(AtomicU16::new(202));
        let (tell, handed) = mpsc::unbounded_channel();
        let answers = Arc::clone(&status);
        let serving = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                // One cut off as the host stops hands nothing over.
                if let Some(taken) = take(stream, &answers).await {
                    let _ = tell.send(taken);
                }
            }
        });
        Self {
            url,
            status,
            handed,
            serving,
        }
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// Answers `status` from now on.
    pub fn answer(&self, status: u16) {
        self.status.store(status, Ordering::SeqCst);
    }

    /// The next message, waiting for it.
    pub async fn next(&mut self) -> Handed {
        tokio::time::timeout(PATIENCE, self.handed.recv())
            .await
            .expect("the host hands a message over")
            .expect("the relay runs")
    }
}

impl Drop for PushRelay {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

async fn take(stream: TcpStream, status: &AtomicU16) -> Option<Handed> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    stream.read_line(&mut line).await.ok()?;
    // Whoever runs the tests may ask what listens here: a Floti asks each server
    // of its sessions. That hands nothing over.
    if line.is_empty() || line.starts_with("GET ") {
        return None;
    }
    assert_eq!(line.trim_end(), "POST /v1/send HTTP/1.1");
    let mut length = 0;
    loop {
        line.clear();
        stream.read_line(&mut line).await.ok()?;
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().expect("a length");
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    let status = status.load(Ordering::SeqCst);
    let answer =
        format!("HTTP/1.1 {status} Said\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
    stream.write_all(answer.as_bytes()).await.ok()?;
    let body: Value = serde_json::from_slice(&body).expect("a JSON body");
    let text = |value: &Value| value.as_str().expect("a text").to_owned();
    Some(Handed {
        to: text(&body["to"]["value"]),
        sealed: URL_SAFE_NO_PAD
            .decode(text(&body["message"]))
            .expect("base64url"),
        urgent: body["urgent"].as_bool().expect("urgent or not"),
    })
}
