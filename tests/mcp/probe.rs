use laravel::numeric::Decimal;
use laravel::{Application, db};
use serde_json::{Value, json};

use super::{call, connect, data};

const TOOL: &str = "probe_procurement";

fn decimal(value: &Value) -> Decimal {
    value.as_str().unwrap().parse().unwrap()
}

fn finding<'a>(report: &'a Value, reason_code: &str) -> &'a Value {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|finding| finding["reason_code"] == reason_code)
        .unwrap_or_else(|| panic!("missing finding {reason_code}: {report}"))
}

async fn insert_combined_fixture() -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO notices (ref_no, title, agency, notice_type, category, posted_date, approved_budget, url, scraped_at) VALUES
         ('N01','Laptop procurement 01','DICT','Public Bidding','IT Equipment','2026-01-01',1000,'https://example.test/n01','scrape-n01'),
         ('N02','Laptop procurement 02','DICT','Public Bidding','IT Equipment','2026-01-02',1200,'https://example.test/n02','scrape-n02'),
         ('N03','Laptop procurement 03','DICT','Public Bidding','IT Equipment','2026-01-03',1500,NULL,'scrape-n03'),
         ('N04','Laptop procurement 04','DICT','Public Bidding','IT Equipment','2026-01-04',2000,NULL,'scrape-n04'),
         ('N05','Laptop procurement 05','DICT','Public Bidding','IT Equipment','2026-01-05',5000,'https://example.test/n05','scrape-n05'),
         ('N06','Laptop procurement 06','DICT','Public Bidding','IT Equipment','2026-01-06',1100,NULL,'scrape-n06'),
         ('N07','Laptop procurement 07','DICT','Public Bidding','IT Equipment','2026-01-07',1300,NULL,'scrape-n07'),
         ('N08','Laptop procurement 08','DICT','Public Bidding','IT Equipment','2026-01-08',1400,NULL,'scrape-n08'),
         ('N09','Laptop procurement 09','DICT','Direct Contracting','IT Equipment','2026-01-09',1600,NULL,'scrape-n09'),
         ('N10','Laptop procurement 10','DICT','Direct Contracting','IT Equipment','2026-01-10',1700,NULL,'scrape-n10'),
         ('N91','Road repair 01','DPWH','Public Bidding','Roads','2026-01-01',100,NULL,'scrape-n91'),
         ('N92','Road repair 02','DPWH','Public Bidding','Roads','2026-01-02',300,NULL,'scrape-n92'),
         ('N93','Road repair 03','DPWH','Public Bidding','Roads','2026-01-03',900,NULL,'scrape-n93')"
    )
    .insert()
    .await?;
    db::query!(
        "INSERT INTO awards (ref_no, project_title, agency, supplier, award_amount, award_date, approved_budget, url, scraped_at) VALUES
         ('A01','Laptop supply lot 01','DICT','ACME CORP',100000,'2026-01-01',NULL,'https://example.test/a01','scrape-a01'),
         ('A02','Laptop supply lot 02','DICT','ACME CORP',100000,'2026-01-02',NULL,NULL,'scrape-a02'),
         ('A03','Laptop supply lot 03','DICT','ACME CORP',100000,'2026-01-03',NULL,NULL,'scrape-a03'),
         ('A04','Laptop supply lot 04','DICT','ACME CORP',100000,'2026-01-04',NULL,NULL,'scrape-a04'),
         ('A05','Laptop supply lot 05','DepEd','ACME CORP',100000,'2026-01-05',NULL,NULL,'scrape-a05'),
         ('A06','Laptop supply lot 06','DepEd','ACME CORP',100000,'2026-01-06',NULL,NULL,'scrape-a06'),
         ('A07','Laptop supply lot 07','DepEd','ACME CORP',100000,'2026-01-07',NULL,NULL,'scrape-a07'),
         ('A08','Laptop supply lot 08','DepEd','ACME CORP',100000,'2026-01-08',NULL,NULL,'scrape-a08'),
         ('B01','Laptop near budget 01','DICT','NEAR CO',990000,'2026-02-01',1000000,NULL,'scrape-b01'),
         ('B02','Laptop near budget 02','DICT','NEAR CO',999000,'2026-02-02',1000000,NULL,'scrape-b02'),
         ('B03','Laptop near budget 03','DICT','NEAR CO',995000,'2026-02-03',1000000,NULL,'scrape-b03'),
         ('B04','Laptop near budget 04','DICT','NEAR CO',991000,'2026-02-04',1000000,NULL,'scrape-b04'),
         ('B05','Laptop near budget 05','DepEd','NEAR CO',990000,'2026-02-05',1000000,NULL,'scrape-b05'),
         ('C01','Laptop purchase batch 1','DICT','SPLIT INC',1400000,'2026-01-01',NULL,NULL,'scrape-c01'),
         ('C02','Laptop purchase batch 2','DICT','SPLIT INC',1500000,'2026-01-15',NULL,NULL,'scrape-c02'),
         ('C03','Laptop purchase batch 3','DICT','SPLIT INC',1600000,'2026-01-31',NULL,NULL,'scrape-c03'),
         ('R91','Road repair lot 1','DPWH','ROADRUNNER INC',500000,'2026-02-01',NULL,NULL,'scrape-r91'),
         ('R92','Road repair lot 2','DPWH','ROADRUNNER INC',500000,'2026-02-02',NULL,NULL,'scrape-r92'),
         ('R93','Road repair lot 3','DPWH','ROADRUNNER INC',500000,'2026-02-03',NULL,NULL,'scrape-r93')"
    )
    .insert()
    .await?;
    Ok(())
}

