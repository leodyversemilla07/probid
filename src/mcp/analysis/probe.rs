use std::collections::{BTreeMap, BTreeSet};

use laravel::db;
use laravel::numeric::Decimal;
use laravel::time::civil::Date;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::models::Award;

use super::{Limitation, MAX_ROWS, SAMPLE_SIZE};

const MAX_QUERY_CHARS: usize = 100;
const MAX_FINDINGS: usize = 100;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum ConfidenceLevel {
    Low,
    Medium,
    High,
}

impl ConfidenceLevel {
    fn rank(self) -> u8 {
        match self {
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 3,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProbeInput {
    /// Optional literal case-insensitive substring across notice titles, categories,
    /// descriptions, references and award titles, suppliers and references.
    #[schemars(length(min = 1, max = 100))]
    pub query: Option<String>,
    /// Optional literal case-insensitive substring of a procuring agency name.
    #[schemars(length(min = 1, max = 100))]
    pub agency: Option<String>,
    /// Minimum confidence level to return (default low).
    pub min_confidence: Option<ConfidenceLevel>,
    /// Maximum findings to return after sorting and confidence filtering (default 5).
    #[schemars(range(min = 1, max = 100))]
    pub max_findings: Option<u32>,
    /// Minimum distinct references for a repeat supplier (default 3).
    #[schemars(range(min = 2, max = 100))]
    pub repeat_min_count: Option<usize>,
    /// Maximum days between consecutive awards in a split-title cluster (default 30).
    #[schemars(range(min = 1, max = 90))]
    pub split_gap_days: Option<i32>,
    /// Screening benchmark in whole pesos, not a determination of any applicable legal threshold (default 2000000).
    #[schemars(range(min = 1, max = 1_000_000_000))]
    pub split_benchmark_php: Option<u32>,
}

#[derive(Serialize, JsonSchema)]
pub struct ProbeScope {
    query: Option<String>,
    agency: Option<String>,
    min_confidence: ConfidenceLevel,
    max_findings: usize,
    repeat_min_count: usize,
    split_gap_days: i32,
    split_benchmark_php: u32,
}

impl ProbeInput {
    pub fn resolve(self) -> Result<ProbeScope, String> {
        let query = clean_optional("query", self.query)?;
        let agency = clean_optional("agency", self.agency)?;
        let min_confidence = self.min_confidence.unwrap_or(ConfidenceLevel::Low);
        let max_findings = self.max_findings.unwrap_or(5) as usize;
        if !(1..=MAX_FINDINGS).contains(&max_findings) {
            return Err(format!("max_findings must be between 1 and {MAX_FINDINGS}."));
        }
        let repeat_min_count = self.repeat_min_count.unwrap_or(3);
        if !(2..=100).contains(&repeat_min_count) {
            return Err("repeat_min_count must be between 2 and 100.".into());
        }
        let split_gap_days = self.split_gap_days.unwrap_or(30);
        if !(1..=90).contains(&split_gap_days) {
            return Err("split_gap_days must be between 1 and 90.".into());
        }
        let split_benchmark_php = self.split_benchmark_php.unwrap_or(2_000_000);
        if !(1..=1_000_000_000).contains(&split_benchmark_php) {
            return Err("split_benchmark_php must be between 1 and 1000000000.".into());
        }
        Ok(ProbeScope {
            query,
            agency,
            min_confidence,
            max_findings,
            repeat_min_count,
            split_gap_days,
            split_benchmark_php,
        })
    }
}

fn clean_optional(label: &str, value: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim();
    if value.is_empty() || value.chars().count() > MAX_QUERY_CHARS || value.contains(char::is_control) {
        return Err(format!(
            "{label} must contain 1-{MAX_QUERY_CHARS} printable characters, or be omitted."
        ));
    }
    Ok(Some(value.to_owned()))
}

#[derive(Serialize, JsonSchema)]
pub struct ProbeReport {
    scope: ProbeScope,
    summary: ProbeSummary,
    /// Counts by reason code for returned findings only.
    risk_map: BTreeMap<String, usize>,
    findings: Vec<ProbeFinding>,
    limitations: Vec<Limitation>,
    /// True when confidence-filtered findings were omitted by max_findings.
    more_findings: bool,
    caveat: &'static str,
}

#[derive(Serialize, JsonSchema)]
struct ProbeSummary {
    records_scanned: usize,
    notice_count: usize,
    award_count: usize,
    distinct_award_references: usize,
    agencies_touched: usize,
    /// Award rows with a non-null amount, including legacy zero placeholders.
    amounts_recorded: usize,
    /// Sum of non-null recorded award amounts in PHP, not payments or proven loss.
    #[schemars(with = "Option<String>")]
    total_known_value_php: Option<Decimal>,
    /// Number of findings returned after confidence filtering and max_findings.
    finding_count: usize,
    data_quality_status: &'static str,
    data_quality_note: &'static str,
}

#[derive(Serialize, JsonSchema)]
struct ProbeFinding {
    reason_code: &'static str,
    title: &'static str,
    severity: &'static str,
    confidence: ConfidenceLevel,
    summary: String,
    evidence: ProbeEvidence,
    caveat: &'static str,
    /// Up to five sampled references supporting the finding.
    refs: Vec<String>,
    follow_up: Vec<String>,
}

impl ProbeFinding {
    fn sort_key(&self) -> (u8, u8) {
        let severity = match self.severity {
            "high" => 3,
            "medium" => 2,
            _ => 1,
        };
        (severity, self.confidence.rank())
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
enum ProbeEvidence {
    Repeat {
        supplier: String,
        distinct_references: usize,
        /// All cached rows for this supplier, including spelling variants and duplicates on a reference.
        row_count: usize,
        agency_count: usize,
        #[schemars(with = "String")]
        reference_share_pct: Decimal,
        #[schemars(with = "Option<String>")]
        total_value_php: Option<Decimal>,
        positive_amount_count: usize,
        #[schemars(with = "Option<String>")]
        positive_amount_total_php: Option<Decimal>,
        sample: Vec<Award>,
    },
    NearBudget {
        agency: String,
        supplier: String,
        hit_count: usize,
        comparable_count: usize,
        #[schemars(with = "String")]
        average_utilization_pct: Decimal,
        #[schemars(with = "String")]
        min_utilization_pct: Decimal,
        #[schemars(with = "String")]
        max_utilization_pct: Decimal,
        positive_amount_count: usize,
        #[schemars(with = "Option<String>")]
        positive_amount_total_php: Option<Decimal>,
        sample: Vec<Award>,
    },
    Split {
        agency: String,
        first_date: String,
        last_date: String,
        #[schemars(with = "String")]
        min_amount_php_inclusive: Decimal,
        max_amount_php_exclusive: u32,
        reference_count: usize,
        positive_amount_count: usize,
        #[schemars(with = "Option<String>")]
        positive_amount_total_php: Option<Decimal>,
        sample: Vec<Award>,
    },
    Mode {
        procurement_mode: String,
        mode_count: usize,
        known_mode_count: usize,
        #[schemars(with = "String")]
        share_pct: Decimal,
        sample: Vec<ProbeNotice>,
    },
    Spread {
        category: String,
        sample_count: usize,
        #[schemars(with = "String")]
        spread_pct: Decimal,
        lowest: Box<ProbeNotice>,
        highest: Box<ProbeNotice>,
    },
    Dependence {
        supplier: String,
        agency: String,
        distinct_references: usize,
        /// All cached rows for this supplier, including spelling variants and duplicates on a reference.
        row_count: usize,
        #[schemars(with = "Option<String>")]
        total_value_php: Option<Decimal>,
        positive_amount_count: usize,
        #[schemars(with = "Option<String>")]
        positive_amount_total_php: Option<Decimal>,
        sample: Vec<Award>,
    },
}

#[derive(Clone, Debug, db::FromRow, Serialize, JsonSchema)]
pub struct ProbeNotice {
    ref_no: String,
    title: String,
    agency: String,
    notice_type: Option<String>,
    category: Option<String>,
    posted_date: Option<String>,
    #[schemars(with = "Option<String>")]
    approved_budget: Option<Decimal>,
    url: Option<String>,
    scraped_at: String,
}

#[derive(Default)]
struct SupplierBucket {
    supplier: String,
    row_count: usize,
    references: BTreeSet<String>,
    agencies: BTreeSet<String>,
    agency_names: BTreeMap<String, String>,
    missing_agency_rows: usize,
    sample: Vec<Award>,
    total_value_php: Option<Decimal>,
    positive_amount_count: usize,
    positive_amount_total_php: Option<Decimal>,
}

struct NearGroup {
    agency: String,
    supplier: String,
    comparable_count: usize,
    hits: Vec<Award>,
    hit_count: usize,
    utilization_sum: Decimal,
    min_utilization: Decimal,
    max_utilization: Decimal,
    positive_amount_total: Decimal,
}

struct Cluster {
    anchor: BTreeSet<String>,
    first: Date,
    last: Date,
    count: usize,
    positive_amount_total: Decimal,
    sample: Vec<Award>,
}

struct SplitCandidate {
    agency: String,
    first: Date,
    last: Date,
    count: usize,
    positive_amount_total: Decimal,
    sample: Vec<Award>,
}

struct ModeBucket {
    display: String,
    count: usize,
    sample: Vec<ProbeNotice>,
}

struct CategoryBucket {
    display: String,
    count: usize,
    min: Option<(Decimal, ProbeNotice)>,
    max: Option<(Decimal, ProbeNotice)>,
}

struct SpreadCandidate {
    category: String,
    sample_count: usize,
    spread: Decimal,
    lowest: ProbeNotice,
    highest: ProbeNotice,
}

fn known(value: Option<&str>) -> Option<&str> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("unknown"))
}

fn award_refs(sample: &[Award]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    sample
        .iter()
        .filter(|award| !award.ref_no.trim().is_empty() && seen.insert(award.ref_no.clone()))
        .map(|award| award.ref_no.clone())
        .collect()
}

fn notice_refs(sample: &[ProbeNotice]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    sample
        .iter()
        .filter(|notice| !notice.ref_no.trim().is_empty() && seen.insert(notice.ref_no.clone()))
        .map(|notice| notice.ref_no.clone())
        .collect()
}

pub async fn load(scope: &ProbeScope) -> laravel::Result<(Vec<Award>, Vec<ProbeNotice>)> {
    let query = scope.query.as_deref().unwrap_or_default();
    let agency = scope.agency.as_deref().unwrap_or_default();
    let row_limit = (MAX_ROWS + 1) as i64;

    let awards = db::query!(
        "SELECT ref_no, project_title, agency, supplier, award_amount, award_date,
                approved_budget, bid_type, url, scraped_at
         FROM awards
         WHERE ({query} = ''
                OR instr(lower(coalesce(project_title, '')), lower({query})) > 0
                OR instr(lower(coalesce(supplier, '')), lower({query})) > 0
                OR instr(lower(coalesce(ref_no, '')), lower({query})) > 0)
           AND ({agency} = '' OR instr(lower(coalesce(agency, '')), lower({agency})) > 0)
         ORDER BY lower(trim(coalesce(agency, ''))), coalesce(award_date, ''), ref_no, supplier
         LIMIT {row_limit}"
    )
    .select_as::<Award>()
    .await?;

    let notices = db::query!(
        "SELECT ref_no, title, agency, notice_type, category, posted_date,
                approved_budget, url, scraped_at
         FROM notices
         WHERE ({query} = ''
                OR instr(lower(coalesce(title, '')), lower({query})) > 0
                OR instr(lower(coalesce(category, '')), lower({query})) > 0
                OR instr(lower(coalesce(description, '')), lower({query})) > 0
                OR instr(lower(coalesce(ref_no, '')), lower({query})) > 0)
           AND ({agency} = '' OR instr(lower(coalesce(agency, '')), lower({agency})) > 0)
         ORDER BY ref_no
         LIMIT {row_limit}"
    )
    .select_as::<ProbeNotice>()
    .await?;

    Ok((awards, notices))
}

pub fn analyze(scope: ProbeScope, awards: &[Award], notices: &[ProbeNotice]) -> Result<ProbeReport, String> {
    // Never calculate shares or budgets over a silently truncated scope.
    if awards.len() > MAX_ROWS {
        return Err(format!(
            "More than {MAX_ROWS} award rows match. Narrow by query or agency; no analysis was performed."
        ));
    }
    if notices.len() > MAX_ROWS {
        return Err(format!(
            "More than {MAX_ROWS} notice rows match. Narrow by query or agency; no analysis was performed."
        ));
    }

    let mut agencies_touched = BTreeSet::new();
    let mut reference_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut total_value = None;
    let mut amounts_recorded = 0;
    let mut suppliers: BTreeMap<String, SupplierBucket> = BTreeMap::new();

    for award in awards {
        if let Some(agency) = known(Some(&award.agency)) {
            agencies_touched.insert(agency.to_lowercase());
        }
        if !award.ref_no.trim().is_empty() {
            *reference_counts.entry(award.ref_no.clone()).or_insert(0) += 1;
        }
        if let Some(amount) = &award.award_amount {
            amounts_recorded += 1;
            *total_value.get_or_insert_with(|| Decimal::from(0)) += amount;
        }
        let Some(supplier) = known(Some(&award.supplier)) else {
            continue;
        };
        let key = supplier.to_lowercase();
        let bucket = suppliers.entry(key).or_insert_with(|| SupplierBucket {
            supplier: supplier.to_owned(),
            ..SupplierBucket::default()
        });
        bucket.row_count += 1;
        match known(Some(&award.agency)) {
            Some(agency) => {
                let key = agency.to_lowercase();
                bucket.agencies.insert(key.clone());
                bucket.agency_names.entry(key).or_insert_with(|| agency.to_owned());
            }
            None => bucket.missing_agency_rows += 1,
        }
        if let Some(amount) = &award.award_amount {
            *bucket.total_value_php.get_or_insert_with(|| Decimal::from(0)) += amount;
            if amount > &Decimal::from(0) {
                bucket.positive_amount_count += 1;
                *bucket.positive_amount_total_php.get_or_insert_with(|| Decimal::from(0)) += amount;
            }
        }
        if award.ref_no.trim().is_empty() || !bucket.references.insert(award.ref_no.clone()) {
            continue;
        }
        if bucket.sample.len() < SAMPLE_SIZE {
            bucket.sample.push(award.clone());
        }
    }
    for notice in notices {
        if let Some(agency) = known(Some(&notice.agency)) {
            agencies_touched.insert(agency.to_lowercase());
        }
    }

    let distinct_references = reference_counts.len();
    let mut findings = Vec::new();

    build_repeat_findings(&scope, &suppliers, distinct_references, &mut findings);
    build_near_budget_findings(awards, &reference_counts, &mut findings);
    build_split_findings(&scope, awards, &reference_counts, &mut findings);
    build_mode_finding(notices, &mut findings);
    build_spread_findings(notices, &mut findings);
    build_dependence_findings(&suppliers, &mut findings);

    // Stable sorting preserves deterministic rule order for equal severity and confidence.
    findings.sort_by_key(|finding| std::cmp::Reverse(finding.sort_key()));
    let qualified: Vec<_> = findings
        .into_iter()
        .filter(|finding| finding.confidence.rank() >= scope.min_confidence.rank())
        .collect();
    let more_findings = qualified.len() > scope.max_findings;
    let findings: Vec<_> = qualified.into_iter().take(scope.max_findings).collect();
    let mut risk_map = BTreeMap::new();
    for finding in &findings {
        *risk_map.entry(finding.reason_code.to_owned()).or_insert(0) += 1;
    }

    let (data_quality_status, data_quality_note) = if awards.len() < 5 && notices.len() < 10 {
        (
            "constrained",
            "Very limited local data in both sources; findings are low-confidence for broad conclusions.",
        )
    } else if awards.len() < 15 || notices.len() < 25 {
        (
            "limited",
            "Limited data volume in one or both sources; use a narrower scope or a larger cache for stronger signal.",
        )
    } else {
        (
            "adequate",
            "Data volume is adequate for initial triage-level findings; it does not establish cache completeness.",
        )
    };

    let mut limitations = Vec::new();
    if awards.len() < 5 || notices.len() < 10 {
        limitations.push(Limitation {
            reason_code: "R7",
            note: "Sparse scoped data: fewer than five award rows or fewer than ten notice rows. Some checks may be unreliable or unavailable.",
        });
    }
    limitations.push(Limitation {
        reason_code: "R8",
        note: "Probid does not store beneficial ownership fields. This says nothing about a supplier's disclosure compliance.",
    });

    Ok(ProbeReport {
        scope,
        summary: ProbeSummary {
            records_scanned: awards.len() + notices.len(),
            notice_count: notices.len(),
            award_count: awards.len(),
            distinct_award_references: distinct_references,
            agencies_touched: agencies_touched.len(),
            amounts_recorded,
            total_known_value_php: total_value,
            finding_count: findings.len(),
            data_quality_status,
            data_quality_note,
        },
        risk_map,
        findings,
        limitations,
        more_findings,
        caveat: "Screening indicators from the scoped local cache only; no live PhilGEPS data was fetched. Findings describe observed patterns, not wrongdoing. Check source URLs, scrape dates, coverage and alternative explanations before drawing conclusions.",
    })
}

fn build_repeat_findings(
    scope: &ProbeScope,
    suppliers: &BTreeMap<String, SupplierBucket>,
    distinct_references: usize,
    findings: &mut Vec<ProbeFinding>,
) {
    let mut buckets: Vec<&SupplierBucket> = suppliers
        .values()
        .filter(|bucket| bucket.references.len() >= scope.repeat_min_count)
        .collect();
    buckets.sort_by(|a, b| {
        b.references
            .len()
            .cmp(&a.references.len())
            .then_with(|| b.total_value_php.cmp(&a.total_value_php))
            .then_with(|| a.supplier.to_lowercase().cmp(&b.supplier.to_lowercase()))
    });
    for bucket in buckets {
        let count = bucket.references.len();
        let agency_count = bucket.agencies.len();
        let confidence = if count >= 6 && agency_count >= 2 {
            ConfidenceLevel::High
        } else {
            ConfidenceLevel::Medium
        };
        let severity = if count >= 8 { "high" } else { "medium" };
        let share = (Decimal::from(count * 100) / Decimal::from(distinct_references)).round(2);
        findings.push(ProbeFinding {
            reason_code: "R1",
            title: "Repeat supplier concentration",
            severity,
            confidence,
            summary: format!(
                "{} appears on {count} of {distinct_references} distinct scoped references across {agency_count} known agencies (repeat minimum: {}).",
                bucket.supplier, scope.repeat_min_count
            ),
            evidence: ProbeEvidence::Repeat {
                supplier: bucket.supplier.clone(),
                distinct_references: count,
                row_count: bucket.row_count,
                agency_count,
                reference_share_pct: share,
                total_value_php: bucket.total_value_php.clone(),
                positive_amount_count: bucket.positive_amount_count,
                positive_amount_total_php: bucket.positive_amount_total_php.clone(),
                sample: bucket.sample.clone(),
            },
            caveat: "Specialized suppliers may win repeatedly. Similar names may not be the same entity; multiple suppliers can share a reference, and duplicate rows can affect recorded totals.",
            refs: award_refs(&bucket.sample),
            follow_up: vec![
                "Verify supplier identity, market depth and competing bids for the sampled references.".to_owned(),
                "Use analyze_supplier and get_supplier_network with the exact supplier name where useful.".to_owned(),
            ],
        });
    }
}

fn build_near_budget_findings(
    awards: &[Award],
    reference_counts: &BTreeMap<String, usize>,
    findings: &mut Vec<ProbeFinding>,
) {
    let mut groups: BTreeMap<(String, String), NearGroup> = BTreeMap::new();
    for award in awards {
        // A notice-wide budget need not correspond to any one supplier's lot.
        if award.ref_no.trim().is_empty() || reference_counts.get(&award.ref_no) != Some(&1) {
            continue;
        }
        let Some(supplier) = known(Some(&award.supplier)) else {
            continue;
        };
        let Some(agency) = known(Some(&award.agency)) else {
            continue;
        };
        let (Some(amount), Some(budget)) = (&award.award_amount, &award.approved_budget) else {
            continue;
        };
        if amount <= &Decimal::from(0) || budget <= &Decimal::from(0) {
            continue;
        }
        let group = groups
            .entry((agency.to_lowercase(), supplier.to_lowercase()))
            .or_insert_with(|| NearGroup {
                agency: agency.to_owned(),
                supplier: supplier.to_owned(),
                comparable_count: 0,
                hits: Vec::new(),
                hit_count: 0,
                utilization_sum: Decimal::from(0),
                min_utilization: Decimal::from(100),
                max_utilization: Decimal::from(0),
                positive_amount_total: Decimal::from(0),
            });
        group.comparable_count += 1;
        // Compare before rounding percentages for display.
        if amount <= budget && amount * Decimal::from(1000) >= budget * Decimal::from(985) {
            let utilization = amount * Decimal::from(100) / budget;
            group.hit_count += 1;
            group.utilization_sum += &utilization;
            group.min_utilization = group.min_utilization.clone().min(utilization.clone());
            group.max_utilization = group.max_utilization.clone().max(utilization);
            group.positive_amount_total += amount;
            if group.hits.len() < SAMPLE_SIZE {
                group.hits.push(award.clone());
            }
        }
    }
    let mut groups: Vec<NearGroup> = groups.into_values().filter(|group| group.hit_count >= 3).collect();
    groups.sort_by(|a, b| {
        b.hit_count
            .cmp(&a.hit_count)
            .then_with(|| b.positive_amount_total.cmp(&a.positive_amount_total))
            .then_with(|| a.agency.to_lowercase().cmp(&b.agency.to_lowercase()))
            .then_with(|| a.supplier.to_lowercase().cmp(&b.supplier.to_lowercase()))
    });
    for group in groups {
        let average = group.utilization_sum / Decimal::from(group.hit_count);
        let confidence = if group.hit_count >= 5 && average >= Decimal::from(99) {
            ConfidenceLevel::High
        } else {
            ConfidenceLevel::Medium
        };
        findings.push(ProbeFinding {
            reason_code: "R2",
            title: "Near-ABC award pattern",
            severity: "medium",
            confidence,
            summary: format!(
                "{} in {} has {} of {} comparable single-award references at 98.5-100% of the approved budget.",
                group.supplier, group.agency, group.hit_count, group.comparable_count
            ),
            evidence: ProbeEvidence::NearBudget {
                agency: group.agency.clone(),
                supplier: group.supplier.clone(),
                hit_count: group.hit_count,
                comparable_count: group.comparable_count,
                average_utilization_pct: average.round(2),
                min_utilization_pct: group.min_utilization.round(2),
                max_utilization_pct: group.max_utilization.round(2),
                positive_amount_count: group.hit_count,
                positive_amount_total_php: Some(group.positive_amount_total),
                sample: group.hits.clone(),
            },
            caveat: "Accurate cost estimates and competitive bids can both produce awards near the budget.",
            refs: award_refs(&group.hits),
            follow_up: vec![
                "Check that each budget covers the awarded scope and compare specifications, bidder counts and bid prices.".to_owned(),
            ],
        });
    }
}

fn build_split_findings(
    scope: &ProbeScope,
    awards: &[Award],
    reference_counts: &BTreeMap<String, usize>,
    findings: &mut Vec<ProbeFinding>,
) {
    let lower = Decimal::from(scope.split_benchmark_php) * Decimal::from(7) / Decimal::from(10);
    let upper = Decimal::from(scope.split_benchmark_php);
    let mut current_key: Option<String> = None;
    let mut current_agency = String::new();
    let mut clusters: Vec<Cluster> = Vec::new();
    let mut candidates: Vec<SplitCandidate> = Vec::new();

    for award in awards {
        let Some(agency) = known(Some(&award.agency)) else {
            continue;
        };
        // Multiple awardees on one tender are not separate procurement decisions.
        if award.ref_no.trim().is_empty() || reference_counts.get(&award.ref_no) != Some(&1) {
            continue;
        }
        let Some(amount) = award
            .award_amount
            .as_ref()
            .filter(|value| *value >= &lower && *value < &upper)
        else {
            continue;
        };
        let Some(date) = award
            .award_date
            .as_deref()
            .and_then(|text| text.parse::<Date>().ok())
            .filter(|date| Some(date.to_string()) == award.award_date)
        else {
            continue;
        };
        let tokens: BTreeSet<String> = award.project_title.split_whitespace().map(str::to_lowercase).collect();
        if tokens.is_empty() {
            continue;
        }
        let key = agency.to_lowercase();
        if current_key.as_deref() != Some(key.as_str()) {
            finalize_split_clusters(&current_agency, &mut clusters, &mut candidates);
            current_key = Some(key);
            current_agency = agency.to_owned();
        }

        let mut best = None;
        let mut best_fraction = (0, 1);
        for (index, group) in clusters.iter().enumerate() {
            if (date - group.last).get_days() > scope.split_gap_days {
                continue;
            }
            let common = tokens.intersection(&group.anchor).count();
            let smaller = tokens.len().min(group.anchor.len());
            if smaller > 0 && 2 * common >= smaller && common * best_fraction.1 > best_fraction.0 * smaller {
                best = Some(index);
                best_fraction = (common, smaller);
            }
        }
        if let Some(index) = best {
            let group = &mut clusters[index];
            group.last = date;
            group.count += 1;
            group.positive_amount_total += amount;
            if group.sample.len() < SAMPLE_SIZE {
                group.sample.push(award.clone());
            }
        } else {
            clusters.push(Cluster {
                anchor: tokens,
                first: date,
                last: date,
                count: 1,
                positive_amount_total: amount.clone(),
                sample: vec![award.clone()],
            });
        }
    }
    finalize_split_clusters(&current_agency, &mut clusters, &mut candidates);
    candidates.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.agency.to_lowercase().cmp(&b.agency.to_lowercase()))
            .then_with(|| a.first.cmp(&b.first))
            .then_with(|| a.last.cmp(&b.last))
    });
    for candidate in candidates {
        findings.push(ProbeFinding {
            reason_code: "R3",
            title: "Possible contract splitting",
            severity: if candidate.count >= 3 { "high" } else { "medium" },
            confidence: ConfidenceLevel::Medium,
            summary: format!(
                "{} has {} similar single-award references in the screening band, at most {} days apart consecutively.",
                candidate.agency, candidate.count, scope.split_gap_days
            ),
            evidence: ProbeEvidence::Split {
                agency: candidate.agency,
                first_date: candidate.first.to_string(),
                last_date: candidate.last.to_string(),
                min_amount_php_inclusive: lower.clone(),
                max_amount_php_exclusive: scope.split_benchmark_php,
                reference_count: candidate.count,
                positive_amount_count: candidate.count,
                positive_amount_total_php: Some(candidate.positive_amount_total),
                sample: candidate.sample.clone(),
            },
            caveat: "Similar titles can reflect recurring needs or legitimate lots. Award amounts do not establish the applicable limit or intent to evade it.",
            refs: award_refs(&candidate.sample),
            follow_up: vec![
                "Check the APP, PPMP, budgets, mode, delivery sites and permissible lots or phases under RA 12009 IRR §39.".to_owned(),
                "Use analyze_awards and the review_contract_splitting prompt with the exact agency where useful.".to_owned(),
            ],
        });
    }
}

