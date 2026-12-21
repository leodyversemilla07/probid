use app::routes::mcp::Server;
use laravel::{Application, db};
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::{RoleClient, ServiceExt, service::RunningService};
use serde_json::{Value, json};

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
        "search_notices",
        "get_notice",
        "search_awards",
        "get_agency",
        "get_supplier",
    ] {
        let tool = tools.iter().find(|tool| tool.name == name).unwrap();
        assert_eq!(tool.annotations.as_ref().unwrap().read_only_hint, Some(true));
        assert!(tool.output_schema.is_some());
    }
    assert_eq!(
        data(&client, "get_data_status", json!({})).await,
        json!({"notices": null, "awards": null})
    );
    for name in ["search_notices", "search_awards"] {
        assert_eq!(call(&client, name, json!({})).await.is_error, Some(true));
    }
    db::migrate().await?;
    assert_eq!(
        data(&client, "search_awards", json!({})).await,
        json!({"awards": [], "has_more": false})
    );
    for (name, args) in [
        ("search_live_notices", json!({"query":"  "})),
        ("list_live_awards", json!({"pages":4})),
        ("get_supplier", json!({"name":"  "})),
        ("get_notice", json!({"ref_no":""})),
        ("search_notices", json!({"limit":0})),
        ("search_awards", json!({"limit":101})),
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
    assert!(result["warning"].as_str().unwrap().contains("page 2"));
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
