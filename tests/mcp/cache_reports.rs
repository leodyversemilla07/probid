use laravel::numeric::Decimal;
use laravel::{Application, db};
use serde_json::{Value, json};

use super::{connect, data};

const REPEATS: &str = "find_repeat_awardees";
const BUDGETS: &str = "compare_category_budgets";

fn decimal(value: &Value) -> Decimal {
    value.as_str().unwrap().parse().unwrap()
}

#[laravel::test]
async fn repeats_count_references_across_agencies_without_hiding_duplicate_rows(
    app: Application,
) -> laravel::Result<()> {
    db::migrate().await?;
    let client = connect(app).await;
    assert_eq!(data(&client, REPEATS, json!({})).await["suppliers"], json!([]));
    db::query!(
        "INSERT INTO awards (ref_no, supplier, agency, award_amount, project_title, url, scraped_at) VALUES
        ('001','ACME','DICT',0.10,'A','source-1','then'),
        ('002',' acme ','DepEd',0.20,'B',NULL,'now'),
        ('002','Acme',' DepEd ',0,'B',NULL,'now'),
        ('003','ACME','Unknown',NULL,'C',NULL,'now'),
        ('004','Beta','DICT',NULL,'D',NULL,'now'),
        ('005','Beta','DICT',NULL,'E',NULL,'now'),
        ('006','Beta','DICT',NULL,'F',NULL,'now'),
        ('007','Delta','Office',0,'G',NULL,'now'),
        ('008','Delta','Office',0,'H',NULL,'now'),
        ('008','DELTA','Office',0,'H',NULL,'now'),
        ('009','Unknown','Office',1,'I',NULL,'now'),
        ('010','unknown','Office',1,'J',NULL,'now'),
        ('','Delta','Office',9,'K',NULL,'now')"
    )
    .insert()
    .await?;

    let report = data(&client, REPEATS, json!({})).await;
    assert_eq!(report["min_count"], 3);
    assert_eq!(report["has_more"], false);
    assert_eq!(report["suppliers"].as_array().unwrap().len(), 2);
    let acme = &report["suppliers"][0];
    assert_eq!(acme["supplier"], "ACME");
    assert_eq!(acme["award_count"], 4);
    assert_eq!(acme["distinct_references"], 3);
    assert_eq!(acme["agency_count"], 2);
    assert_eq!(acme["amounts_recorded"], 3);
    assert_eq!(decimal(&acme["total_value_php"]), "0.30".parse::<Decimal>()?);
    assert_eq!(acme["sample"].as_array().unwrap().len(), 3);
    assert_eq!(acme["sample"][0]["ref_no"], "001");
    assert_eq!(acme["sample"][0]["url"], "source-1");
    assert_eq!(acme["sample"][0]["scraped_at"], "then");
    assert_eq!(report["suppliers"][1]["amounts_recorded"], 0);
    assert!(report["suppliers"][1]["total_value_php"].is_null());

    let all = data(&client, REPEATS, json!({"min_count":2})).await;
    assert_eq!(all["suppliers"].as_array().unwrap().len(), 3);
    assert_eq!(decimal(&all["suppliers"][2]["total_value_php"]), 0.into());
    let first = data(&client, REPEATS, json!({"limit":1})).await;
    assert_eq!(first["has_more"], true);
    assert_eq!(first["suppliers"], json!([acme]));
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn budgets_rank_unrounded_spreads_and_filter_titles_literally(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    let client = connect(app).await;
    assert_eq!(data(&client, BUDGETS, json!({})).await["categories"], json!([]));
    db::query!(
        "INSERT INTO notices (ref_no, title, category, agency, approved_budget, url, scraped_at) VALUES
        ('01','Pencils','Office','A',100,NULL,'t'),
        ('02','Paper',' office ','B',300,NULL,'t'),
        ('03','Phone 50%_off','IT','A',10000,'low','before'),
        ('04','Phone 50%_off','it','B',30000.01,'high','after'),
        ('05','Phone 500 off','IT','B',20000,NULL,'t'),
        ('06','No price','IT','B',NULL,NULL,'t'),
        ('07','Invalid','IT','C',-5,NULL,'t'),
        ('08','Other','Rare','A',50,NULL,'t'),
        ('09','Missing','Rare','A',0,NULL,'t'),
        ('10','Same','Equipment','A',25,NULL,'t'),
        ('11','Same','Equipment','A',25,NULL,'t'),
        ('12','Other','Unknown','A',1,NULL,'t'),
        ('13','Other','Unknown','A',999,NULL,'t'),
        ('14','Supply','Zinc','A',10,NULL,'t'),
        ('15','Supply','Zinc','B',30,NULL,'t')"
    )
    .insert()
    .await?;
    let report = data(&client, BUDGETS, json!({})).await;
    let groups = report["categories"].as_array().unwrap();
    assert_eq!(groups.len(), 4);
    assert_eq!(report["threshold_pct"], 200);
    assert_eq!(report["has_more"], false);
    let it = &groups[0];
    assert_eq!(it["category"], "IT");
    assert_eq!(it["sample_count"], 3);
    assert_eq!(it["agency_count"], 2);
    assert_eq!(decimal(&it["average_budget_php"]), 20000.into());
    assert_eq!(it["lowest"]["ref_no"], "03");
    assert_eq!(it["lowest"]["url"], "low");
    assert_eq!(it["highest"]["scraped_at"], "after");
    assert_eq!(decimal(&it["spread_pct"]), 200.into());
    assert_eq!(it["exceeds_threshold"], true);
    assert_eq!(groups[1]["category"], "Office");
    assert_eq!(groups[1]["exceeds_threshold"], false);
    assert_eq!(groups[2]["category"], "Zinc");
    assert_eq!(groups[3]["lowest"]["ref_no"], "10");
    assert_eq!(groups[3]["highest"]["ref_no"], "11");
    assert_eq!(groups[3]["agency_count"], 1);

    let first = data(&client, BUDGETS, json!({"limit":1})).await;
    assert_eq!(first["has_more"], true);
    assert_eq!(first["categories"], json!([it]));
    let tied = data(&client, BUDGETS, json!({"limit":2})).await;
    assert_eq!(tied["categories"], json!([it, groups[1]]));
    let phones = data(&client, BUDGETS, json!({"category":" PHONE 50%_ "})).await;
    assert_eq!(phones["categories"].as_array().unwrap().len(), 1);
    assert_eq!(phones["categories"][0]["sample_count"], 2);
    let office = data(&client, BUDGETS, json!({"category":"OFFICE","threshold_pct":199})).await;
    assert_eq!(office["categories"].as_array().unwrap().len(), 1);
    assert_eq!(office["categories"][0]["exceeds_threshold"], true);
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn cache_reports_never_sample_before_aggregating(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "WITH RECURSIVE ids(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM ids WHERE n < 2001)
         INSERT INTO awards (ref_no, supplier, agency, award_amount, project_title, scraped_at)
         SELECT n, 'Mega', 'Agency', 0.01, 'Project', 'now' FROM ids"
    )
    .insert()
    .await?;
    db::query!(
        "INSERT INTO notices (ref_no, title, category, agency, approved_budget, scraped_at)
         SELECT ref_no, project_title, 'Large', agency, CAST(ref_no AS INTEGER), scraped_at FROM awards"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    let repeat = data(&client, REPEATS, json!({"limit":1})).await;
    let supplier = &repeat["suppliers"][0];
    assert_eq!(supplier["distinct_references"], 2001);
    assert_eq!(supplier["sample"].as_array().unwrap().len(), 5);
    assert_eq!(decimal(&supplier["total_value_php"]), "20.01".parse::<Decimal>()?);
    assert_eq!(repeat["has_more"], false);
    let budgets = data(&client, BUDGETS, json!({"limit":1})).await;
    assert_eq!(budgets["categories"][0]["sample_count"], 2001);
    assert_eq!(decimal(&budgets["categories"][0]["average_budget_php"]), 1001.into());
    assert_eq!(budgets["categories"][0]["highest"]["ref_no"], "2001");
    assert_eq!(budgets["has_more"], false);
    client.cancel().await.unwrap();
    Ok(())
}
