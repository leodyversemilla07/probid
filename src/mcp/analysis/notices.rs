use std::collections::BTreeMap;

use laravel::db::{self, col};
use laravel::numeric::Decimal;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::{Limitation, MAX_ROWS, SAMPLE_SIZE, validate_scope};

const MAX_SPREADS: usize = 3;

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoticeScope {
    /// Exact agency name from search_notices.
    agency: String,
    /// Optional posting year. Excludes undated notices when supplied.
    #[schemars(range(min = 1900, max = 9999))]
    year: Option<u16>,
}

impl NoticeScope {
    pub fn validate(&self) -> Result<(), String> {
        validate_scope(&self.agency, self.year)
    }
}

// Project only the fields needed for screening and source verification.
#[derive(Clone, db::FromRow, Serialize, JsonSchema)]
pub struct NoticeRow {
    ref_no: String,
    title: String,
    posted_date: Option<String>,
    notice_type: Option<String>,
    category: Option<String>,
    #[schemars(with = "Option<String>")]
    approved_budget: Option<Decimal>,
    url: Option<String>,
    scraped_at: String,
}

#[derive(Serialize, JsonSchema)]
pub struct NoticeAnalysis {
    scope: NoticeScope,
    rows_scanned: usize,
    known_mode_count: usize,
    categorized_positive_budget_count: usize,
    comparable_categories: usize,
    limitations: Vec<Limitation>,
    findings: Vec<NoticeFinding>,
    more_findings: bool,
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "reason_code")]
enum NoticeFinding {
    R4 {
        summary: String,
        procurement_mode: String,
        mode_count: usize,
        #[schemars(with = "String")]
        share_pct: Decimal,
        sample: Vec<NoticeRow>,
        confidence: &'static str,
        caveat: &'static str,
        follow_up: &'static str,
    },
    R5 {
        summary: String,
        category: String,
        sample_count: usize,
        #[schemars(with = "String")]
        spread_pct: Decimal,
        lowest: Box<NoticeRow>,
        highest: Box<NoticeRow>,
        confidence: &'static str,
        caveat: &'static str,
        follow_up: &'static str,
    },
}

pub async fn load(scope: &NoticeScope) -> laravel::Result<Vec<NoticeRow>> {
    let mut query = db::table("notices").filter(col("agency").eq(&scope.agency));
    if let Some(year) = scope.year {
        query = query.filter(col("posted_date").starts_with(format!("{year}-")));
    }
    query
        .select([
            "ref_no",
            "title",
            "posted_date",
            "notice_type",
            "category",
            "approved_budget",
            "url",
            "scraped_at",
        ])
        .order_by("ref_no")
        .limit((MAX_ROWS + 1) as u64)
        .get()
        .await
}

fn known(label: Option<&str>) -> Option<&str> {
    label
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("unknown"))
}

pub fn analyze(scope: NoticeScope, rows: &[NoticeRow]) -> Result<NoticeAnalysis, String> {
    if rows.len() > MAX_ROWS {
        return Err(format!(
            "More than {MAX_ROWS} notices match. Narrow by posting year; no analysis was performed."
        ));
    }
    let mut modes: BTreeMap<String, Vec<&NoticeRow>> = BTreeMap::new();
    let mut categories: BTreeMap<String, Vec<(&Decimal, &NoticeRow)>> = BTreeMap::new();
    for row in rows.iter().filter(|row| !row.ref_no.trim().is_empty()) {
        // The legacy cache records procurement mode in notice_type.
        if let Some(mode) = known(row.notice_type.as_deref()) {
            modes.entry(mode.to_lowercase()).or_default().push(row);
        }
        if let Some(category) = known(row.category.as_deref())
            && let Some(budget) = &row.approved_budget
            && budget > &Decimal::from(0)
        {
            categories
                .entry(category.to_lowercase())
                .or_default()
                .push((budget, row));
        }
    }
    let known_mode_count: usize = modes.values().map(Vec::len).sum();
    let categorized_positive_budget_count = categories.values().map(Vec::len).sum();
    let comparable_categories = categories.values().filter(|group| group.len() >= 2).count();
    let mut findings = Vec::new();
    if known_mode_count >= 10
        && let Some(group) = modes.into_values().max_by_key(Vec::len)
        && group.len() * 100 >= known_mode_count * 80
    {
        let mode = group[0].notice_type.as_deref().unwrap().trim();
        findings.push(NoticeFinding::R4 {
            summary: format!(
                "{mode} accounts for {} of {known_mode_count} notices with a known mode (at least 80%).",
                group.len()
            ),
            procurement_mode: mode.to_owned(),
            mode_count: group.len(),
            share_pct: (Decimal::from(group.len() * 100) / Decimal::from(known_mode_count)).round(2),
            sample: group.into_iter().take(SAMPLE_SIZE).cloned().collect(),
            confidence: "medium",
            caveat: "A specialized purchasing program or selective cache coverage can concentrate modes.",
            follow_up: "Check the procurement plan and compare similar procurements, including notices missing a mode.",
        });
    }

    let mut spreads = Vec::new();
    for group in categories.into_values().filter(|g| g.len() >= 2) {
        let &(min, lowest) = group.iter().min_by_key(|(budget, _)| *budget).unwrap();
        let &(max, highest) = group.iter().max_by_key(|(budget, _)| *budget).unwrap();
        if max >= &(min * Decimal::from(3)) {
            let spread = (max - min) * Decimal::from(100) / min;
            spreads.push((spread, lowest, highest, group.len()));
        }
    }
    spreads.sort_by(|a, b| b.0.cmp(&a.0));
    let more_findings = spreads.len() > MAX_SPREADS;
    for (spread, lowest, highest, sample_count) in spreads.into_iter().take(MAX_SPREADS) {
        let category = lowest.category.as_deref().unwrap().trim();
        findings.push(NoticeFinding::R5 {
            summary: format!("The highest {category} budget is at least three times the lowest across {sample_count} notices."),
            category: category.to_owned(),
            sample_count,
            spread_pct: spread.round(2),
            lowest: Box::new(lowest.clone()),
            highest: Box::new(highest.clone()),
            confidence: if sample_count < 5 { "low" } else { "medium" },
            caveat: "These are whole-project budgets, not unit prices. Different quantities or specifications can explain the spread.",
            follow_up: "Compare line items, quantities, specifications and delivery terms before drawing pricing conclusions.",
        });
    }
    let mut limitations = Vec::new();
    if known_mode_count < 10 || comparable_categories == 0 {
        limitations.push(Limitation {
            reason_code: "R7",
            note: "Limited notice data. R4 needs ten known modes; R5 needs at least two positive budgets in one category.",
        });
    }
    Ok(NoticeAnalysis {
        scope,
        rows_scanned: rows.len(),
        known_mode_count,
        categorized_positive_budget_count,
        comparable_categories,
        limitations,
        findings,
        more_findings,
    })
}
