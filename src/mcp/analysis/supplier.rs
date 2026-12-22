use std::collections::BTreeSet;

use laravel::db;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::{Award, Evidence, Limitation, MAX_ROWS, award_limitations, evidence};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SupplierInput {
    /// Exact supplier name, not a substring. All cached agencies and years are considered.
    pub supplier: String,
}

#[derive(Serialize, JsonSchema)]
pub struct SupplierAnalysis {
    supplier: String,
    rows_scanned: usize,
    distinct_references: usize,
    known_agencies: usize,
    missing_agency_rows: usize,
    limitations: Vec<Limitation>,
    findings: Vec<SupplierFinding>,
}

#[derive(Serialize, JsonSchema)]
struct SupplierFinding {
    reason_code: &'static str,
    summary: String,
    agency: String,
    evidence: Evidence,
    confidence: &'static str,
    caveat: &'static str,
    follow_up: &'static str,
}

pub async fn load(name: &str) -> laravel::Result<Vec<Award>> {
    // An agency filter here would make every supplier appear dependent on that agency.
    db::table("awards")
        .filter(db::raw!("lower(trim(supplier)) = lower(trim({name}))"))
        .order_by("award_date")
        .order_by("ref_no")
        .order_by("supplier")
        .limit((MAX_ROWS + 1) as u64)
        .get()
        .await
}

pub fn analyze(name: &str, rows: &[Award]) -> Result<SupplierAnalysis, String> {
    if rows.len() > MAX_ROWS {
        return Err(format!(
            "More than {MAX_ROWS} awards for this supplier. Cannot assess single-agency exposure on a partial sample."
        ));
    }
    let mut agencies = BTreeSet::new();
    let mut missing = 0;
    let mut references = BTreeSet::new();
    let mut distinct = Vec::new();
    for row in rows {
        let agency = row.agency.trim();
        if agency.is_empty() || agency.eq_ignore_ascii_case("unknown") {
            missing += 1;
        } else {
            agencies.insert(agency);
        }
        if !row.ref_no.trim().is_empty() && references.insert(&row.ref_no) {
            distinct.push(row);
        }
    }
    let mut findings = Vec::new();
    if distinct.len() >= 3 && missing == 0 && agencies.len() == 1 {
        let agency = agencies.first().unwrap();
        findings.push(SupplierFinding {
            reason_code: "R6",
            summary: format!("All {} distinct cached references for {name} are from {agency}.", distinct.len()),
            agency: agency.to_string(),
            evidence: evidence(&distinct),
            confidence: "low",
            caveat: "A partial cache, name variants or a niche market can explain this. This is not a measure of revenue dependence.",
            follow_up: "Verify supplier identity and review awards from other procuring entities and years.",
        });
    }
    Ok(SupplierAnalysis {
        supplier: name.to_owned(),
        rows_scanned: rows.len(),
        distinct_references: distinct.len(),
        known_agencies: agencies.len(),
        missing_agency_rows: missing,
        limitations: award_limitations(distinct.len()),
        findings,
    })
}
