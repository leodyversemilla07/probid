use app::routes::mcp::Server;
use laravel::{Application, db};
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::{RoleClient, ServiceExt, service::RunningService};
use serde_json::{Value, json};

#[path = "mcp/cache_reports.rs"]
mod cache_reports;
#[path = "mcp/law.rs"]
mod law;
#[path = "mcp/network.rs"]
mod network;
#[path = "mcp/pagination.rs"]
mod pagination;
#[path = "mcp/probe.rs"]
mod probe;

type Client = RunningService<RoleClient, ()>;

async fn connect(app: Application) -> Client {
    let (server_io, client_io) = tokio::io::duplex(16384);
    tokio::spawn(async move {
        Server::new(app)
            .serve(server_io)
            .await
            .unwrap()
            .waiting()
            .await
            .unwrap();
    });
    ().serve(client_io).await.unwrap()
}

async fn call(client: &Client, name: &'static str, args: Value) -> CallToolResult {
    let request = CallToolRequestParams::new(name).with_arguments(args.as_object().unwrap().clone());
    client.call_tool(request).await.unwrap()
}

async fn data(client: &Client, name: &'static str, args: Value) -> Value {
    let result = call(client, name, args).await;
    assert_ne!(result.is_error, Some(true), "{name}: {:?}", result.content);
    result.structured_content.unwrap()
}

