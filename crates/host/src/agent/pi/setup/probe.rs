//! Asking a server which models it has: `GET <base>/v1/models`, from the
//! host, so an address is the host's own network's. It is asked only when the
//! user or an agent of theirs has it asked.

use std::time::Duration;

use floti_protocol::channels::pi_setup::{PiProbed, PiServerModel};
use serde_json::Value;
use url::Url;

use super::ANTHROPIC_API;
use crate::plugins::net::transport::{Hop, HopResult, Route, Transport};

/// How long a server has to answer, redirects included.
pub const WITHIN: Duration = Duration::from_secs(5);

/// How many redirects are followed, each to the same host.
const HOPS: usize = 3;

/// More than any server a person sets up by hand has.
const MOST_MODELS: usize = 2000;

/// What a server calls the tokens a model takes, the one it runs with before
/// the most it could.
const WINDOWS: [&str; 6] = [
    "/meta/n_ctx",
    "/loaded_context_length",
    "/max_model_len",
    "/context_length",
    "/context_window",
    "/max_context_length",
];

/// `typed` written whole: `localhost:8000` is `http://localhost:8000`.
pub fn whole(typed: &str) -> String {
    let typed = typed.trim();
    let scheme = if typed.contains("://") { "" } else { "http://" };
    format!("{scheme}{typed}")
}

/// `typed` as an address, or why it is none.
pub fn address(typed: &str) -> Result<Url, String> {
    let url = Url::parse(&whole(typed)).map_err(|_| wrong_address())?;
    let web = matches!(url.scheme(), "http" | "https") && url.has_host();
    web.then_some(url).ok_or_else(wrong_address)
}

fn wrong_address() -> String {
    "Type the server's address, such as http://localhost:8000/v1.".to_owned()
}

/// The address a server is asked at, and the one Pi takes for `api`: what
/// speaks OpenAI's API is named with its `/v1`, and Anthropic's without.
fn addresses(base: &Url, api: &str) -> (Url, String) {
    let mut root = base.clone();
    root.set_query(None);
    root.set_fragment(None);
    let path = root.path().trim_end_matches('/');
    let path = path.strip_suffix("/v1").unwrap_or(path).to_owned();
    let mut models = root.clone();
    models.set_path(&format!("{path}/v1/models"));
    root.set_path(&if api == ANTHROPIC_API {
        path
    } else {
        format!("{path}/v1")
    });
    (models, root.as_str().trim_end_matches('/').to_owned())
}

/// The models of the server at `base`, asked with `key` where there is one.
pub async fn models(
    transport: &Transport,
    base: &Url,
    api: &str,
    key: Option<&str>,
    within: Duration,
) -> Result<PiProbed, String> {
    let (mut url, base_url) = addresses(base, api);
    let host = |url: &Url| url.host_str().map(str::to_owned);
    let asked = host(&url);
    let ask = async {
        for _ in 0..=HOPS {
            let hop = Hop {
                url: url.clone(),
                method: "GET".to_owned(),
                headers: headers(api, key),
                body: None,
            };
            // What the transport says may quote the address, never the key.
            let answer = transport
                .send(&hop, Route::for_url(&url))
                .await
                .map_err(|err| format!("The server did not answer. {}", err.message))?;
            match answer {
                HopResult::Response { status, body, .. } => return read(status, &body),
                HopResult::Redirect { location, .. } => {
                    let next = url.join(&location).map_err(|_| elsewhere())?;
                    let safe = next.scheme() == "https" || next.scheme() == url.scheme();
                    if host(&next) != asked || !safe {
                        return Err(elsewhere());
                    }
                    url = next;
                }
            }
        }
        Err("The server sends on from one address to the next.".to_owned())
    };
    let models = tokio::time::timeout(within, ask)
        .await
        .map_err(|_| format!("The server did not answer in {} seconds.", within.as_secs()))??;
    Ok(PiProbed { base_url, models })
}

fn elsewhere() -> String {
    "The server sends on to another address. Type that one if you know it.".to_owned()
}

fn headers(api: &str, key: Option<&str>) -> Vec<(String, String)> {
    let mut headers = vec![("accept".to_owned(), "application/json".to_owned())];
    let Some(key) = key else {
        return headers;
    };
    if api == ANTHROPIC_API {
        headers.push(("x-api-key".to_owned(), key.to_owned()));
        headers.push(("anthropic-version".to_owned(), "2023-06-01".to_owned()));
    } else {
        headers.push(("authorization".to_owned(), format!("Bearer {key}")));
    }
    headers
}

