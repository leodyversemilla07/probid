use laravel::model::model;
use laravel::numeric::Decimal;
use rmcp::schemars::{self, JsonSchema};
use serde::{Serialize, Serializer};
use serde_json::Value;

#[model]
#[derive(JsonSchema)]
pub struct Notice {
    #[key]
    pub ref_no: String,
    pub title: String,
    pub agency: String,
    pub notice_type: Option<String>,
    pub category: Option<String>,
    pub area_of_delivery: Option<String>,
    pub posted_date: Option<String>,
    pub closing_date: Option<String>,
    #[schemars(with = "Option<String>")]
    pub approved_budget: Option<Decimal>,
    pub description: Option<String>,
    pub url: Option<String>,
    // Keep the original JSON text, including malformed legacy values, available for inspection.
    #[serde(serialize_with = "serialize_documents")]
    #[schemars(with = "Option<Vec<Value>>")]
    pub documents: Option<String>,
    pub scraped_at: String,
}

fn serialize_documents<S: Serializer>(raw: &Option<String>, serializer: S) -> Result<S::Ok, S::Error> {
    raw.as_deref()
        .and_then(|text| serde_json::from_str::<Vec<Value>>(text).ok())
        .serialize(serializer)
}
