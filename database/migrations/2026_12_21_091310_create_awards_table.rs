use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("awards", |table| {
            table.text("ref_no");
            table.text("project_title");
            table.text("agency");
            table.text("supplier");
            table.double("award_amount").nullable().default(0);
            table.text("award_date").nullable().default("");
            table.double("approved_budget").nullable().default(0);
            table.text("bid_type").nullable().default("");
            table.text("url").nullable().default("");
            table.text("scraped_at");

            table.primary(["ref_no", "supplier"]);
            table.index("agency").name("idx_awards_agency");
            table.index("supplier").name("idx_awards_supplier");
            table.index("award_date").name("idx_awards_date");
        })
        .await
}
