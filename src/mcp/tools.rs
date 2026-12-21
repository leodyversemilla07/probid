use laravel::db;
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

#[derive(Serialize, JsonSchema)]
pub struct DataStatus {
    pub notices: Option<u64>,
    pub awards: Option<u64>,
}

pub async fn data_status() -> laravel::Result<DataStatus> {
    Ok(DataStatus {
        notices: count_if_present("notices").await?,
        awards: count_if_present("awards").await?,
    })
}

async fn count_if_present(table: &'static str) -> laravel::Result<Option<u64>> {
    if !db::default_connection()?.schema().has_table(table).await? {
        return Ok(None);
    }

    Ok(Some(db::table(table).count().await?))
}