#[laravel::test]
async fn discovery_and_cache_availability(app: Application) -> laravel::Result<()> {
    let client = connect(app).await;
    let tools = client.list_all_tools().await.unwrap();
    let peer = client.peer_info().unwrap();
    assert_eq!(peer.server_info.as_ref().unwrap().name, "probid");
    for name in [
        "get_data_status",
        "search_live_notices",
        "list_live_awards",
        "list_live_agencies",
        "get_live_notice",
        "get_live_award",
        "search_notices",
        "get_notice",
        "search_awards",
        "find_repeat_awardees",
        "compare_category_budgets",
        "probe_procurement",
        "analyze_awards",
        "analyze_notices",
        "analyze_supplier",
        "get_supplier_network",
        "get_agency",
        "get_supplier",
    ] {
        let tool = tools.iter().find(|tool| tool.name == name).unwrap();
        assert_eq!(tool.annotations.as_ref().unwrap().read_only_hint, Some(true));
        assert!(tool.output_schema.is_some());
    }
    let refresh = tools
        .iter()
        .find(|tool| tool.name == "refresh_procurement_data")
        .unwrap();
    assert_eq!(refresh.annotations.as_ref().unwrap().read_only_hint, Some(false));
    assert_eq!(refresh.annotations.as_ref().unwrap().destructive_hint, Some(true));
    assert!(refresh.output_schema.is_some());
    assert_eq!(
        data(&client, "get_data_status", json!({})).await,
        json!({"notices": null, "awards": null})
    );
    for name in [
        "search_notices",
        "search_awards",
        "find_repeat_awardees",
        "compare_category_budgets",
        "probe_procurement",
    ] {
        assert_eq!(call(&client, name, json!({})).await.is_error, Some(true));
    }
    assert_eq!(
        call(&client, "analyze_awards", json!({"agency":"DICT"})).await.is_error,
        Some(true)
    );
    db::migrate().await?;
    assert_eq!(
        data(&client, "search_awards", json!({})).await,
        json!({"awards": [], "has_more": false})
    );
    for (name, args) in [
        ("search_live_notices", json!({"query":"  "})),
        ("list_live_awards", json!({"pages":4})),
        ("list_live_agencies", json!({"pages":0})),
        ("get_supplier_network", json!({"supplier":"  "})),
        ("get_supplier_network", json!({"supplier":"Unknown"})),
        ("get_supplier", json!({"name":"  "})),
        ("get_notice", json!({"ref_no":""})),
        ("search_notices", json!({"limit":0})),
        ("search_awards", json!({"limit":101})),
        ("find_repeat_awardees", json!({"min_count":1})),
        ("find_repeat_awardees", json!({"min_count":101})),
        ("find_repeat_awardees", json!({"limit":0})),
        ("compare_category_budgets", json!({"limit":101})),
        ("compare_category_budgets", json!({"category":"  "})),
        ("compare_category_budgets", json!({"category":"x".repeat(101)})),
        ("probe_procurement", json!({"query":"  "})),
        ("probe_procurement", json!({"agency":""})),
        ("probe_procurement", json!({"query":"x".repeat(101)})),
        ("probe_procurement", json!({"min_confidence":"critical"})),
        ("probe_procurement", json!({"max_findings":0})),
        ("probe_procurement", json!({"max_findings":101})),
        ("probe_procurement", json!({"repeat_min_count":1})),
        ("probe_procurement", json!({"split_gap_days":91})),
        ("probe_procurement", json!({"split_benchmark_php":1_000_000_001})),
        ("probe_procurement", json!({"unexpected":true})),
        ("analyze_awards", json!({"agency":" "})),
        ("analyze_awards", json!({"agency":"DICT","repeat_min_count":1})),
        ("analyze_awards", json!({"agency":"DICT","split_gap_days":91})),
        ("analyze_awards", json!({"agency":"DICT","split_benchmark_php":0})),
        ("analyze_awards", json!({"agency":"DICT","year":99})),
        ("analyze_notices", json!({"agency":"  "})),
        ("analyze_notices", json!({"agency":"Test","year":10000})),
        ("analyze_supplier", json!({"supplier":"  "})),
    ] {
        assert_eq!(call(&client, name, args).await.is_error, Some(true));
    }
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn live_opportunities_post_current_form_state_and_keep_partial_results(app: Application) {
    use laravel::http::client;

    let form = r#"<form action="?start">
        <input type="hidden" name="__VIEWSTATE" value="first+state">
        <input id="txtKeyword"><input id="btnSearch">
    </form>"#;
    let page = r#"<form action="?results">
        <input type="hidden" name="__VIEWSTATE" value="next-state">
        <input type="hidden" name="__EVENTVALIDATION" value="validation">
        <input id="txtKeyword" value="laptops">
        <div id="pgCtrlDetailedSearch"><span>17&nbsp;opportunities found</span></div>
        <table id="dgSearchResult"><tr class="GridItem">
            <td>1</td><td>15/07/2026</td><td>19/05/2027 10:30 AM</td>
            <td><a href="SplashBidNoticeAbstractUI.aspx?refID=001">Supply &amp; delivery</a>
                <span id="row_lblOrgAndBusCat">, Equipment ,Test Agency, Region 1</span></td>
        </tr></table>
        <a id="pager_numberPage_2" href="javascript:__doPostBack('pager$numberPage_2','')">2</a>
    </form>"#;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(form)
            .push(page)
            .push("<html>Unexpected page</html>"),
    );
    let client = connect(app).await;
    let result = data(&client, "search_live_notices", json!({"query":"laptops","pages":2})).await;
    assert_eq!(result["pages_read"], 1);
    assert_eq!(result["reported_total"], 17);
    assert_eq!(result["has_more"], true);
    let warning = result["warning"].as_str().unwrap();
    assert!(warning.contains("page 2"));
    assert!(warning.contains("advertised 17"));
    let notice = &result["records"][0];
    assert_eq!(notice["title"], "Supply & delivery");
    assert_eq!(notice["ref_no"], "001");
    assert_eq!(notice["agency"], "Test Agency, Region 1");
    assert_eq!(notice["closing"], "19/05/2027 10:30 AM");
    let requests = http.recorded();
    assert_eq!(requests.len(), 3);
    let search = std::str::from_utf8(requests[1].0.body()).unwrap();
    assert!(search.contains("txtKeyword=laptops") && search.contains("btnSearch=Search"));
    assert!(search.contains("__VIEWSTATE=first%2Bstate"));
    let next = std::str::from_utf8(requests[2].0.body()).unwrap();
    assert!(next.contains("__EVENTTARGET=pager%24numberPage_2"));
    assert!(next.contains("__VIEWSTATE=next-state") && next.contains("__EVENTVALIDATION=validation"));
    assert!(!next.contains("btnSearch"));
    client.cancel().await.unwrap();
}

