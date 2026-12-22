use laravel::http::client::Client;
use laravel::numeric::Decimal;
use laravel::time::civil::Date;
use rmcp::schemars::{self, JsonSchema};
use scraper::Html;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::client;
use super::parser::{select, text};

const NOTICE: &str = "https://notices.philgeps.gov.ph/GEPSNONPILOT/Tender/SplashBidNoticeAbstractUI.aspx";
const AWARD: &str = "https://notices.philgeps.gov.ph/GEPSNONPILOT/R4/R3_AwardNotice_AwardAbstract.html";
const SERVICE: &str = "https://notices.philgeps.gov.ph/p4_webservices/GEPSR3_AwardNotice.asmx/AwardAbstract_Get";

fn valid_id(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Serialize, JsonSchema)]
pub struct LiveNotice {
    pub ref_no: String,
    pub title: String,
    pub agency: Option<String>,
    pub notice_type: Option<String>,
    pub category: Option<String>,
    pub area_of_delivery: Option<String>,
    pub procurement_mode: Option<String>,
    pub status: Option<String>,
    pub posted_date: Option<String>,
    pub closing_date: Option<String>,
    pub closing_display: Option<String>,
    #[schemars(with = "Option<String>")]
    pub approved_budget: Option<Decimal>,
    pub currency: Option<String>,
    pub description: Option<String>,
    pub url: String,
    pub scraped_at: String,
}

pub async fn notice(ref_no: &str) -> Result<LiveNotice, String> {
    if !valid_id(ref_no) {
        return Err("Provide a numeric PhilGEPS reference (1–20 digits).".into());
    }
    let url = format!("{NOTICE}?menuIndex=3&refID={ref_no}");
    let html = client::fetch(&client::session(), &url, None).await?;
    parse_notice(&html, ref_no, url)
}

fn notice_date(value: &str) -> Option<String> {
    Date::strptime("%d/%m/%Y", value.split_whitespace().next()?)
        .ok()
        .map(|d| d.to_string())
}