fn finalize_split_clusters(agency: &str, clusters: &mut Vec<Cluster>, candidates: &mut Vec<SplitCandidate>) {
    if agency.is_empty() {
        clusters.clear();
        return;
    }
    for group in clusters.drain(..).filter(|group| group.count >= 2) {
        candidates.push(SplitCandidate {
            agency: agency.to_owned(),
            first: group.first,
            last: group.last,
            count: group.count,
            positive_amount_total: group.positive_amount_total,
            sample: group.sample,
        });
    }
}

fn build_mode_finding(notices: &[ProbeNotice], findings: &mut Vec<ProbeFinding>) {
    let mut modes: BTreeMap<String, ModeBucket> = BTreeMap::new();
    for notice in notices.iter().filter(|notice| !notice.ref_no.trim().is_empty()) {
        // The legacy cache records procurement mode in notice_type.
        let Some(mode) = known(notice.notice_type.as_deref()) else {
            continue;
        };
        let bucket = modes.entry(mode.to_lowercase()).or_insert_with(|| ModeBucket {
            display: mode.to_owned(),
            count: 0,
            sample: Vec::new(),
        });
        bucket.count += 1;
        if bucket.sample.len() < SAMPLE_SIZE {
            bucket.sample.push(notice.clone());
        }
    }
    let known_mode_count: usize = modes.values().map(|bucket| bucket.count).sum();
    if known_mode_count < 10 {
        return;
    }
    let top = modes.into_values().max_by(|a, b| {
        a.count
            .cmp(&b.count)
            .then_with(|| b.display.to_lowercase().cmp(&a.display.to_lowercase()))
    });
    let Some(top) = top else {
        return;
    };
    if top.count < 8 || top.count * 100 < known_mode_count * 80 {
        return;
    }
    let share = (Decimal::from(top.count * 100) / Decimal::from(known_mode_count)).round(2);
    findings.push(ProbeFinding {
        reason_code: "R4",
        title: "Procurement mode outlier",
        severity: "medium",
        confidence: ConfidenceLevel::Medium,
        summary: format!(
            "{} accounts for {} of {known_mode_count} notices with a known mode (at least 80%).",
            top.display, top.count
        ),
        evidence: ProbeEvidence::Mode {
            procurement_mode: top.display.clone(),
            mode_count: top.count,
            known_mode_count,
            share_pct: share,
            sample: top.sample.clone(),
        },
        caveat: "A specialized purchasing program or selective cache coverage can concentrate modes.",
        refs: notice_refs(&top.sample),
        follow_up: vec![
            "Check the procurement plan and compare similar procurements, including notices missing a mode.".to_owned(),
        ],
    });
}

