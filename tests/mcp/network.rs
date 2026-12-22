use laravel::{Application, db};
use serde_json::json;

use super::{call, connect, data};

const TOOL: &str = "get_supplier_network";

#[laravel::test]
async fn network_uses_distinct_known_agencies_and_pairs_source_references(app: Application) -> laravel::Result<()> {
    let client = connect(app).await;
    let args = json!({"supplier":" acme "});
    assert_eq!(call(&client, TOOL, args.clone()).await.is_error, Some(true));
    db::migrate().await?;
    db::query!(
        "INSERT INTO awards (ref_no, agency, supplier, project_title, url, scraped_at) VALUES
         ('001','DICT','ACME','A','url-1','then'),
         ('002','DepEd, NCR',' ACME ','A',NULL,'then'),
         ('003','Elsewhere','ACME TRADING','A',NULL,'then'),
         ('004','Unknown','ACME','A',NULL,'then'),
         ('005','DICT','ACME','A',NULL,'then'),
         ('011','dict ','BYTEWORKS','B','url-2','now'),
         ('012','DepEd, NCR',' byteworks ','B',NULL,'now'),
         ('013','DICT','BYTEWORKS','B',NULL,'now'),
         ('014','DICT','Other','B',NULL,'now'),
         ('015','DICT','Other','B',NULL,'now'),
         ('016','Elsewhere','Other','B',NULL,'now'),
         ('017','UNKNOWN','Other','B',NULL,'now'),
         ('018','DICT','Unknown','B',NULL,'now'),
         ('019','DepEd, NCR','Unknown','B',NULL,'now')"
    )
    .insert()
    .await?;
    let network = data(&client, TOOL, args).await;
    assert_eq!(network["agency_count"], 2);
    assert_eq!(network["agencies_served"], json!(["DepEd, NCR", "DICT"]));
    assert_eq!(network["peers"].as_array().unwrap().len(), 1);
    assert_eq!(network["has_more_peers"], false);
    let peer = &network["peers"][0];
    assert_eq!(peer["supplier"], "BYTEWORKS");
    assert_eq!(peer["shared_agencies"], 2);
    assert_eq!(
        peer["sample"][1],
        json!({
            "agency":"DICT",
            "subject_award":{"ref_no":"001","url":"url-1","scraped_at":"then"},
            "peer_award":{"ref_no":"011","url":"url-2","scraped_at":"now"}
        })
    );
    assert!(peer["sample"][0]["subject_award"]["url"].is_null());
    for name in ["ACM", "%", "missing"] {
        let empty = data(&client, TOOL, json!({"supplier":name})).await;
        assert_eq!(empty["agency_count"], 0);
        assert_eq!(empty["agencies_served"], json!([]));
        assert_eq!(empty["peers"], json!([]));
    }
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn network_ranks_before_limiting_peers_and_evidence(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "WITH RECURSIVE vendors(v) AS (SELECT 0 UNION ALL SELECT v+1 FROM vendors WHERE v < 21),
         agencies(a) AS (SELECT 1 UNION ALL SELECT a+1 FROM agencies WHERE a < 101)
         INSERT INTO awards (ref_no, agency, supplier, project_title, scraped_at)
         SELECT v || '-' || a, 'Agency ' || a, printf('Vendor %02d', v), 'Title', 'now'
         FROM vendors CROSS JOIN agencies WHERE v IN (0,21) OR a <= 2"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    let result = data(&client, TOOL, json!({"supplier":"Vendor 00"})).await;
    assert_eq!(result["agency_count"], 101);
    assert_eq!(result["agencies_served"].as_array().unwrap().len(), 100);
    assert_eq!(result["peers"].as_array().unwrap().len(), 20);
    assert_eq!(result["has_more_peers"], true);
    assert_eq!(result["peers"][0]["supplier"], "Vendor 21");
    assert_eq!(result["peers"][0]["shared_agencies"], 101);
    assert_eq!(result["peers"][0]["sample"].as_array().unwrap().len(), 5);
    assert_eq!(result["peers"][19]["supplier"], "Vendor 19");
    client.cancel().await.unwrap();
    Ok(())
}