#[laravel::test]
async fn live_awards_retry_once_and_distinguish_awards_for_one_reference(app: Application) {
    use laravel::http::client;

    let first = r#"<form action="?list">
        <input type="hidden" name="__VIEWSTATE" value="state">
        <div id="pgCtrlAwardNoticeSearch"><span>2&nbsp;award notices found</span></div>
        <table id="dgSearchResult"><tr class="GridItem">
            <td>1</td><td><a href="../R4/Award.html?RefID=002&amp;AwardID=1">Test</a></td><td>1,234.50</td>
        </tr></table>
        <a id="pager_numberPage_2" href="javascript:__doPostBack('pager$numberPage_2','')">2</a>
    </form>"#;
    let second = r#"<table id="dgSearchResult">
        <tr class="GridItem"><td>1</td><td><a href="../R4/Award.html?RefID=002&amp;AwardID=1">Test</a></td><td>1,234.50</td></tr>
        <tr class="GridAltItem"><td>2</td><td><a href="../R4/Award.html?RefID=002&amp;AwardID=2">Test</a></td><td></td></tr>
    </table>"#;
    let http = client::fake().with("*", client::sequence().push(503).push(first).push(second));
    let client = connect(app).await;
    let result = data(&client, "list_live_awards", json!({"pages":3})).await;
    http.assert_sent_count(3);
    assert_eq!(result["pages_read"], 2);
    assert_eq!(result["reported_total"], 2);
    assert!(result["warning"].is_null());
    assert_eq!(result["has_more"], false);
    assert_eq!(result["records"].as_array().unwrap().len(), 2);
    assert_eq!(result["records"][0]["amount_php"], "1,234.50");
    assert!(result["records"][1]["amount_php"].is_null());
    assert_eq!(
        result["records"][1]["url"],
        "https://notices.philgeps.gov.ph/GEPSNONPILOT/R4/Award.html?RefID=002&AwardID=2"
    );
    assert!(result["records"][0].get("supplier").is_none());
    client.cancel().await.unwrap();
}

const NOTICE: &str = r#"
    <span id="lblDisplayReferenceNo">001</span>
    <span id="lblDisplayTitle">Paper &amp; ink</span>
    <span id="lblDisplayProcuringEntity">Test Agency</span>
    <span id="lblDisplayProcureMode">Public Bidding</span>
    <span id="lblDisplayDatePublish">05/01/2026</span>
    <span id="lblDisplayCloseDateTime">16/01/2026 10:30 AM</span>
    <span id="Label34">PHP</span><span id="lblDisplayBudget">1,234.50</span>
    <span id="lblAbstractText">One<br>Two</span>"#;
const AWARD: &str = "https://notices.philgeps.gov.ph/GEPSNONPILOT/R4/R3_AwardNotice_AwardAbstract.html?RefID=001&LineItemID=1&OrgID=3&AwardID=7";
const BASIC: &str = r#"{"d":{"IsSuccessfull":true,"Value":[{"AwardStatus":"Posted"}]}}"#;
const INFO: &str = r#"{"d":{"IsSuccessfull":true,"Value":[{"RefID":"001","ApprovedBudget":null,"ProcurementMode":"Public Bidding"}]}}"#;
const ENTITY: &str = r#"{"d":{"IsSuccessfull":true,"Value":[{"OrgName":"Test Agency","Title":"Ink"}]}}"#;
const CONTRACT: &str =
    r#"{"d":{"IsSuccessfull":true,"Value":[{"ContractAmount":123.4500,"AwardDate":"21-Jan-2026"}]}}"#;
const SUPPLIER: &str = r#"{"d":{"IsSuccessfull":true,"Value":[{"OrgName":"Acme"}]}}"#;

