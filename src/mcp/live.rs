use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

use crate::services::philgeps::{self, AgencyListing, AwardListing, Listings, Opportunity};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiveSearch {
    /// Public keyword sent to PhilGEPS.
    #[schemars(length(min = 1, max = 100))]
    query: String,
    /// Maximum public result pages (default 1).
    #[schemars(range(min = 1, max = 3))]
    pages: Option<u8>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AwardLookup {
    /// Copy the full public URL from a list_live_awards record.
    pub award_url: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListingPages {
    /// Maximum public result pages (default 1).
    #[schemars(range(min = 1, max = 3))]
    pages: Option<u8>,
}

fn page_count(pages: Option<u8>) -> Result<u8, String> {
    match pages.unwrap_or(1) {
        n @ 1..=3 => Ok(n),
        _ => Err("pages must be between 1 and 3.".into()),
    }
}

pub async fn notices(input: LiveSearch) -> Result<Listings<Opportunity>, String> {
    let keyword = input.query.trim();
    if keyword.is_empty() || keyword.chars().count() > 100 || keyword.contains(char::is_control) {
        return Err("Provide a keyword of 1–100 printable characters.".into());
    }
    philgeps::notices(keyword, page_count(input.pages)?)
        .await
        .map_err(|error| format!("{error} Use search_notices for cached results."))
}

pub async fn agencies(input: ListingPages) -> Result<Listings<AgencyListing>, String> {
    philgeps::agencies(page_count(input.pages)?).await
}

pub async fn awards(input: ListingPages) -> Result<Listings<AwardListing>, String> {
    philgeps::awards(page_count(input.pages)?)
        .await
        .map_err(|error| format!("{error} Use search_awards for cached results."))
}