fn parse_notice(html: &str, ref_no: &str, url: String) -> Result<LiveNotice, String> {
    let doc = Html::parse_document(html);
    let field = |id: &str| doc.select(&select(id)).next().map(text).filter(|s| !s.is_empty());
    if field("#lblDisplayReferenceNo").as_deref() != Some(ref_no) {
        return Err("PhilGEPS did not return the requested notice reference.".into());
    }
    let closing_display = field("#lblDisplayCloseDateTime");
    let approved_budget = field("#lblDisplayBudget")
        .map(|v| v.replace(',', "").parse::<Decimal>())
        .transpose()
        .map_err(|_| "Unrecognized PhilGEPS notice budget.")?;
    let description = doc
        .select(&select("#lblAbstractText"))
        .next()
        .map(|node| {
            node.text()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|s| !s.is_empty());
    Ok(LiveNotice {
        ref_no: ref_no.to_owned(),
        title: field("#lblDisplayTitle").ok_or("Missing notice title.")?,
        agency: field("#lblDisplayProcuringEntity"),
        notice_type: field("#lblHeader"),
        category: field("#lblDisplayCategory"),
        area_of_delivery: field("#lblDisplayAOD"),
        procurement_mode: field("#lblDisplayProcureMode"),
        status: field("#lblDisplayStatus"),
        posted_date: field("#lblDisplayDatePublish").as_deref().and_then(notice_date),
        closing_date: closing_display.as_deref().and_then(notice_date),
        closing_display,
        approved_budget,
        currency: field("#Label34"),
        description,
        url,
        scraped_at: laravel::now().timestamp().to_string(),
    })
}

#[derive(Serialize, JsonSchema)]
pub struct LiveAward {
    pub ref_no: String,
    pub award_id: String,
    pub project_title: String,
    pub agency: Option<String>,
    pub suppliers: Vec<String>,
    pub status: String,
    pub award_date: Option<String>,
    #[schemars(with = "Option<String>")]
    pub award_amount: Option<Decimal>,
    #[schemars(with = "Option<String>")]
    pub approved_budget: Option<Decimal>,
    pub procurement_mode: Option<String>,
    pub url: String,
    pub scraped_at: String,
}

// Never request a caller-supplied URL. Extract identifiers only from the public listing format.
pub(crate) fn award_ids(url: &str) -> Result<[&str; 4], String> {
    let invalid = "Use the exact award_url returned by list_live_awards.";
    let query = url
        .strip_prefix(AWARD)
        .and_then(|s| s.strip_prefix('?'))
        .ok_or(invalid)?;
    let mut ids = [""; 4];
    for param in query.split('&') {
        let (name, id) = param.split_once('=').ok_or(invalid)?;
        let index = ["RefID", "LineItemID", "OrgID", "AwardID"]
            .iter()
            .position(|key| name.eq_ignore_ascii_case(key))
            .ok_or(invalid)?;
        if !ids[index].is_empty() || !valid_id(id) {
            return Err(invalid.into());
        }
        ids[index] = id;
    }
    if ids.contains(&"") {
        return Err(invalid.into());
    }
    Ok(ids)
}

#[derive(Deserialize)]
struct Envelope<T> {
    d: Response<T>,
}

#[derive(Deserialize)]
struct Response<T> {
    #[serde(rename = "IsSuccessfull")]
    success: bool,
    #[serde(rename = "Value")]
    rows: Option<Vec<T>>,
}

#[derive(Deserialize)]
struct Basic {
    #[serde(rename = "AwardStatus")]
    status: String,
}

#[derive(Deserialize)]
struct NoticeInfo {
    #[serde(rename = "RefID")]
    reference: String,
    #[serde(rename = "ApprovedBudget")]
    budget: Option<Box<RawValue>>,
    #[serde(rename = "ProcurementMode")]
    mode: Option<String>,
}

#[derive(Deserialize)]
struct Organization {
    #[serde(rename = "OrgName")]
    name: Option<String>,
    #[serde(rename = "Title")]
    title: Option<String>,
}

#[derive(Deserialize)]
struct Contract {
    #[serde(rename = "ContractTitle")]
    title: Option<String>,
    #[serde(rename = "AwardDate")]
    date: Option<String>,
    #[serde(rename = "ContractAmount")]
    amount: Option<Box<RawValue>>,
}

async fn rows<T: DeserializeOwned>(http: &Client, method: &str, query: &str) -> Result<Vec<T>, String> {
    let raw = client::fetch(http, &format!("{SERVICE}{method}?{query}"), None).await?;
    let response = serde_json::from_str::<Envelope<T>>(&raw)
        .map_err(|_| format!("Unexpected PhilGEPS {method} response."))?
        .d;
    if !response.success {
        return Err(format!("PhilGEPS could not provide {method}."));
    }
    response.rows.ok_or_else(|| format!("Missing PhilGEPS {method} data."))
}

async fn one<T: DeserializeOwned>(http: &Client, method: &str, query: &str) -> Result<T, String> {
    let mut result = rows(http, method, query).await?;
    if result.len() != 1 {
        return Err(format!("Expected exactly one PhilGEPS {method} record."));
    }
    Ok(result.remove(0))
}

// Parse the original JSON token, never an intermediate binary float.
fn money(value: Option<Box<RawValue>>) -> Result<Option<Decimal>, String> {
    value
        .map(|v| v.get().parse::<Decimal>())
        .transpose()
        .map_err(|_| "Unrecognized PhilGEPS monetary amount.".into())
}

pub async fn award(link: &str) -> Result<LiveAward, String> {
    let [reference, line, org, id] = award_ids(link)?;
    let http = client::session();
    let by_id = format!("awardID={id}");
    let basic: Basic = one(&http, "AwardNoticeBasic", &by_id).await?;
    let status = basic.status;
    if !matches!(status.to_ascii_lowercase().as_str(), "posted" | "updated") {
        return Err("This award is not currently posted or updated.".into());
    }
    let notice: NoticeInfo = one(&http, "Notice", &format!("refID={reference}&awardID={id}")).await?;
    if notice.reference != reference {
        return Err("PhilGEPS returned a different notice reference for this award.".into());
    }
    let entity: Organization = one(
        &http,
        "ProcuringEntity",
        &format!("orgID=0&refID={reference}&lineItemID={line}&awardID={id}"),
    )
    .await?;
    let award: Contract = one(&http, "AwardNotice", &by_id).await?;
    let suppliers = rows::<Organization>(&http, "AwardedSupplier", &format!("awardID={id}&refID={reference}"))
        .await?
        .into_iter()
        .map(|row| {
            row.name
                .as_deref()
                .and_then(super::nonempty)
                .ok_or("Missing awardee name.")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LiveAward {
        ref_no: reference.into(),
        award_id: id.into(),
        project_title: entity
            .title
            .as_deref()
            .and_then(super::nonempty)
            .or_else(|| award.title.as_deref().and_then(super::nonempty))
            .ok_or("Missing award title.")?,
        agency: entity.name.as_deref().and_then(super::nonempty),
        suppliers,
        status,
        award_date: award
            .date
            .and_then(|d| Date::strptime("%d-%b-%Y", &d).ok())
            .map(|d| d.to_string()),
        award_amount: money(award.amount)?,
        approved_budget: money(notice.budget)?,
        procurement_mode: notice.mode.as_deref().and_then(super::nonempty),
        url: format!("{AWARD}?RefID={reference}&LineItemID={line}&OrgID={org}&AwardID={id}"),
        scraped_at: laravel::now().timestamp().to_string(),
    })
}
