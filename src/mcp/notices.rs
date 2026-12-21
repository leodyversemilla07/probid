use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::models::Notice;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoticeSearch {
    /// Literal substring of the reference, title, description or category.
    pub query: Option<String>,
    pub agency: Option<String>,
    /// Maximum notices to return (default 20).
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoticeLookup {
    /// Exact reference, including any leading zeros.
    pub ref_no: String,
}

#[derive(Serialize, JsonSchema)]
pub struct NoticeResults {
    notices: Vec<Notice>,
    has_more: bool,
}

#[derive(Serialize, JsonSchema)]
pub struct NoticeDetail {
    pub notice: Option<Notice>,
}

pub async fn search(input: NoticeSearch, limit: u64) -> laravel::Result<NoticeResults> {
    let mut query = Notice::query();
    if let Some(term) = input.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        query = query.filter(
            Notice::ref_no.contains(term)
                | Notice::title.contains(term)
                | Notice::description.contains(term)
                | Notice::category.contains(term),
        );
    }
    let mut notices = query
        .filter(Notice::agency.contains_if_some(input.agency.as_deref().map(str::trim)))
        .order_by(Notice::posted_date.desc())
        .order_by(Notice::ref_no.asc())
        .limit(limit + 1)
        .get()
        .await?;
    let has_more = notices.len() > limit as usize;
    notices.truncate(limit as usize);
    Ok(NoticeResults { notices, has_more })
}

pub async fn detail(ref_no: &str) -> laravel::Result<NoticeDetail> {
    Ok(NoticeDetail {
        notice: Notice::find(ref_no).await?,
    })
}