#[laravel::test]
async fn probe_combines_scoped_detectors_and_preserves_evidence(app: Application) -> laravel::Result<()> {
    insert_combined_fixture().await?;
    let client = connect(app).await;
    let report = data(&client, TOOL, json!({"query":"laptop","repeat_min_count":6})).await;

    assert_eq!(report["scope"]["query"], "laptop");
    assert_eq!(report["scope"]["agency"], Value::Null);
    assert_eq!(report["scope"]["min_confidence"], "low");
    assert_eq!(report["scope"]["max_findings"], 5);
    assert_eq!(report["scope"]["repeat_min_count"], 6);
    assert_eq!(report["scope"]["split_gap_days"], 30);
    assert_eq!(report["scope"]["split_benchmark_php"], 2_000_000);

    let summary = &report["summary"];
    assert_eq!(summary["records_scanned"], 26);
    assert_eq!(summary["notice_count"], 10);
    assert_eq!(summary["award_count"], 16);
    assert_eq!(summary["distinct_award_references"], 16);
    assert_eq!(summary["agencies_touched"], 2);
    assert_eq!(summary["amounts_recorded"], 16);
    assert_eq!(
        decimal(&summary["total_known_value_php"]),
        "10265000".parse::<Decimal>()?
    );
    assert_eq!(summary["finding_count"], 5);
    assert_eq!(summary["data_quality_status"], "limited");
    assert!(summary["data_quality_note"].as_str().unwrap().contains("Limited"));

    let codes: Vec<_> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["reason_code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["R1", "R3", "R2", "R4", "R5"]);
    assert_eq!(report["risk_map"], json!({"R1":1,"R2":1,"R3":1,"R4":1,"R5":1}));
    assert_eq!(report["more_findings"], true);
    assert_eq!(report["limitations"].as_array().unwrap().len(), 1);
    assert_eq!(report["limitations"][0]["reason_code"], "R8");

    let repeat = finding(&report, "R1");
    assert_eq!(repeat["evidence"]["supplier"], "ACME CORP");
    assert_eq!(repeat["severity"], "high");
    assert_eq!(repeat["confidence"], "high");
    assert_eq!(repeat["evidence"]["distinct_references"], 8);
    assert_eq!(repeat["evidence"]["row_count"], 8);
    assert_eq!(repeat["evidence"]["agency_count"], 2);
    assert_eq!(decimal(&repeat["evidence"]["reference_share_pct"]), 50.into());
    assert_eq!(decimal(&repeat["evidence"]["total_value_php"]), 800000.into());
    assert_eq!(repeat["evidence"]["positive_amount_count"], 8);
    assert_eq!(decimal(&repeat["evidence"]["positive_amount_total_php"]), 800000.into());
    let sampled = repeat["evidence"]["sample"].as_array().unwrap();
    assert_eq!(sampled.len(), 5);
    let source = sampled.iter().find(|row| row["ref_no"] == "A01").unwrap();
    assert_eq!(source["url"], "https://example.test/a01");
    assert_eq!(source["scraped_at"], "scrape-a01");
    assert_eq!(repeat["refs"], json!(["A05", "A06", "A07", "A08", "A01"]));
    let caveat = repeat["caveat"].as_str().unwrap();
    assert!(caveat.contains("not be the same entity"), "{caveat}");
    assert!(!repeat["follow_up"].as_array().unwrap().is_empty());

    let split = finding(&report, "R3");
    assert_eq!(split["severity"], "high");
    assert_eq!(split["confidence"], "medium");
    assert_eq!(split["evidence"]["agency"], "DICT");
    assert_eq!(split["evidence"]["first_date"], "2026-01-01");
    assert_eq!(split["evidence"]["last_date"], "2026-01-31");
    assert_eq!(decimal(&split["evidence"]["min_amount_php_inclusive"]), 1400000.into());
    assert_eq!(split["evidence"]["max_amount_php_exclusive"], 2_000_000);
    assert_eq!(split["evidence"]["reference_count"], 3);
    assert_eq!(decimal(&split["evidence"]["positive_amount_total_php"]), 4500000.into());
    assert!(split["summary"].as_str().unwrap().contains("30 days"));
    assert_eq!(split["refs"], json!(["C01", "C02", "C03"]));

    let near = finding(&report, "R2");
    assert_eq!(near["severity"], "medium");
    assert_eq!(near["confidence"], "medium");
    assert_eq!(near["evidence"]["agency"], "DICT");
    assert_eq!(near["evidence"]["supplier"], "NEAR CO");
    assert_eq!(near["evidence"]["hit_count"], 4);
    assert_eq!(near["evidence"]["comparable_count"], 4);
    assert_eq!(
        decimal(&near["evidence"]["average_utilization_pct"]),
        "99.38".parse::<Decimal>()?
    );
    assert_eq!(decimal(&near["evidence"]["min_utilization_pct"]), 99.into());
    assert_eq!(
        decimal(&near["evidence"]["max_utilization_pct"]),
        "99.9".parse::<Decimal>()?
    );
    assert_eq!(near["evidence"]["sample"].as_array().unwrap().len(), 4);

    let mode = finding(&report, "R4");
    assert_eq!(mode["severity"], "medium");
    assert_eq!(mode["confidence"], "medium");
    assert_eq!(mode["evidence"]["procurement_mode"], "Public Bidding");
    assert_eq!(mode["evidence"]["mode_count"], 8);
    assert_eq!(mode["evidence"]["known_mode_count"], 10);
    assert_eq!(decimal(&mode["evidence"]["share_pct"]), 80.into());
    assert_eq!(mode["evidence"]["sample"].as_array().unwrap().len(), 5);
    assert_eq!(mode["evidence"]["sample"][0]["url"], "https://example.test/n01");

    let spread = finding(&report, "R5");
    assert_eq!(spread["severity"], "medium");
    assert_eq!(spread["confidence"], "medium");
    assert_eq!(spread["evidence"]["category"], "IT Equipment");
    assert_eq!(spread["evidence"]["sample_count"], 10);
    assert_eq!(decimal(&spread["evidence"]["spread_pct"]), 400.into());
    assert_eq!(spread["evidence"]["lowest"]["ref_no"], "N01");
    assert_eq!(decimal(&spread["evidence"]["lowest"]["approved_budget"]), 1000.into());
    assert_eq!(spread["evidence"]["highest"]["ref_no"], "N05");
    assert_eq!(decimal(&spread["evidence"]["highest"]["approved_budget"]), 5000.into());
    assert_eq!(spread["refs"], json!(["N01", "N05"]));

    let all = data(
        &client,
        TOOL,
        json!({"query":"laptop","repeat_min_count":6,"max_findings":10}),
    )
    .await;
    assert_eq!(all["findings"].as_array().unwrap().len(), 6);
    assert_eq!(all["findings"][5]["reason_code"], "R6");
    assert_eq!(all["findings"][5]["confidence"], "low");
    assert_eq!(all["summary"]["finding_count"], 6);
    assert_eq!(all["risk_map"], json!({"R1":1,"R2":1,"R3":1,"R4":1,"R5":1,"R6":1}));
    assert_eq!(all["more_findings"], false);

    let high = data(
        &client,
        TOOL,
        json!({"query":"laptop","repeat_min_count":6,"min_confidence":"high"}),
    )
    .await;
    assert_eq!(high["findings"].as_array().unwrap().len(), 1);
    assert_eq!(high["findings"][0]["reason_code"], "R1");
    assert_eq!(high["risk_map"], json!({"R1":1}));
    assert_eq!(high["summary"]["finding_count"], 1);
    assert_eq!(high["more_findings"], false);

    let limited = data(
        &client,
        TOOL,
        json!({"query":"laptop","repeat_min_count":6,"max_findings":2}),
    )
    .await;
    assert_eq!(limited["findings"].as_array().unwrap().len(), 2);
    assert_eq!(limited["findings"][0]["reason_code"], "R1");
    assert_eq!(limited["findings"][1]["reason_code"], "R3");
    assert_eq!(limited["risk_map"], json!({"R1":1,"R3":1}));
    assert_eq!(limited["summary"]["finding_count"], 2);
    assert_eq!(limited["more_findings"], true);

    let literal = data(&client, TOOL, json!({"query":"%"})).await;
    assert_eq!(literal["summary"]["records_scanned"], 0);
    assert_eq!(literal["summary"]["award_count"], 0);
    assert_eq!(literal["summary"]["notice_count"], 0);
    assert_eq!(literal["summary"]["total_known_value_php"], Value::Null);
    assert_eq!(literal["summary"]["data_quality_status"], "constrained");
    assert_eq!(literal["findings"], json!([]));
    assert_eq!(literal["risk_map"], json!({}));
    assert_eq!(literal["more_findings"], false);
    let limitations: Vec<_> = literal["limitations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|limit| limit["reason_code"].as_str().unwrap())
        .collect();
    assert_eq!(limitations, ["R7", "R8"]);

    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn probe_reports_low_confidence_dependence_and_sparse_data(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    let client = connect(app).await;
    let empty = data(&client, TOOL, json!({})).await;
    assert_eq!(empty["summary"]["records_scanned"], 0);
    assert_eq!(empty["summary"]["notice_count"], 0);
    assert_eq!(empty["summary"]["award_count"], 0);
    assert_eq!(empty["summary"]["agencies_touched"], 0);
    assert_eq!(empty["summary"]["amounts_recorded"], 0);
    assert_eq!(empty["summary"]["total_known_value_php"], Value::Null);
    assert_eq!(empty["summary"]["finding_count"], 0);
    assert_eq!(empty["summary"]["data_quality_status"], "constrained");
    assert_eq!(empty["findings"], json!([]));
    assert_eq!(empty["risk_map"], json!({}));
    assert_eq!(empty["more_findings"], false);
    let limitations: Vec<_> = empty["limitations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|limit| limit["reason_code"].as_str().unwrap())
        .collect();
    assert_eq!(limitations, ["R7", "R8"]);

    db::query!(
        "INSERT INTO awards (ref_no, project_title, agency, supplier, award_amount, award_date, url, scraped_at) VALUES
         ('01','Laptop A','DICT','Sole Vendor',100000,'2026-01-01','https://example.test/01','s1'),
         ('02','Laptop B','DICT',' sole vendor ',0,'2026-01-02',NULL,'s2'),
         ('03','Laptop C','DICT','SOLE VENDOR',NULL,'2026-01-03',NULL,'s3')"
    )
    .insert()
    .await?;
    let report = data(&client, TOOL, json!({"query":"laptop","repeat_min_count":100})).await;
    let findings = report["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    let dependence = &findings[0];
    assert_eq!(dependence["reason_code"], "R6");
    assert_eq!(dependence["severity"], "low");
    assert_eq!(dependence["confidence"], "low");
    assert_eq!(dependence["evidence"]["supplier"], "Sole Vendor");
    assert_eq!(dependence["evidence"]["agency"], "DICT");
    assert_eq!(dependence["evidence"]["distinct_references"], 3);
    assert_eq!(dependence["evidence"]["row_count"], 3);
    assert_eq!(decimal(&dependence["evidence"]["total_value_php"]), 100000.into());
    assert_eq!(dependence["evidence"]["positive_amount_count"], 1);
    assert_eq!(
        decimal(&dependence["evidence"]["positive_amount_total_php"]),
        100000.into()
    );
    assert_eq!(dependence["evidence"]["sample"].as_array().unwrap().len(), 3);
    assert_eq!(report["summary"]["amounts_recorded"], 2);
    assert_eq!(decimal(&report["summary"]["total_known_value_php"]), 100000.into());
    assert_eq!(report["summary"]["distinct_award_references"], 3);
    assert_eq!(report["summary"]["agencies_touched"], 1);
    assert_eq!(report["summary"]["finding_count"], 1);
    assert_eq!(report["summary"]["data_quality_status"], "constrained");
    assert_eq!(report["risk_map"], json!({"R6":1}));

    let medium = data(
        &client,
        TOOL,
        json!({"query":"laptop","repeat_min_count":100,"min_confidence":"medium"}),
    )
    .await;
    assert_eq!(medium["findings"], json!([]));
    assert_eq!(medium["risk_map"], json!({}));
    assert_eq!(medium["summary"]["finding_count"], 0);

    db::query!(
        "INSERT INTO awards (ref_no, project_title, agency, supplier, scraped_at)
         VALUES ('04','Laptop D','Unknown','Sole Vendor','s4')"
    )
    .insert()
    .await?;
    let masked = data(&client, TOOL, json!({"query":"laptop","repeat_min_count":100})).await;
    assert_eq!(masked["findings"], json!([]));
    assert_eq!(masked["summary"]["award_count"], 4);
    assert_eq!(masked["summary"]["distinct_award_references"], 4);
    assert_eq!(masked["summary"]["agencies_touched"], 1);

    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn probe_uses_literal_agency_substrings_and_requires_both_tables(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO notices (ref_no, title, agency, notice_type, category, approved_budget, scraped_at) VALUES
         ('N1','Laptop notice','DICT','Public Bidding','IT',1000,'s'),
         ('N2','100% laptop notice','DICT West','Public Bidding','IT',3000,'s')"
    )
    .insert()
    .await?;
    db::query!(
        "INSERT INTO awards (ref_no, project_title, agency, supplier, award_amount, scraped_at) VALUES
         ('A1','Laptop award','DICT','Alpha',100,'s'),
         ('A2','Laptop award','DICT West','Beta',200,'s'),
         ('A3','Unrelated award','DICT','Gamma',300,'s')"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    let scoped = data(&client, TOOL, json!({"query":"laptop","agency":"DICT"})).await;
    assert_eq!(scoped["summary"]["notice_count"], 2);
    assert_eq!(scoped["summary"]["award_count"], 2);
    assert_eq!(scoped["summary"]["agencies_touched"], 2);
    assert_eq!(scoped["summary"]["records_scanned"], 4);
    let percent = data(&client, TOOL, json!({"query":"%"})).await;
    assert_eq!(percent["summary"]["notice_count"], 1);
    assert_eq!(percent["summary"]["award_count"], 0);
    assert_eq!(percent["scope"]["query"], "%");
    let underscore = data(&client, TOOL, json!({"query":"lap_"})).await;
    assert_eq!(underscore["summary"]["records_scanned"], 0);
    let missing = call(&client, TOOL, json!({"agency":"\n"})).await;
    assert_eq!(missing.is_error, Some(true));

    db::query!("DROP TABLE awards").statement().await?;
    let result = call(&client, TOOL, json!({})).await;
    assert_eq!(result.is_error, Some(true));
    let error = format!("{:?}", result.content);
    assert!(error.contains("awards"), "{error}");
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn probe_refuses_truncated_scopes_over_row_limit(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "WITH RECURSIVE ids(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM ids WHERE n < 2001)
         INSERT INTO awards (ref_no, project_title, agency, supplier, award_amount, scraped_at)
         SELECT CAST(n AS TEXT), 'Project ' || n, 'Agency', 'Vendor', 1, 'now' FROM ids"
    )
    .insert()
    .await?;
    db::query!(
        "WITH RECURSIVE ids(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM ids WHERE n < 2001)
         INSERT INTO notices (ref_no, title, agency, approved_budget, scraped_at)
         SELECT 'N' || n, 'Notice ' || n, 'Agency', 1, 'now' FROM ids"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    let awards_over = call(&client, TOOL, json!({"query":"Project"})).await;
    assert_eq!(awards_over.is_error, Some(true));
    let notices_over = call(&client, TOOL, json!({"query":"Notice"})).await;
    assert_eq!(notices_over.is_error, Some(true));

    let narrowed = data(&client, TOOL, json!({"query":"Project 2001"})).await;
    assert_eq!(narrowed["summary"]["award_count"], 1);
    assert_eq!(narrowed["summary"]["notice_count"], 0);
    assert_eq!(narrowed["summary"]["records_scanned"], 1);
    let warning = call(&client, TOOL, json!({"query":"Project 2001","max_findings":101})).await;
    assert_eq!(warning.is_error, Some(true));
    client.cancel().await.unwrap();
    Ok(())
}