#[laravel::test]
async fn live_details_do_not_write_and_reject_bad_identifiers(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    db::migrate().await?;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(NOTICE)
            .push(BASIC)
            .push(INFO)
            .push(ENTITY)
            .push(CONTRACT)
            .push(SUPPLIER)
            .push(NOTICE)
            .push(BASIC)
            .push(INFO),
    );
    let client = connect(app).await;
    for (name, args) in [
        ("get_live_notice", json!({"ref_no":"001&x=2"})),
        (
            "get_live_award",
            json!({"award_url":AWARD.replace("notices.philgeps.gov.ph","example.test")}),
        ),
        ("get_live_award", json!({"award_url":format!("{AWARD}&AwardID=8")})),
        ("refresh_procurement_data", json!({"ref_no":"001"})),
    ] {
        assert_eq!(call(&client, name, args).await.is_error, Some(true));
    }
    http.assert_sent_count(0);
    let notice = data(&client, "get_live_notice", json!({"ref_no":"001"})).await;
    assert_eq!(notice["title"], "Paper & ink");
    assert_eq!(notice["description"], "One\nTwo");
    assert_eq!(notice["closing_date"], "2026-01-16");
    assert_eq!(notice["approved_budget"], "1234.50");
    assert_eq!(notice["closing_display"], "16/01/2026 10:30 AM");
    let award = data(&client, "get_live_award", json!({"award_url":AWARD})).await;
    assert_eq!(award["url"], AWARD);
    assert_eq!(award["suppliers"], json!(["Acme"]));
    assert_eq!(award["award_date"], "2026-01-21");
    assert_eq!(award["award_amount"], "123.4500");
    assert!(award["approved_budget"].is_null());
    assert_eq!(
        call(&client, "get_live_notice", json!({"ref_no":"002"})).await.is_error,
        Some(true)
    );
    assert_eq!(
        call(
            &client,
            "get_live_award",
            json!({"award_url":AWARD.replace("001","002")})
        )
        .await
        .is_error,
        Some(true)
    );
    http.assert_sent_count(9);
    assert_eq!(
        data(&client, "get_data_status", json!({})).await,
        json!({"notices":0,"awards":0})
    );
    client.cancel().await.unwrap();
    Ok(())
}

fn writable() -> Application {
    app::testing::configure()
        .with_env("PROBID_ALLOW_REFRESH", "true")
        .create()
}