fn build_spread_findings(notices: &[ProbeNotice], findings: &mut Vec<ProbeFinding>) {
    let mut categories: BTreeMap<String, CategoryBucket> = BTreeMap::new();
    for notice in notices.iter().filter(|notice| !notice.ref_no.trim().is_empty()) {
        let Some(category) = known(notice.category.as_deref()) else {
            continue;
        };
        let Some(budget) = notice
            .approved_budget
            .as_ref()
            .filter(|budget| *budget > &Decimal::from(0))
        else {
            continue;
        };
        let bucket = categories
            .entry(category.to_lowercase())
            .or_insert_with(|| CategoryBucket {
                display: category.to_owned(),
                count: 0,
                min: None,
                max: None,
            });
        bucket.count += 1;
        let replace_min = bucket
            .min
            .as_ref()
            .is_none_or(|(current, source)| budget < current || (budget == current && notice.ref_no < source.ref_no));
        if replace_min {
            bucket.min = Some((budget.clone(), notice.clone()));
        }
        let replace_max = bucket
            .max
            .as_ref()
            .is_none_or(|(current, source)| budget > current || (budget == current && notice.ref_no > source.ref_no));
        if replace_max {
            bucket.max = Some((budget.clone(), notice.clone()));
        }
    }
    let mut spreads: Vec<SpreadCandidate> = Vec::new();
    for bucket in categories.into_values().filter(|bucket| bucket.count >= 2) {
        let (Some((min, lowest)), Some((max, highest))) = (bucket.min, bucket.max) else {
            continue;
        };
        if max >= min.clone() * Decimal::from(3) {
            let spread = (max - min.clone()) * Decimal::from(100) / min;
            spreads.push(SpreadCandidate {
                category: bucket.display,
                sample_count: bucket.count,
                spread,
                lowest,
                highest,
            });
        }
    }
    spreads.sort_by(|a, b| {
        b.spread
            .cmp(&a.spread)
            .then_with(|| a.category.to_lowercase().cmp(&b.category.to_lowercase()))
    });
    for candidate in spreads {
        let confidence = if candidate.sample_count < 5 {
            ConfidenceLevel::Low
        } else {
            ConfidenceLevel::Medium
        };
        let mut refs = vec![candidate.lowest.ref_no.clone()];
        if candidate.highest.ref_no != candidate.lowest.ref_no {
            refs.push(candidate.highest.ref_no.clone());
        }
        findings.push(ProbeFinding {
            reason_code: "R5",
            title: "Abnormal budget spread",
            severity: "medium",
            confidence,
            summary: format!(
                "The highest {} budget is at least three times the lowest across {} notices.",
                candidate.category, candidate.sample_count
            ),
            evidence: ProbeEvidence::Spread {
                category: candidate.category,
                sample_count: candidate.sample_count,
                spread_pct: candidate.spread.round(2),
                lowest: Box::new(candidate.lowest),
                highest: Box::new(candidate.highest),
            },
            caveat: "These are whole-project budgets, not unit prices. Different quantities or specifications can explain the spread.",
            refs,
            follow_up: vec![
                "Compare line items, quantities, specifications and delivery terms before drawing pricing conclusions.".to_owned(),
                "Use compare_category_budgets to inspect all cached categories with the same caveat.".to_owned(),
            ],
        });
    }
}

