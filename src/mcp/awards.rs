use laravel::db::{self, col};
use laravel::numeric::Decimal;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::models::Award;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AwardSearch {
    pub agency: Option<String>,
    pub supplier: Option<String>,
    /// Maximum awards to return (default 20).
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileLookup {
    /// Literal substring of the name. Similar names may match multiple entities.
    pub name: String,
    /// Maximum recent awards, not a cap on statistics (default 20).
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u64>,
}

#[derive(Serialize, JsonSchema)]
pub struct AwardResults {
    awards: Vec<Award>,
    has_more: bool,
}

#[derive(Serialize, JsonSchema, db::FromRow)]
struct Totals {
    total_awards: u64,
    agency_count: u64,
    supplier_count: u64,
    /// Number of rows with a non-null amount, including legacy zero placeholders.
    amounts_recorded: u64,
    /// Sum of recorded award amounts in PHP, not evidence of actual disbursement.
    #[schemars(with = "Option<String>")]
    total_value: Option<Decimal>,
}

#[derive(Serialize, JsonSchema, db::FromRow)]
struct SupplierTotal {
    supplier: String,
    total_awards: u64,
    #[schemars(with = "Option<String>")]
    total_value: Option<Decimal>,
}

#[derive(Serialize, JsonSchema)]
pub struct AgencyProfile {
    stats: Totals,
    top_suppliers: Vec<SupplierTotal>,
    awards: Vec<Award>,
}

#[derive(Serialize, JsonSchema)]
pub struct SupplierProfile {
    stats: Totals,
    /// Up to 100 distinct agency names in alphabetical order.
    agencies: Vec<String>,
    awards: Vec<Award>,
}

async fn recent(query: db::Builder, limit: u64) -> laravel::Result<Vec<Award>> {
    query
        .order_by(col("award_date").desc())
        .order_by("ref_no")
        .order_by("supplier")
        .limit(limit)
        .get()
        .await
}

pub async fn search(input: AwardSearch, limit: u64) -> laravel::Result<AwardResults> {
    let query = db::table("awards")
        .filter(col("agency").contains_if_some(input.agency.as_deref().map(str::trim)))
        .filter(col("supplier").contains_if_some(input.supplier.as_deref().map(str::trim)));
    let mut awards = recent(query, limit + 1).await?;
    let has_more = awards.len() > limit as usize;
    awards.truncate(limit as usize);
    Ok(AwardResults { awards, has_more })
}

async fn totals(query: &db::Builder) -> laravel::Result<Totals> {
    query
        .clone()
        .select((
            col("*").count().alias("total_awards"),
            col("agency").count_distinct().alias("agency_count"),
            col("supplier").count_distinct().alias("supplier_count"),
            col("award_amount").count().alias("amounts_recorded"),
            col("award_amount").sum().alias("total_value"),
        ))
        .first_or_fail()
        .await
}

pub async fn agency(name: &str, limit: u64) -> laravel::Result<AgencyProfile> {
    let query = db::table("awards").filter(col("agency").contains(name));
    let stats = totals(&query).await?;
    let top_suppliers = query
        .clone()
        .select((
            "supplier",
            col("*").count().alias("total_awards"),
            col("award_amount").sum().alias("total_value"),
        ))
        .group_by(["supplier"])
        .order_by(col("total_value").desc())
        .order_by("supplier")
        .limit(10)
        .get()
        .await?;
    Ok(AgencyProfile {
        stats,
        top_suppliers,
        awards: recent(query, limit).await?,
    })
}

pub async fn supplier(name: &str, limit: u64) -> laravel::Result<SupplierProfile> {
    let query = db::table("awards").filter(col("supplier").contains(name));
    let stats = totals(&query).await?;
    let agencies = query
        .clone()
        .select(["agency"])
        .distinct()
        .order_by("agency")
        .limit(100)
        .get()
        .await?;
    Ok(SupplierProfile {
        stats,
        agencies,
        awards: recent(query, limit).await?,
    })
}