#[laravel::test(app = writable)]
async fn refresh_requires_migrations_and_preserves_documents(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(NOTICE)
            .push(BASIC)
            .push(INFO)
            .push(ENTITY)
            .push(CONTRACT)
            .push(SUPPLIER),
    );
    let client = connect(app).await;
    let args = json!({"ref_no":"001","award_url":AWARD});
    assert_eq!(
        call(&client, "refresh_procurement_data", args.clone()).await.is_error,
        Some(true)
    );
    db::migrate().await?;
    for invalid in [json!({}), json!({"ref_no":"002","award_url":AWARD})] {
        assert_eq!(
            call(&client, "refresh_procurement_data", invalid).await.is_error,
            Some(true)
        );
    }
    http.assert_sent_count(0);
    db::query!(r#"INSERT INTO notices (ref_no,title,agency,documents,scraped_at) VALUES ('001','Old','Test','["a.pdf"]','old')"#).insert().await?;
    db::query!("INSERT INTO awards (ref_no,project_title,agency,supplier,scraped_at) VALUES ('001','Other','Test','Other','old')").insert().await?;
    let result = data(&client, "refresh_procurement_data", args).await;
    assert_eq!(result["award"]["award_id"], "7");
    assert_eq!(
        data(&client, "get_data_status", json!({})).await,
        json!({"notices":1,"awards":2})
    );
    let notice = data(&client, "get_notice", json!({"ref_no":"001"})).await;
    assert_eq!(notice["notice"]["documents"], json!(["a.pdf"]));
    assert_eq!(notice["notice"]["title"], "Paper & ink");
    assert_eq!(notice["notice"]["notice_type"], "Public Bidding");
    assert_eq!(notice["notice"]["posted_date"], "2026-01-05");
    let hits = data(&client, "search_awards", json!({"supplier":"Acme"})).await;
    assert_eq!(hits["awards"][0]["award_amount"], "123.45");
    assert!(hits["awards"][0]["approved_budget"].is_null());
    http.assert_sent_count(6);
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test(app = writable)]
async fn refresh_rolls_back_notice_when_award_write_fails(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    db::migrate().await?;
    db::query!("CREATE TRIGGER reject_award BEFORE INSERT ON awards BEGIN SELECT RAISE(ABORT, 'test failure'); END")
        .statement()
        .await?;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(NOTICE)
            .push(BASIC)
            .push(INFO)
            .push(ENTITY)
            .push(CONTRACT)
            .push(SUPPLIER),
    );
    let client = connect(app).await;
    let result = call(
        &client,
        "refresh_procurement_data",
        json!({"ref_no":"001","award_url":AWARD}),
    )
    .await;
    assert_eq!(result.is_error, Some(true));
    http.assert_sent_count(6);
    assert_eq!(
        data(&client, "get_data_status", json!({})).await,
        json!({"notices":0,"awards":0})
    );
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn award_analysis_uses_distinct_references_and_keeps_source_evidence(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO awards (ref_no,agency,supplier,project_title,award_date,award_amount,url,scraped_at) VALUES
         ('001','DICT','Acme','Laptop purchase batch 1','2026-01-01',1400000,'https://example.test/001','2026-04-01'),
         ('002','DICT',' ACME ','Laptop purchase batch 2','2026-01-31',1999999.75,'https://example.test/002','2026-04-02'),
         ('003','DICT','acme','Laptop purchase batch 3','2026-02-01',NULL,NULL,'2026-04-03'),
         ('003','DICT','Other','Laptop purchase batch 3','2026-02-01',1500000,NULL,'2026-04-03'),
         ('004','DICT','','Laptop purchase','2026-02-02',2000000,NULL,'2026-04-04'),
         ('005','DICT','Other','Unrelated','2026-02-03',0,NULL,'2026-04-05'),
         ('006','DICT','Acme','Laptop purchase','2025-12-15',1600000,NULL,'2026-04-06'),
         ('007','DICT West','Acme','Laptop purchase','2026-01-10',1550000,NULL,'2026-04-07')"
    ).insert().await?;
    let client = connect(app).await;
    let report = data(&client, "analyze_awards", json!({"agency":"DICT","year":2026})).await;
    assert_eq!(report["rows_scanned"], 6);
    assert_eq!(report["distinct_references"], 5);
    assert_eq!(report["unnamed_supplier_rows"], 1);
    assert_eq!(report["split_candidates"], 2);
    assert_eq!(report["findings"].as_array().unwrap().len(), 2);
    let repeat = &report["findings"][0];
    assert_eq!(repeat["reason_code"], "R1");
    assert_eq!(repeat["supplier"], "Acme");
    assert_eq!(
        repeat["reference_share_pct"]
            .as_str()
            .unwrap()
            .parse::<laravel::numeric::Decimal>()?,
        60.into()
    );
    assert_eq!(repeat["evidence"]["reference_count"], 3);
    assert_eq!(repeat["evidence"]["positive_amount_count"], 2);
    assert_eq!(repeat["evidence"]["positive_amount_total_php"], "3399999.75");
    let split = &report["findings"][1];
    assert_eq!(split["reason_code"], "R3");
    assert_eq!(split["confidence"], "medium");
    assert_eq!(split["first_date"], "2026-01-01");
    assert_eq!(split["last_date"], "2026-01-31");
    assert_eq!(split["evidence"]["reference_count"], 2);
    let first = &split["evidence"]["sample"][0];
    assert_eq!(first["ref_no"], "001");
    assert_eq!(first["url"], "https://example.test/001");
    assert_eq!(first["scraped_at"], "2026-04-01");
    assert!(split["caveat"].as_str().unwrap().contains("legitimate"));
    assert!(split["follow_up"].as_str().unwrap().contains("§39"));
    let narrowed = data(
        &client,
        "analyze_awards",
        json!({"agency":"DICT","year":2026,"split_gap_days":29,"repeat_min_count":4}),
    )
    .await;
    assert_eq!(narrowed["findings"], json!([]));
    let empty = data(&client, "analyze_awards", json!({"agency":"DIC%"})).await;
    assert_eq!(empty["rows_scanned"], 0);
    assert_eq!(empty["findings"], json!([]));
    assert_eq!(data(&client, "get_data_status", json!({})).await["awards"], 8);
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn analysis_rejects_weak_split_evidence_and_preserves_missing_totals(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO awards (ref_no,agency,supplier,project_title,award_date,award_amount,scraped_at) VALUES
         ('1','Test','First','Laptop Purchase','2026-01-01',45000,'a'),
         ('2','Test','Second','Laptop Purchase','2026-02-01',48000,'b'),
         ('3','Test','Third','Laptop Purchase','2026-02-30',40000,'c'),
         ('4','Test','Fourth','','2026-01-10',40000,'d'),
         ('5','Test','Fifth','Office Furniture','2026-01-10',40000,'e'),
         ('6','Sparse','Vendor','A',NULL,0,'f'),
         ('7','Sparse','vendor','B',NULL,NULL,'g'),
         ('8','Sparse','Vendor','C',NULL,NULL,'h')"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    let report = data(
        &client,
        "analyze_awards",
        json!({"agency":"Test","split_benchmark_php":50000}),
    )
    .await;
    assert_eq!(report["split_candidates"], 3);
    assert_eq!(report["findings"], json!([]));
    let wider = data(
        &client,
        "analyze_awards",
        json!({"agency":"Test","split_benchmark_php":50000,"split_gap_days":31}),
    )
    .await;
    assert_eq!(wider["findings"][0]["reason_code"], "R3");
    let sparse = data(&client, "analyze_awards", json!({"agency":"Sparse"})).await;
    assert_eq!(sparse["findings"][0]["confidence"], "low");
    assert!(sparse["findings"][0]["evidence"]["positive_amount_total_php"].is_null());
    assert_eq!(sparse["findings"][0]["evidence"]["positive_amount_count"], 0);
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn award_analysis_never_uses_a_truncated_denominator(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "WITH RECURSIVE ids(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM ids WHERE n < 2001)
         INSERT INTO awards (ref_no, agency, supplier, project_title, award_date, scraped_at)
         SELECT n, 'Test', 'Vendor', 'Title', CASE WHEN n <= 10 THEN '2025-01-01' ELSE '2026-01-01' END, 'now' FROM ids"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    assert_eq!(
        call(&client, "analyze_awards", json!({"agency":"Test"})).await.is_error,
        Some(true)
    );
    let report = data(&client, "analyze_awards", json!({"agency":"Test","year":2025})).await;
    let evidence = &report["findings"][0]["evidence"];
    assert_eq!(evidence["reference_count"], 10);
    assert_eq!(evidence["sample"].as_array().unwrap().len(), 5);
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn analysis_near_budget_uses_inclusive_bounds_before_rounding(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO awards (ref_no,agency,supplier,project_title,award_amount,approved_budget,scraped_at) VALUES
        ('01','Test','Acme','A',985,1000,'now'),
        ('02','Test','ACME','B',990,1000,'now'),
        ('03','Test',' acme ','C',1000,1000,'now'),
        ('04','Test','Acme','D',984.99,1000,'now'),
        ('05','Test','Acme','E',1000.01,1000,'now'),
        ('06','Test','Acme','F',1000,0,'now'),
        ('07','Test','Acme','G',1000,NULL,'now'),
        ('08','Test','Acme','H',999,1000,'now'),
        ('08','Test','Other','H',999,1000,'now'),
        ('09','Test','   ','I',999,1000,'now')"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    let report = data(
        &client,
        "analyze_awards",
        json!({"agency":"Test","repeat_min_count":10}),
    )
    .await;
    assert_eq!(report["comparable_budget_count"], 5);
    assert_eq!(report["findings"].as_array().unwrap().len(), 1);
    let near = &report["findings"][0];
    assert_eq!(near["reason_code"], "R2");
    assert_eq!(near["comparable_count"], 5);
    assert_eq!(near["evidence"]["reference_count"], 3);
    assert_eq!(near["evidence"]["positive_amount_total_php"], "2975");
    assert_eq!(near["average_utilization_pct"], "99.17");
    assert_eq!(near["evidence"]["sample"][0]["ref_no"], "01");
    assert_eq!(report["limitations"][0]["reason_code"], "R8");
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn analysis_notice_modes_and_spreads_respect_scope_and_nulls(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO notices (ref_no,title,agency,posted_date,notice_type,category,approved_budget,url,scraped_at) VALUES
        ('01','A','Town','2026-01-01','Bidding','Paper',100,'https://example.test/01','a'),
        ('02','B','Town','2026-01-02',' bidding ',' PAPER ',300,'https://example.test/02','b'),
        ('03','C','Town','2026-01-03','Bidding','Paper',0,'','c'),
        ('04','D','Town','2026-01-04','Bidding','Paper',NULL,'','d'),
        ('05','E','Town','2026-01-05','Bidding','Ink',100,'','e'),
        ('06','F','Town','2026-01-06','Bidding','Ink',299.99,'','f'),
        ('07','G','Town','2026-01-07','Bidding',NULL,10,'','g'),
        ('08','H','Town','2026-01-08','Bidding','',5000,'','h'),
        ('09','I','Town','2026-01-09','Other','',0,'','i'),
        ('10','J','Town','2026-01-10','Other','',0,'','j'),
        ('11','K','Town','2026-01-11',' unknown ','',0,'','k'),
        ('12','L','Town','2026-01-12',NULL,'',0,'','l'),
        ('13','M','Town','2025-01-01','Other','Paper',9999,'','m'),
        ('14','N','Town West','2026-01-01','Other','Paper',9999,'','n')"
    ).insert().await?;
    let client = connect(app).await;
    let report = data(&client, "analyze_notices", json!({"agency":"Town","year":2026})).await;
    assert_eq!(report["rows_scanned"], 12);
    assert_eq!(report["known_mode_count"], 10);
    assert_eq!(report["categorized_positive_budget_count"], 4);
    assert_eq!(report["comparable_categories"], 2);
    assert_eq!(report["limitations"], json!([]));
    assert_eq!(report["findings"].as_array().unwrap().len(), 2);
    let mode = &report["findings"][0];
    assert_eq!(mode["reason_code"], "R4");
    assert_eq!(mode["mode_count"], 8);
    assert_eq!(mode["sample"].as_array().unwrap().len(), 5);
    let spread = &report["findings"][1];
    assert_eq!(spread["reason_code"], "R5");
    assert_eq!(spread["sample_count"], 2);
    assert_eq!(spread["lowest"]["ref_no"], "01");
    assert_eq!(spread["highest"]["url"], "https://example.test/02");
    assert_eq!(spread["highest"]["scraped_at"], "b");
    let all = data(&client, "analyze_notices", json!({"agency":"Town"})).await;
    assert_eq!(all["findings"].as_array().unwrap().len(), 1);
    assert_eq!(all["findings"][0]["reason_code"], "R5");
    let sparse = data(&client, "analyze_notices", json!({"agency":"Town West"})).await;
    assert_eq!(sparse["findings"], json!([]));
    assert_eq!(sparse["limitations"][0]["reason_code"], "R7");
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn analysis_supplier_requires_complete_agency_names_across_the_cache(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO awards (ref_no,agency,supplier,project_title,award_date,scraped_at) VALUES
        ('01','Town','Acme','A','2026-01-01','a'),
        ('02','Town','ACME','B','2026-01-02','b'),
        ('03','Town',' acme ','C','2026-01-03','c'),
        ('04','Other','Acme Supplies','D','2026-01-04','d')"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    let args = json!({"supplier":"Acme"});
    let report = data(&client, "analyze_supplier", args.clone()).await;
    assert_eq!(report["rows_scanned"], 3);
    assert_eq!(report["findings"][0]["reason_code"], "R6");
    assert_eq!(report["findings"][0]["agency"], "Town");
    assert_eq!(report["findings"][0]["evidence"]["reference_count"], 3);
    assert_eq!(report["limitations"][0]["reason_code"], "R7");
    assert_eq!(report["limitations"][1]["reason_code"], "R8");
    db::query!(
        "INSERT INTO awards (ref_no,agency,supplier,project_title,award_date,scraped_at)
               VALUES ('05','','Acme','Older','2024-01-01','e')"
    )
    .insert()
    .await?;
    let unknown = data(&client, "analyze_supplier", args.clone()).await;
    assert_eq!(unknown["missing_agency_rows"], 1);
    assert_eq!(unknown["findings"], json!([]));
    db::query!("UPDATE awards SET agency='Other' WHERE ref_no='05'")
        .update()
        .await?;
    let other = data(&client, "analyze_supplier", args).await;
    assert_eq!(other["known_agencies"], 2);
    assert_eq!(other["findings"], json!([]));
    assert_eq!(
        data(&client, "analyze_supplier", json!({"supplier":"Ac%"})).await["rows_scanned"],
        0
    );
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn cached_notice_search_and_detail(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        r#"INSERT INTO notices (ref_no, title, agency, posted_date, category, description, documents, approved_budget, url, scraped_at)
           VALUES ('001', 'Test', 'Agency A', '2025-12-02', 'Equipment', 'Laptop 100%', '["a.pdf"]', 123.45, 'https://example.test/001', '2026-01-01'),
                  ('002', 'Other', 'Agency A', '2025-12-01', 'Laptops', '', 'invalid', NULL, '', '2026-01-01'),
                  ('003', 'Laptop', 'Agency B', '2025-12-03', '', '', '[]', NULL, '', '2026-01-01')"#
    ).insert().await?;
    let client = connect(app).await;
    let status = data(&client, "get_data_status", json!({})).await;
    assert_eq!(status, json!({"notices": 3, "awards": 0}));
    let hits = data(
        &client,
        "search_notices",
        json!({"query":"laptop", "agency":"agency a", "limit":1}),
    )
    .await;
    assert_eq!(hits["has_more"], true);
    let notice = &hits["notices"][0];
    assert_eq!(notice["ref_no"], "001");
    assert_eq!(notice["approved_budget"], "123.45");
    assert_eq!(notice["documents"], json!(["a.pdf"]));
    assert_eq!(notice["url"], "https://example.test/001");
    assert_eq!(notice["scraped_at"], "2026-01-01");
    let literal = data(&client, "search_notices", json!({"query":"%"})).await;
    assert_eq!(literal["notices"].as_array().unwrap().len(), 1);
    let detail = data(&client, "get_notice", json!({"ref_no":"002"})).await;
    assert_eq!(detail["notice"]["ref_no"], "002");
    assert!(detail["notice"]["documents"].is_null());
    assert_eq!(
        data(&client, "get_notice", json!({"ref_no":"2"})).await,
        json!({"notice":null})
    );
    client.cancel().await.unwrap();
    Ok(())
}