fn build_dependence_findings(suppliers: &BTreeMap<String, SupplierBucket>, findings: &mut Vec<ProbeFinding>) {
    let mut buckets: Vec<&SupplierBucket> = suppliers
        .values()
        .filter(|bucket| bucket.references.len() >= 3 && bucket.missing_agency_rows == 0 && bucket.agencies.len() == 1)
        .collect();
    buckets.sort_by(|a, b| {
        b.total_value_php
            .cmp(&a.total_value_php)
            .then_with(|| b.references.len().cmp(&a.references.len()))
            .then_with(|| a.supplier.to_lowercase().cmp(&b.supplier.to_lowercase()))
    });
    for bucket in buckets {
        let Some(agency) = bucket.agency_names.values().next().cloned() else {
            continue;
        };
        let count = bucket.references.len();
        findings.push(ProbeFinding {
            reason_code: "R6",
            title: "Single-agency dependence",
            severity: "low",
            confidence: ConfidenceLevel::Low,
            summary: format!("All {count} distinct scoped references for {} are from {agency}.", bucket.supplier),
            evidence: ProbeEvidence::Dependence {
                supplier: bucket.supplier.clone(),
                agency,
                distinct_references: count,
                row_count: bucket.row_count,
                total_value_php: bucket.total_value_php.clone(),
                positive_amount_count: bucket.positive_amount_count,
                positive_amount_total_php: bucket.positive_amount_total_php.clone(),
                sample: bucket.sample.clone(),
            },
            caveat: "A partial cache, name variants or a niche market can explain this. This is not a measure of revenue dependence.",
            refs: award_refs(&bucket.sample),
            follow_up: vec![
                "Verify supplier identity and review awards from other procuring entities and years.".to_owned(),
                "Use get_supplier_network and analyze_supplier with the exact supplier name where useful.".to_owned(),
            ],
        });
    }
}
