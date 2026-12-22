use std::collections::BTreeMap;
use std::time::Duration;

use laravel::http::client::{Client, Error};
use laravel::prelude::*;
use reqwest::redirect::Policy;
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep_until};

// Separate cookie jars per lookup, but one request budget across concurrent MCP calls.
static LAST_REQUEST: Mutex<Option<Instant>> = Mutex::const_new(None);

async fn throttle() {
    let mut last = LAST_REQUEST.lock().await;
    if let Some(start) = *last {
        sleep_until(start + Duration::from_secs(2)).await;
    }
    *last = Some(Instant::now());
}

pub(super) fn session() -> Client {
    Client::new()
        .user_agent(concat!("Probid/", env!("CARGO_PKG_VERSION")))
        .timeout(15.seconds())
        .configure_transport(|transport| transport.cookie_store(true).redirect(Policy::none()))
}

pub(super) struct Postback {
    pub url: String,
    pub fields: BTreeMap<String, String>,
}

pub(super) async fn fetch(client: &Client, url: &str, post: Option<&Postback>) -> Result<String, String> {
    fetch_with(client, url, post, |body| Ok(Some(body))).await
}

// A parser may return None for a transient, header-only listing. Share the transport's
// two-attempt budget rather than multiplying retries for each kind of failure.
pub(super) async fn fetch_with<T>(
    client: &Client,
    url: &str,
    post: Option<&Postback>,
    parse: impl Fn(String) -> Result<Option<T>, String>,
) -> Result<T, String> {
    for attempt in 0..2 {
        throttle().await;
        let request = match post {
            Some(form) => client.post(&form.url).form(&form.fields),
            // The public award abstract uses ASP.NET JSON web services.
            None if url.contains(".asmx/") => client
                .get(url)
                .header("Content-Type", "application/json; charset=utf-8"),
            None => client.get(url),
        };
        match request.await {
            Ok(response) if response.successful() => match parse(response.text().into_owned())? {
                Some(value) => return Ok(value),
                None if attempt == 0 => continue,
                None => {
                    return Err(
                        "PhilGEPS returned only column headings after retrying. No empty result was confirmed.".into(),
                    );
                }
            },
            Ok(response)
                if attempt == 0
                    && matches!(response.status().as_u16(), 502..=504)
                    && response.header("retry-after").is_none() =>
            {
                continue;
            }
            Ok(response) => return Err(format!("PhilGEPS returned HTTP {}.", response.status().as_u16())),
            Err(Error::Connection(_)) if attempt == 0 => continue,
            Err(error) => {
                eprintln!("PhilGEPS request failed: {error}");
                return Err("Could not reach PhilGEPS.".into());
            }
        }
    }
    unreachable!("the final request always returns")
}
