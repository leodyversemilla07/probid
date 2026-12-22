use laravel::db;
use laravel::numeric::Decimal;
use laravel::stream::TryStreamExt;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::{SAMPLE_SIZE, repeat_default};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepeatSearch {
    /// Minimum distinct references across all cached agencies and years (default 3).
    #[serde(default = "repeat_default")]
    #[schemars(range(min = 2, max = 100))]
    pub min_count: usize,
    /// Maximum suppliers to return (default 20).
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u64>,
}

#[derive(Serialize, JsonSchema)]
pub struct RepeatReport {
    min_count: usize,
    suppliers: Vec<RepeatAwardee>,
    has_more: bool,
    caveat: &'static str,
}

#[derive(Serialize, JsonSchema)]
struct RepeatAwardee {
    supplier: String,
    distinct_references: u64,
    agency_count: u64,
    /// Cached rows, including spelling variants on a single reference.
    award_count: u64,
    amounts_recorded: u64,
    /// Sum of non-null recorded award amounts in PHP, not payments.
    #[schemars(with = "Option<String>")]
    total_value_php: Option<Decimal>,
    sample: Vec<AwardSource>,
}

#[derive(Serialize, JsonSchema, db::FromRow)]
struct AwardSource {
    #[serde(skip)]
    distinct_references: u64,
    #[serde(skip)]
    agency_count: u64,
    ref_no: String,
    supplier: String,
    agency: String,
    award_date: Option<String>,
    #[schemars(with = "Option<String>")]
    award_amount: Option<Decimal>,
    url: Option<String>,
    scraped_at: String,
}

pub async fn report(min_count: usize, limit: u64) -> laravel::Result<RepeatReport> {
    // Limit suppliers, not awards. Read their rows in one snapshot and add the
    // amounts as decimals rather than using SQLite's floating-point SUM.
    let minimum = min_count as i64;
    let take = (limit + 1) as i64;
    // Materialize the normalized key so SQLite can index the join instead of
    // scanning the awards table once per ranked supplier.
    let mut rows = db::query!(
        "WITH eligible AS MATERIALIZED (
            SELECT lower(trim(supplier)) AS supplier_key, ref_no, supplier, agency,
                   award_date, award_amount, url, scraped_at
            FROM awards
            WHERE lower(trim(supplier)) NOT IN ('', 'unknown') AND trim(ref_no) <> ''
        ), ranked AS (
            SELECT supplier_key, count(DISTINCT ref_no) AS distinct_references,
                   count(DISTINCT lower(trim(agency))) FILTER (
                       WHERE lower(trim(agency)) NOT IN ('', 'unknown')
                   ) AS agency_count
            FROM eligible GROUP BY supplier_key
            HAVING count(DISTINCT ref_no) >= {minimum}
            ORDER BY distinct_references DESC, supplier_key LIMIT {take}
        )
        SELECT e.ref_no, e.supplier, e.agency, e.award_date, e.award_amount, e.url, e.scraped_at,
               r.distinct_references, r.agency_count
        FROM ranked r JOIN eligible e USING (supplier_key)
        ORDER BY r.distinct_references DESC, r.supplier_key, e.ref_no, e.supplier"
    )
    .cursor_as::<AwardSource>();

    let mut suppliers: Vec<RepeatAwardee> = Vec::new();
    let mut has_more = false;
    while let Some(row) = rows.try_next().await? {
        let name = row.supplier.trim_matches(' ');
        if suppliers.last().is_none_or(|s| !s.supplier.eq_ignore_ascii_case(name)) {
            if suppliers.len() == limit as usize {
                has_more = true;
                break;
            }
            suppliers.push(RepeatAwardee {
                supplier: name.to_owned(),
                distinct_references: row.distinct_references,
                agency_count: row.agency_count,
                award_count: 0,
                amounts_recorded: 0,
                total_value_php: None,
                sample: Vec::new(),
            });
        }
        let group = suppliers.last_mut().unwrap();
        group.award_count += 1;
        if let Some(amount) = &row.award_amount {
            group.amounts_recorded += 1;
            *group.total_value_php.get_or_insert_with(|| Decimal::from(0)) += amount;
        }
        if group.sample.len() < SAMPLE_SIZE && group.sample.last().is_none_or(|s| s.ref_no != row.ref_no) {
            group.sample.push(row);
        }
    }
    Ok(RepeatReport {
        min_count,
        suppliers,
        has_more,
        caveat: "Repeat awards may reflect specialization or incomplete coverage. Verify supplier identities and duplicate rows before attributing totals. Frequency alone does not show wrongdoing.",
    })
}
