use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notices", |table| {
            table.text("ref_no").primary();
            table.text("title");
            table.text("agency");
            table.text("notice_type").nullable().default("");
            table.text("category").nullable().default("");
            table.text("area_of_delivery").nullable().default("");
            table.text("posted_date").nullable().default("");
            table.text("closing_date").nullable().default("");
            table.double("approved_budget").nullable().default(0);
            table.text("description").nullable().default("");
            table.text("url").nullable().default("");
            table.text("documents").nullable().default("[]");
            table.text("scraped_at");

            table.index("agency").name("idx_notices_agency");
            table.index("posted_date").name("idx_notices_posted");
        })
        .await
}
