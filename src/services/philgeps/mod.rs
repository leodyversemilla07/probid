mod client;
mod parser;

use std::collections::HashSet;

use reqwest::Url;
use rmcp::schemars::{self, JsonSchema};
use scraper::ElementRef;
use serde::Serialize;

use parser::{select, text};

// This is the public destination of the Open Opportunities "Search" link.
const SEARCH: &str = "https://notices.philgeps.gov.ph/GEPSNONPILOT/Tender/SplashOpportunitiesSearchUI.aspx?menuIndex=3&ClickFrom=OpenOpp&Result=3";
const AWARDS: &str = "https://notices.philgeps.gov.ph/GEPSNONPILOT/Tender/RecentAwardNoticeUI.aspx?menuIndex=3";

#[derive(Serialize, JsonSchema)]
pub struct Listings<T> {
    source_url: String,
    fetched_at: String,
    pages_read: u8,
    has_more: bool,
    warning: Option<String>,
    records: Vec<T>,
}

#[derive(Serialize, JsonSchema)]
pub struct Opportunity {
    ref_no: String,
    title: String,
    // Preserve the dates and closing time as displayed by PhilGEPS.
    published: String,
    closing: String,
    category: Option<String>,
    agency: Option<String>,
    url: String,
}

#[derive(Serialize, JsonSchema)]
pub struct AwardListing {
    ref_no: String,
    project_title: String,
    /// Amount in PHP as displayed on the recent awards page.
    amount_php: Option<String>,
    url: String,
}

pub async fn notices(keyword: &str, pages: u8) -> Result<Listings<Opportunity>, String> {
    browse(SEARCH, keyword, pages, |cells, ref_no, title, url| {
        let [_, published, closing, detail] = cells else {
            return None;
        };
        let metadata = detail
            .select(&select("span[id$='_lblOrgAndBusCat']"))
            .next()
            .map(text)
            .unwrap_or_default();
        let (category, agency) = metadata.trim_start_matches(',').split_once(',').unwrap_or_default();
        Some(Opportunity {
            ref_no,
            title,
            url,
            published: text(*published),
            closing: text(*closing),
            category: nonempty(category),
            agency: nonempty(agency),
        })
    })
    .await
}

pub async fn awards(pages: u8) -> Result<Listings<AwardListing>, String> {
    browse(AWARDS, "", pages, |cells, ref_no, project_title, url| {
        let [_, _, amount] = cells else { return None };
        Some(AwardListing {
            ref_no,
            project_title,
            amount_php: nonempty(&text(*amount)),
            url,
        })
    })
    .await
}

fn nonempty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

async fn browse<T>(
    source: &str,
    keyword: &str,
    pages: u8,
    parse_row: fn(&[ElementRef<'_>], String, String, String) -> Option<T>,
) -> Result<Listings<T>, String> {
    let client = client::session();
    let endpoint = Url::parse(source).expect("fixed PhilGEPS URL");
    let mut post = if keyword.is_empty() {
        None
    } else {
        let form = client::fetch(&client, source, None).await?;
        Some(parser::search_form(&form, &endpoint, keyword)?)
    };
    let mut results = Listings {
        source_url: source.into(),
        fetched_at: String::new(),
        pages_read: 0,
        has_more: false,
        warning: None,
        records: Vec::new(),
    };
    let mut seen = HashSet::new();
    for page in 1..=pages {
        let response = client::fetch(&client, source, post.as_ref())
            .await
            .and_then(|html| parser::parse(&html, &endpoint, keyword, page, parse_row));
        let parsed = match response {
            Ok(parsed) => parsed,
            Err(error) if page == 1 => return Err(error),
            Err(error) => {
                results.warning = Some(format!("Incomplete results: page {page} failed. {error}"));
                break;
            }
        };
        let before = results.records.len();
        for (url, item) in parsed.rows {
            if seen.insert(url) {
                results.records.push(item);
            }
        }
        if page > 1 && before == results.records.len() {
            results.warning = Some(format!("Incomplete results: no new listings on page {page}."));
            break;
        }
        results.pages_read = page;
        post = parsed.next;
        results.has_more = post.is_some();
        if !results.has_more {
            break;
        }
    }
    results.fetched_at = laravel::now().timestamp().to_string();
    Ok(results)
}
