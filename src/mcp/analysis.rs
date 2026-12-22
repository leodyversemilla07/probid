pub mod budgets;
pub mod network;
pub mod notices;
pub mod probe;
pub mod repeats;
pub mod supplier;

use std::collections::{BTreeMap, BTreeSet};

use laravel::db::{self, col};
use laravel::numeric::Decimal;
use laravel::time::civil::Date;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::models::Award;

const MAX_ROWS: usize = 2_000;
const MAX_PER_RULE: usize = 5;
const SAMPLE_SIZE: usize = 5;

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisInput {
    /// Exact agency name from search_awards, not a substring.
    agency: String,
    /// Optional YYYY prefix of the award date. Undated records are then excluded.
    #[schemars(range(min = 1900, max = 9999))]
    year: Option<u16>,
    /// Minimum distinct references for one supplier.
    #[serde(default = "repeat_default")]
    #[schemars(range(min = 2, max = 100))]
    repeat_min_count: usize,
    /// Maximum days between consecutive awards in a title cluster.
    #[serde(default = "gap_default")]
    #[schemars(range(min = 1, max = 90))]
    split_gap_days: i32,
    /// Screening benchmark in whole pesos, not a determination of any applicable legal threshold.
    #[serde(default = "benchmark_default")]
    #[schemars(range(min = 1, max = 1_000_000_000))]
    split_benchmark_php: u32,
}

fn repeat_default() -> usize {
    3
}
fn gap_default() -> i32 {
    30
}
fn benchmark_default() -> u32 {
    2_000_000
}

fn validate_scope(agency: &str, year: Option<u16>) -> Result<(), String> {
    if agency.trim().is_empty() {
        return Err("Provide one exact agency name from the cache.".into());
    }
    if year.is_some_and(|year| !(1900..=9999).contains(&year)) {
        return Err("year must be between 1900 and 9999.".into());
    }
    Ok(())
}

#[derive(Serialize, JsonSchema)]
struct Limitation {
    reason_code: &'static str,
    note: &'static str,
}

fn award_limitations(references: usize) -> Vec<Limitation> {
    let mut limitations = Vec::new();
    if references < 5 {
        limitations.push(Limitation {
            reason_code: "R7",
            note: "Fewer than five distinct references. The cache is too sparse for broad conclusions.",
        });
    }
    limitations.push(Limitation {
        reason_code: "R8",
        note: "Probid does not store beneficial ownership fields. This says nothing about a supplier's disclosure compliance.",
    });
    limitations
}

impl AnalysisInput {
    pub fn validate(&self) -> Result<(), String> {
        validate_scope(&self.agency, self.year)?;
        if !(2..=100).contains(&self.repeat_min_count) {
            return Err("repeat_min_count must be between 2 and 100.".into());
        }
        if !(1..=90).contains(&self.split_gap_days) {
            return Err("split_gap_days must be between 1 and 90.".into());
        }
        if !(1..=1_000_000_000).contains(&self.split_benchmark_php) {
            return Err("split_benchmark_php must be between 1 and 1000000000.".into());
        }
        Ok(())
    }
}

#[derive(Serialize, JsonSchema)]
pub struct Analysis {
    scope: AnalysisInput,
    rows_scanned: usize,
    distinct_references: usize,
    unnamed_supplier_rows: usize,
    split_candidates: usize,
    /// Named, single-award references with a positive award and approved budget.
    comparable_budget_count: usize,
    limitations: Vec<Limitation>,
    coverage_note: &'static str,
    findings: Vec<Finding>,
    more_findings: bool,
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "reason_code")]
enum Finding {
    /// Repeat supplier concentration by distinct reference, not spending.
    R1 {
        summary: String,
        supplier: String,
        #[schemars(with = "String")]
        reference_share_pct: Decimal,
        evidence: Evidence,
        confidence: &'static str,
        caveat: &'static str,
        follow_up: &'static str,
    },
    /// At least three distinct awards at 98.5%–100% of the recorded approved budget.
    R2 {
        summary: String,
        supplier: String,
        comparable_count: usize,
        #[schemars(with = "String")]
        average_utilization_pct: Decimal,
        #[schemars(with = "String")]
        min_utilization_pct: Decimal,
        #[schemars(with = "String")]
        max_utilization_pct: Decimal,
        evidence: Evidence,
        confidence: &'static str,
        caveat: &'static str,
        follow_up: &'static str,
    },
    /// Similar, closely dated awards in a screening band. This does not establish intent.
    R3 {
        summary: String,
        first_date: String,
        last_date: String,
        #[schemars(with = "String")]
        min_amount_php_inclusive: Decimal,
        max_amount_php_exclusive: u32,
        evidence: Evidence,
        confidence: &'static str,
        caveat: &'static str,
        follow_up: &'static str,
    },
}

