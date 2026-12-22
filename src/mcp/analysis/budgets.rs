use std::collections::BTreeSet;

use laravel::db;
use laravel::numeric::Decimal;
use laravel::stream::TryStreamExt;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetSearch {
    /// Optional literal substring of the category or notice title.
    #[schemars(length(min = 1, max = 100))]
    pub category: Option<String>,
    /// Mark spreads strictly above this percentage (default 200). Does not filter results.
    pub threshold_pct: Option<u32>,
    /// Maximum categories to return (default 20).
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u64>,
}

#[derive(Serialize, JsonSchema)]
pub struct BudgetReport {
    category: Option<String>,
    threshold_pct: u32,
    categories: Vec<CategoryBudget>,
    has_more: bool,
    caveat: &'static str,
}

#[derive(Serialize, JsonSchema)]
struct CategoryBudget {
    category: String,
    sample_count: u64,
    agency_count: u64,
    #[schemars(with = "String")]
    average_budget_php: Decimal,
    #[schemars(with = "String")]
    spread_pct: Decimal,
    exceeds_threshold: bool,
    lowest: BudgetSource,
    highest: BudgetSource,
}

#[derive(Clone, Serialize, JsonSchema, db::FromRow)]
struct BudgetSource {
    ref_no: String,
    agency: String,
    category: String,
    title: String,
    #[schemars(with = "String")]
    approved_budget: Decimal,
    posted_date: Option<String>,
    url: Option<String>,
    scraped_at: String,
}

pub async fn report(category: Option<&str>, threshold_pct: u32, limit: u64) -> laravel::Result<BudgetReport> {
    // instr treats % and _ literally. Apply the filter before grouping so a
    // title match cannot pull in unrelated projects from the same category.
    let term = category.unwrap_or_default();
    let mut rows = db::query!(
        "SELECT ref_no, agency, category, title, approved_budget, posted_date, url, scraped_at
         FROM notices
         WHERE typeof(approved_budget) IN ('integer','real') AND approved_budget > 0
           AND lower(trim(category)) NOT IN ('', 'unknown') AND trim(ref_no) <> ''
           AND (instr(lower(category), lower({term})) OR instr(lower(title), lower({term})))
         ORDER BY lower(trim(category)), approved_budget, ref_no"
    )
    .cursor_as::<BudgetSource>();

    let mut categories: Vec<CategoryBudget> = Vec::new();
    let mut has_more = false;
    let mut next = rows.try_next().await?;
    while let Some(lowest) = next.take() {
        let name = lowest.category.trim_matches(' ');
        let mut agencies = BTreeSet::new();
        let mut total = Decimal::from(0);
        let mut sample_count = 0_u64;
        // The cursor orders a category by budget, then reference. Only the
        // endpoints and the running totals need to survive this group.
        let mut highest = lowest.clone();
        loop {
            let agency = highest.agency.trim();
            if !agency.is_empty() && !agency.eq_ignore_ascii_case("unknown") {
                agencies.insert(agency.to_ascii_lowercase());
            }
            total += &highest.approved_budget;
            sample_count += 1;
            match rows.try_next().await? {
                Some(row) if name.eq_ignore_ascii_case(row.category.trim_matches(' ')) => highest = row,
                following => {
                    next = following;
                    break;
                }
            }
        }
        if sample_count < 2 {
            continue;
        }
        let min = &lowest.approved_budget;
        let increase = (&highest.approved_budget - min) * Decimal::from(100);
        let spread = &increase / min;
        // Keep only the top groups, in unrounded spread order. Equal spreads
        // retain the query's alphabetical category order.
        let pos = categories.partition_point(|c| c.spread_pct >= spread);
        if categories.len() == limit as usize {
            has_more = true;
            if pos == categories.len() {
                continue;
            }
            categories.pop();
        }
        categories.insert(
            pos,
            CategoryBudget {
                category: name.to_owned(),
                sample_count,
                agency_count: agencies.len() as u64,
                average_budget_php: (total / Decimal::from(sample_count)).round(2),
                spread_pct: spread,
                exceeds_threshold: increase > min * Decimal::from(threshold_pct),
                lowest,
                highest,
            },
        );
    }
    for group in &mut categories {
        group.spread_pct = group.spread_pct.round(2);
    }
    Ok(BudgetReport {
        category: category.map(str::to_owned),
        threshold_pct,
        categories,
        has_more,
        caveat: "These are project budgets across cached agencies and years, not unit prices. Compare quantities, specifications and dates before interpreting a spread. It does not establish overpricing.",
    })
}
