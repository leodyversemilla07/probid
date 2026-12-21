use app::models::{Award, Notice};
use laravel::{Application, db, numeric::Decimal};

#[laravel::test]
async fn notices_preserve_reference_numbers_and_nullable_budgets(_app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    assert_eq!(db::migrate().await?, 0);

    db::query!(
        "INSERT INTO notices (ref_no, title, agency, approved_budget, scraped_at)
         VALUES ('0001', 'Fixture', 'Test', NULL, '2026-01-01'), ('0002', 'Fixture', 'Test', 0, '2026-01-01')"
    )
    .insert()
    .await?;

    let notice = Notice::find("0001").await?.unwrap();
    assert_eq!(notice.ref_no, "0001");
    assert_eq!(notice.documents.as_deref(), Some("[]"));
    assert_eq!(notice.approved_budget, None);
    assert_eq!(
        Notice::find("0002").await?.unwrap().approved_budget,
        Some(Decimal::from(0))
    );
    assert!(Notice::find("1").await?.is_none());
    Ok(())
}

#[laravel::test]
async fn awards_use_the_reference_and_supplier_together(_app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO awards (ref_no, project_title, agency, supplier, award_amount, scraped_at)
         VALUES ('R1', 'Fixture', 'Test', 'First', 99.25, '2026-01-01'),
                ('R1', 'Fixture', 'Test', 'Second', NULL, '2026-01-01')"
    )
    .insert()
    .await?;

    let first = Award::find("R1", "First").await?.unwrap();
    assert_eq!(first.award_amount, Some("99.25".parse()?));
    assert_eq!(Award::find("R1", "Second").await?.unwrap().award_amount, None);
    assert!(Award::find("R2", "First").await?.is_none());
    assert!(
        db::query!(
            "INSERT INTO awards (ref_no, project_title, agency, supplier, scraped_at)
         VALUES ('R1', 'Fixture', 'Test', 'First', '2026-01-02')"
        )
        .insert()
        .await
        .is_err()
    );
    Ok(())
}