#[derive(Serialize, JsonSchema)]
struct Evidence {
    reference_count: usize,
    positive_amount_count: usize,
    #[schemars(with = "Option<String>")]
    positive_amount_total_php: Option<Decimal>,
    /// Up to five original cached award rows, including URLs and scrape timestamps.
    sample: Vec<Award>,
}

fn evidence(rows: &[&Award]) -> Evidence {
    let amounts: Vec<_> = rows
        .iter()
        .filter_map(|a| a.award_amount.as_ref())
        .filter(|amount| **amount > Decimal::from(0))
        .collect();
    Evidence {
        reference_count: rows.len(),
        positive_amount_count: amounts.len(),
        positive_amount_total_php: (!amounts.is_empty()).then(|| amounts.into_iter().sum()),
        sample: rows.iter().take(SAMPLE_SIZE).map(|row| (*row).clone()).collect(),
    }
}

struct NearBudget<'a> {
    comparable: usize,
    hits: Vec<&'a Award>,
    utilization: Vec<Decimal>,
}

impl<'a> NearBudget<'a> {
    fn for_supplier(rows: &[&'a Award], references: &BTreeMap<&str, usize>) -> Self {
        let mut group = Self {
            comparable: 0,
            hits: Vec::new(),
            utilization: Vec::new(),
        };
        for &row in rows {
            // A notice-wide budget need not correspond to any one supplier's lot.
            if references.get(row.ref_no.as_str()) != Some(&1) {
                continue;
            }
            let (Some(amount), Some(abc)) = (&row.award_amount, &row.approved_budget) else {
                continue;
            };
            if amount <= &Decimal::from(0) || abc <= &Decimal::from(0) {
                continue;
            }
            group.comparable += 1;
            // Compare before rounding percentages for display.
            if amount <= abc && amount * Decimal::from(1000) >= abc * Decimal::from(985) {
                group.hits.push(row);
                group.utilization.push(amount * Decimal::from(100) / abc);
            }
        }
        group
    }

    fn finding(self, confidence: &'static str) -> Finding {
        let supplier = self.hits[0].supplier.trim();
        let count = self.hits.len();
        let avg = self.utilization.iter().sum::<Decimal>() / Decimal::from(count);
        Finding::R2 {
            summary: format!(
                "{supplier} has {count} of {} comparable awards at 98.5–100% of the approved budget.",
                self.comparable
            ),
            supplier: supplier.to_owned(),
            comparable_count: self.comparable,
            average_utilization_pct: avg.round(2),
            min_utilization_pct: self.utilization.iter().min().unwrap().round(2),
            max_utilization_pct: self.utilization.iter().max().unwrap().round(2),
            evidence: evidence(&self.hits),
            confidence,
            caveat: "Accurate cost estimates and competitive bids can both produce awards near the budget.",
            follow_up: "Check that each budget covers the awarded scope and compare specifications, bidder counts and bid prices.",
        }
    }
}

pub async fn load(input: &AnalysisInput) -> laravel::Result<Vec<Award>> {
    let mut query = db::table("awards").filter(col("agency").eq(&input.agency));
    if let Some(year) = input.year {
        query = query.filter(col("award_date").starts_with(format!("{year}-")));
    }
    query
        .order_by("award_date")
        .order_by("ref_no")
        .order_by("supplier")
        .limit((MAX_ROWS + 1) as u64)
        .get()
        .await
}

pub fn analyze(scope: AnalysisInput, rows: &[Award]) -> Result<Analysis, String> {
    // Never calculate shares over a silently truncated denominator.
    if rows.len() > MAX_ROWS {
        return Err(format!(
            "More than {MAX_ROWS} award rows match. Narrow the scope by year; no analysis was performed."
        ));
    }
    let mut references: BTreeMap<&str, usize> = BTreeMap::new();
    for row in rows.iter().filter(|a| !a.ref_no.trim().is_empty()) {
        *references.entry(row.ref_no.as_str()).or_insert(0) += 1;
    }
    let count = references.len();
    let confidence = if count < 5 { "low" } else { "medium" };
    let mut suppliers: BTreeMap<String, Vec<&Award>> = BTreeMap::new();
    let mut clusters = Vec::new();
    let mut split_candidates = 0;
    let lower = Decimal::from(scope.split_benchmark_php) * Decimal::from(7) / Decimal::from(10);
    let upper = Decimal::from(scope.split_benchmark_php);
    for row in rows {
        let Some(&multiplicity) = references.get(row.ref_no.as_str()) else {
            continue;
        };
        let supplier = row.supplier.trim();
        if !supplier.is_empty() {
            suppliers.entry(supplier.to_lowercase()).or_default().push(row);
        }
        // Multiple awardees on one tender are not separate procurement decisions.
        if multiplicity != 1 || !row.award_amount.as_ref().is_some_and(|v| v >= &lower && v < &upper) {
            continue;
        }
        let Some(date) = row
            .award_date
            .as_deref()
            .and_then(|s| s.parse::<Date>().ok())
            .filter(|d| Some(d.to_string()) == row.award_date)
        else {
            continue;
        };
        let tokens: BTreeSet<_> = row.project_title.split_whitespace().map(str::to_lowercase).collect();
        if !tokens.is_empty() {
            split_candidates += 1;
            cluster(&mut clusters, row, tokens, date, scope.split_gap_days);
        }
    }

    let mut repeats = Vec::new();
    let mut near_budget = Vec::new();
    let mut comparable_budget_count = 0;
    for mut awards in suppliers.into_values() {
        let group = NearBudget::for_supplier(&awards, &references);
        comparable_budget_count += group.comparable;
        if group.hits.len() >= 3 {
            near_budget.push(group);
        }
        // Case/spacing variants of the same supplier on one reference count only once.
        let mut seen = BTreeSet::new();
        awards.retain(|row| seen.insert(&row.ref_no));
        if awards.len() >= scope.repeat_min_count {
            repeats.push(awards);
        }
    }
    repeats.sort_by_key(|group| std::cmp::Reverse(group.len()));
    clusters.retain(|group| group.rows.len() >= 2);
    clusters.sort_by_key(|group| std::cmp::Reverse(group.rows.len()));
    near_budget.sort_by_key(|group| std::cmp::Reverse(group.hits.len()));
    let more_findings = [repeats.len(), near_budget.len(), clusters.len()]
        .into_iter()
        .any(|n| n > MAX_PER_RULE);
    let mut findings = Vec::new();
    for awards in repeats.into_iter().take(MAX_PER_RULE) {
        let supplier = awards[0].supplier.trim();
        findings.push(Finding::R1 {
            summary: format!("{supplier} appears on {} of {count} distinct cached references (repeat minimum: {}).", awards.len(), scope.repeat_min_count),
            supplier: supplier.to_owned(),
            reference_share_pct: (Decimal::from(awards.len() * 100) / Decimal::from(count)).round(2),
            evidence: evidence(&awards),
            confidence,
            caveat: "Specialized suppliers may win repeatedly. Similar names may not be the same entity; multiple suppliers can share a reference.",
            follow_up: "Verify supplier identity, market depth and competing bids for the sampled references.",
        });
    }
    findings.extend(
        near_budget
            .into_iter()
            .take(MAX_PER_RULE)
            .map(|group| group.finding(confidence)),
    );
    for group in clusters.into_iter().take(MAX_PER_RULE) {
        findings.push(Finding::R3 {
            summary: format!("Possible splitting: {} awards in the screening band, at most {} days apart consecutively, with at least 50% title-token overlap against the first award (smaller token set as denominator).", group.rows.len(), scope.split_gap_days),
            first_date: group.first.to_string(),
            last_date: group.last.to_string(),
            min_amount_php_inclusive: lower.clone(),
            max_amount_php_exclusive: scope.split_benchmark_php,
            evidence: evidence(&group.rows),
            confidence,
            caveat: "Similar titles can reflect recurring needs or legitimate lots. Award amounts do not establish the applicable limit or intent to evade it.",
            follow_up: "Check the APP, PPMP, budgets, mode, delivery sites and permissible lots or phases under RA 12009 IRR §39.",
        });
    }
    Ok(Analysis {
        scope,
        rows_scanned: rows.len(),
        distinct_references: count,
        unnamed_supplier_rows: rows.iter().filter(|a| a.supplier.trim().is_empty()).count(),
        split_candidates,
        comparable_budget_count,
        limitations: award_limitations(count),
        coverage_note: match count {
            0 => "No usable references in this cache scope. Check the exact agency name and date coverage.",
            1..=4 => "Sparse cache: fewer than five references. Shares are unstable and patterns are low-confidence.",
            _ => {
                "Cache coverage may be incomplete. Confidence describes the observed pattern, not wrongdoing. No findings does not rule out risks."
            }
        },
        findings,
        more_findings,
    })
}

struct Cluster<'a> {
    anchor: BTreeSet<String>,
    first: Date,
    last: Date,
    rows: Vec<&'a Award>,
}

// Compare each title to the first title of each active cluster, not to an expanding union.
// As in the retired detector, the denominator is the smaller unique-token count.
fn cluster<'a>(groups: &mut Vec<Cluster<'a>>, row: &'a Award, tokens: BTreeSet<String>, date: Date, gap: i32) {
    let mut best = None;
    let mut best_fraction = (0, 1);
    for group in groups.iter_mut() {
        if (date - group.last).get_days() > gap {
            continue;
        }
        let common = tokens.intersection(&group.anchor).count();
        let smaller = tokens.len().min(group.anchor.len());
        if 2 * common >= smaller && common * best_fraction.1 > best_fraction.0 * smaller {
            best = Some(group);
            best_fraction = (common, smaller);
        }
    }
    if let Some(group) = best {
        group.last = date;
        group.rows.push(row);
    } else {
        groups.push(Cluster {
            anchor: tokens,
            first: date,
            last: date,
            rows: vec![row],
        });
    }
}
