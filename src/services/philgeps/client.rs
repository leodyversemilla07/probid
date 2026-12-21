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
    for attempt in 0..2 {
        throttle().await;
        let request = match post {
            Some(form) => client.post(&form.url).form(&form.fields),
            None => client.get(url),
        };
        match request.await {
            Ok(response) if response.successful() => return Ok(response.text().into_owned()),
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
