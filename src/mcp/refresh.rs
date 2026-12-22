use laravel::db::{self, col, values};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::config::Refresh;
use crate::models::Award;
use crate::services::philgeps::detail::{self, LiveAward, LiveNotice};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefreshInput {
    /// Fetch and cache this notice. Must match the award reference if both are supplied.
    ref_no: Option<String>,
    /// Fetch and cache this award using the URL from list_live_awards.
    award_url: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct Refreshed {
    notice: Option<LiveNotice>,
    award: Option<LiveAward>,
}

async fn migrated() -> laravel::Result<bool> {
    if !db::default_connection()?.schema().has_table("migrations").await? {
        return Ok(false);
    }
    Ok(db::table("migrations")
        .filter(
            col("migration").eq("2026_12_21_091259_create_notices_table")
                | col("migration").eq("2026_12_21_091310_create_awards_table"),
        )
        .count()
        .await?
        == 2)
}

fn db_error(error: impl std::fmt::Display) -> String {
    eprintln!("Refresh failed: {error}");
    "Could not refresh the configured SQLite cache.".into()
}

pub async fn run(input: RefreshInput) -> Result<Refreshed, String> {
    if !laravel::config().section::<Refresh>().allowed() {
        return Err(
            "Refresh is disabled. Set PROBID_ALLOW_REFRESH=true and use a separate writable .sqlite DATABASE_URL."
                .into(),
        );
    }
    if input.ref_no.is_none() && input.award_url.is_none() {
        return Err("Provide ref_no, award_url, or both.".into());
    }
    if let Some(url) = &input.award_url {
        let [reference, ..] = detail::award_ids(url)?;
        if input.ref_no.as_deref().is_some_and(|id| id != reference) {
            return Err("The notice and award references must match.".into());
        }
    }
    if !migrated().await.map_err(db_error)? {
        return Err("Refresh requires a separately migrated Probid SQLite database.".into());
    }

    // Finish all network I/O and validation before acquiring the SQLite write lock.
    let notice = if let Some(id) = input.ref_no {
        let row = detail::notice(&id).await?;
        if row.agency.is_none() || (row.approved_budget.is_some() && row.currency.as_deref() != Some("PHP")) {
            return Err("Cannot cache a notice without an agency or with an unverified budget currency.".into());
        }
        Some(row)
    } else {
        None
    };
    let award = if let Some(url) = input.award_url {
        let row = detail::award(&url).await?;
        if row.agency.is_none() || row.suppliers.len() != 1 {
            return Err("Caching an award requires an agency and exactly one named supplier.".into());
        }
        Some(row)
    } else {
        None
    };

    let saved = db::transaction(async |_| {
        // The legacy key cannot represent two contracts for one reference and supplier.
        if let Some(row) = &award
            && let Some(existing) = Award::find(&row.ref_no, &row.suppliers[0]).await?
            && existing.url.as_deref() != Some(&row.url)
        {
            return Ok(false);
        }
        if let Some(row) = &notice {
            // The legacy cache uses notice_type for procurement mode. Leave documents untouched.
            db::table("notices")
                .upsert(
                    values! {
                        ref_no: &row.ref_no, title: &row.title, agency: row.agency.as_deref(),
                        notice_type: row.procurement_mode.as_deref(), category: row.category.as_deref(),
                        area_of_delivery: row.area_of_delivery.as_deref(), posted_date: row.posted_date.as_deref(),
                        closing_date: row.closing_date.as_deref(), approved_budget: row.approved_budget.clone(),
                        description: row.description.as_deref(), url: &row.url, scraped_at: &row.scraped_at,
                    },
                    ["ref_no"],
                    [
                        "title",
                        "agency",
                        "notice_type",
                        "category",
                        "area_of_delivery",
                        "posted_date",
                        "closing_date",
                        "approved_budget",
                        "description",
                        "url",
                        "scraped_at",
                    ],
                )
                .await?;
        }
        if let Some(row) = &award {
            db::table("awards")
                .upsert(
                    values! {
                        ref_no: &row.ref_no, supplier: &row.suppliers[0], project_title: &row.project_title,
                        agency: row.agency.as_deref(), award_amount: row.award_amount.clone(),
                        award_date: row.award_date.as_deref(), approved_budget: row.approved_budget.clone(),
                        bid_type: row.procurement_mode.as_deref(), url: &row.url, scraped_at: &row.scraped_at,
                    },
                    ["ref_no", "supplier"],
                    [
                        "project_title",
                        "agency",
                        "award_amount",
                        "award_date",
                        "approved_budget",
                        "bid_type",
                        "url",
                        "scraped_at",
                    ],
                )
                .await?;
        }
        Ok(true)
    })
    .await
    .map_err(db_error)?;
    if !saved {
        return Err("Another award already uses this reference and supplier. No records changed.".into());
    }
    Ok(Refreshed { notice, award })
}