fn read(status: u16, body: &[u8]) -> Result<Vec<PiServerModel>, String> {
    match status {
        200..=299 => {}
        401 | 403 => return Err("The server wants a key, or another one.".to_owned()),
        404 => return Err("The server lists no models at this address.".to_owned()),
        status => return Err(format!("The server answered with error {status}.")),
    }
    let unreadable = || "The server's answer is no list of models.".to_owned();
    let answer: Value = serde_json::from_slice(body).map_err(|_| unreadable())?;
    let listed = answer
        .get("data")
        .or_else(|| answer.get("models"))
        .unwrap_or(&answer)
        .as_array()
        .ok_or_else(unreadable)?;
    let mut models: Vec<PiServerModel> = Vec::new();
    for entry in listed.iter().take(MOST_MODELS) {
        let Some(id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        if id.trim().is_empty() || models.iter().any(|model| model.id == id) {
            continue;
        }
        models.push(PiServerModel {
            id: id.to_owned(),
            context_window: WINDOWS
                .iter()
                .find_map(|at| entry.pointer(at)?.as_u64())
                .filter(|window| *window > 0),
            max_tokens: None,
            reasoning: false,
        });
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// A server that gives each answer to one request, in turn, and what it
    /// was asked.
    fn server(answers: Vec<String>) -> (Url, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            answers
                .iter()
                .map(|answer| {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut asked = Vec::new();
                    while !asked.ends_with(b"\r\n\r\n") {
                        let mut byte = [0];
                        stream.read_exact(&mut byte).unwrap();
                        asked.push(byte[0]);
                    }
                    stream.write_all(answer.as_bytes()).unwrap();
                    String::from_utf8(asked).unwrap()
                })
                .collect()
        });
        (address(&base).unwrap(), served)
    }

    fn answer(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: {}\r\n{headers}\r\n{body}",
            body.len()
        )
    }

    const LISTED: &str = r#"{ "data": [
        { "id": "a", "max_model_len": 32768 }, { "id": "b" }, { "id": "a" }, { "id": " " },
        { "id": "c", "max_context_length": 9, "meta": { "n_ctx": 4096 } }
    ] }"#;

    #[tokio::test]
    async fn a_servers_models_are_read_past_a_redirect_on_it_with_the_window_it_says() {
        let (base, served) = server(vec![
            answer("307 Temporary Redirect", "location: /inner/models\r\n", ""),
            answer("200 OK", "", LISTED),
        ]);
        let probed = models(
            &Transport::new(),
            &base,
            "openai-completions",
            Some("the-key"),
            Duration::from_secs(30),
        )
        .await
        .unwrap();
        assert_eq!(probed.base_url, format!("{}v1", base));
        let read: Vec<_> = probed
            .models
            .iter()
            .map(|model| (model.id.as_str(), model.context_window))
            .collect();
        assert_eq!(read, [("a", Some(32768)), ("b", None), ("c", Some(4096))]);
        let asked = served.join().unwrap();
        assert!(asked[0].starts_with("GET /v1/models "));
        assert!(asked[1].starts_with("GET /inner/models "));
        assert!(asked.iter().all(|asked| asked.contains("Bearer the-key")));
    }

    #[tokio::test]
    async fn a_key_goes_to_no_other_host_and_a_refusal_says_what_to_do() {
        for (given, says) in [
            (
                answer(
                    "302 Found",
                    "location: http://elsewhere.example.com/\r\n",
                    "",
                ),
                "another address",
            ),
            (answer("401 Unauthorized", "", "the-key"), "wants a key"),
            (answer("200 OK", "", "<html>"), "no list of models"),
            (answer("500 Oops", "", ""), "error 500"),
        ] {
            let (base, served) = server(vec![given]);
            let refused = models(
                &Transport::new(),
                &base,
                ANTHROPIC_API,
                Some("the-key"),
                Duration::from_secs(30),
            )
            .await
            .unwrap_err();
            assert!(refused.contains(says), "{refused}");
            assert!(!refused.contains("the-key"));
            assert!(served.join().unwrap()[0].contains("x-api-key: the-key"));
        }
    }

    #[tokio::test]
    async fn a_server_that_says_nothing_is_not_waited_for() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = address(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let refused = models(&Transport::new(), &base, "", None, Duration::ZERO)
            .await
            .unwrap_err();
        assert!(refused.contains("did not answer in"), "{refused}");
    }

    #[test]
    fn an_address_is_taken_with_its_v1_or_without_and_is_one_of_the_web() {
        for (typed, api, asked, taken) in [
            (
                "http://localhost:1234",
                "openai-completions",
                "http://localhost:1234/v1/models",
                "http://localhost:1234/v1",
            ),
            (
                "localhost:1234/v1/",
                "openai-completions",
                "http://localhost:1234/v1/models",
                "http://localhost:1234/v1",
            ),
            (
                "https://lab.example.com/llm/v1",
                ANTHROPIC_API,
                "https://lab.example.com/llm/v1/models",
                "https://lab.example.com/llm",
            ),
        ] {
            let (models, base) = addresses(&address(typed).unwrap(), api);
            assert_eq!((models.as_str(), base.as_str()), (asked, taken));
        }
        for wrong in ["", "two words", "file:///etc/passwd", "ftp://a"] {
            assert!(address(wrong).is_err(), "{wrong}");
        }
    }
}
