use laravel::db::{self, col};
use laravel::numeric::Decimal;
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

// Laravel's #[model] assumes one key. A single PhilGEPS reference can have multiple suppliers.
#[derive(Clone, Debug, db::FromRow, Serialize, JsonSchema)]
pub struct Award {
    pub ref_no: String,
    pub project_title: String,
    pub agency: String,
    pub supplier: String,
    #[schemars(with = "Option<String>")]
    pub award_amount: Option<Decimal>,
    pub award_date: Option<String>,
    #[schemars(with = "Option<String>")]
    pub approved_budget: Option<Decimal>,
    pub bid_type: Option<String>,
    pub url: Option<String>,
    pub scraped_at: String,
}

impl Award {
    pub async fn find(ref_no: &str, supplier: &str) -> laravel::Result<Option<Self>> {
        db::table("awards")
            .filter(col("ref_no").eq(ref_no) & col("supplier").eq(supplier))
            .first()
            .await
    }
}