#[laravel::test]
async fn award_filters_and_profiles_count_all_matches_before_limiting(app: Application) -> laravel::Result<()> {
    db::migrate().await?;
    db::query!(
        "INSERT INTO awards (ref_no, project_title, agency, supplier, award_amount, award_date, scraped_at)
         VALUES ('01', 'Fixture', 'Agency A', 'First', 12.50, '2026-01-02', '2026-01-04'),
                ('01', 'Fixture', 'Agency A', 'Second', 25, '2026-01-02', '2026-01-04'),
                ('02', 'Fixture', 'Agency B', 'First', NULL, '2026-01-03', '2026-01-04')"
    )
    .insert()
    .await?;
    let client = connect(app).await;
    let hits = data(
        &client,
        "search_awards",
        json!({"agency":"agency a", "supplier":"firs"}),
    )
    .await;
    assert_eq!(hits["awards"].as_array().unwrap().len(), 1);
    assert_eq!(hits["awards"][0]["supplier"], "First");
    let hits = data(&client, "search_awards", json!({"limit":1})).await;
    assert_eq!(hits["has_more"], true);
    assert_eq!(hits["awards"][0]["ref_no"], "02");
    let agency = data(&client, "get_agency", json!({"name":"Agency A", "limit":1})).await;
    assert_eq!(agency["awards"].as_array().unwrap().len(), 1);
    assert_eq!(agency["stats"]["total_awards"], 2);
    assert_eq!(agency["stats"]["total_value"], "37.5");
    assert_eq!(agency["stats"]["supplier_count"], 2);
    assert_eq!(agency["top_suppliers"][0]["supplier"], "Second");
    let supplier = data(&client, "get_supplier", json!({"name":"first", "limit":1})).await;
    assert_eq!(supplier["agencies"], json!(["Agency A", "Agency B"]));
    assert_eq!(supplier["stats"]["amounts_recorded"], 1);
    assert_eq!(supplier["stats"]["total_awards"], 2);
    assert_eq!(supplier["awards"][0]["ref_no"], "02");
    let empty = data(&client, "get_agency", json!({"name":"Absent"})).await;
    assert_eq!(empty["stats"]["total_awards"], 0);
    assert!(empty["stats"]["total_value"].is_null());
    client.cancel().await.unwrap();
    Ok(())
}
