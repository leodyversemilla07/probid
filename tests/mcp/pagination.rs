use laravel::Application;
use laravel::http::client;
use serde_json::json;

use super::{call, connect, data};

const DIRECTORY: &str = r#"<form action="?type=agency">
    <input type="hidden" name="__VIEWSTATE" value="state-agency">
    <div id="pgCtrlOpp"><span>3&nbsp;agencies found</span>
    <select id="pgCtrlOpp_pageDropDownList" name="pgCtrlOpp$pageDropDownList">
        <option value="1">1</option><option value="3">2</option>
    </select></div>
    <table id="dgSearchAgencyResult">
        <tr class="GridItem"><td>1</td><td>Agency &amp; Office</td><td><a>4</a></td></tr>
        <tr class="GridAltItem"><td>2</td><td>School</td><td>0</td></tr>
    </table></form>"#;

#[laravel::test]
async fn agency_directory_follows_first_rank_dropdown_and_accepts_single_pages(app: Application) {
    let last = r#"<table id="dgSearchAgencyResult">
        <tr class="GridItem"><td>3</td><td>Town</td><td>1</td></tr></table>"#;
    let http = client::fake().with("*", client::sequence().push(DIRECTORY).push(last));
    let client = connect(app).await;
    let result = data(&client, "list_live_agencies", json!({"pages":3})).await;
    assert_eq!(result["reported_total"], 3);
    assert_eq!(result["pages_read"], 2);
    assert_eq!(result["has_more"], false);
    assert!(result["warning"].is_null());
    assert_eq!(
        result["records"],
        json!([
            {"rank":1,"name":"Agency & Office","opportunity_count":4},
            {"rank":2,"name":"School","opportunity_count":0},
            {"rank":3,"name":"Town","opportunity_count":1}
        ])
    );
    let requests = http.recorded();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].0.url().to_string().contains("type=agency"));
    let body = std::str::from_utf8(requests[1].0.body()).unwrap();
    assert!(body.contains("__EVENTTARGET=pgCtrlOpp%24pageDropDownList"));
    assert!(body.contains("pgCtrlOpp%24pageDropDownList=3"));
    assert!(body.contains("__VIEWSTATE=state-agency"));
    client.cancel().await.unwrap();
}

#[laravel::test]
async fn agency_directory_rejects_repeated_pages_and_unrecognized_responses(app: Application) {
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(DIRECTORY)
            .push(DIRECTORY)
            .push("<html>maintenance</html>"),
    );
    let client = connect(app).await;
    let partial = data(&client, "list_live_agencies", json!({"pages":2})).await;
    assert_eq!(partial["pages_read"], 1);
    assert_eq!(partial["has_more"], true);
    assert_eq!(partial["records"].as_array().unwrap().len(), 2);
    assert!(partial["warning"].as_str().unwrap().contains("Unexpected agency rank"));
    assert_eq!(
        call(&client, "list_live_agencies", json!({})).await.is_error,
        Some(true)
    );
    assert_eq!(http.recorded().len(), 3);
    client.cancel().await.unwrap();
}

#[laravel::test]
async fn agency_directory_requires_an_explicit_empty_result(app: Application) {
    let headers = r#"<table id="dgSearchAgencyResult"><tr class="GridHeader"><td>Agency</td></tr></table>"#;
    let wrong = r#"<span id="lblNoRecords">No award notices found</span>"#;
    let empty = r#"<span id="lblNoRecords">No agencies found.</span>"#;
    let http = client::fake().with("*", client::sequence().push(wrong).push(headers).push(empty));
    let client = connect(app).await;
    assert_eq!(
        call(&client, "list_live_agencies", json!({})).await.is_error,
        Some(true)
    );
    let result = data(&client, "list_live_agencies", json!({})).await;
    assert_eq!(result["records"], json!([]));
    assert_eq!(result["reported_total"], 0);
    assert_eq!(http.recorded().len(), 3);
    client.cancel().await.unwrap();
}

const FORM: &str = r#"<form action="?start">
    <input type="hidden" name="__VIEWSTATE" value="start">
    <input id="txtKeyword"><input id="btnSearch">
</form>"#;

const FIRST: &str = r#"<form action="?results">
    <input type="hidden" name="__VIEWSTATE" value="first-state">
    <input id="txtKeyword" value="construction">
    <div id="pgCtrlDetailedSearch"><span>2&nbsp;opportunities found</span>
        <a disabled="disabled" id="pager_numberPage_1">1</a>
        <a id="pager_numberPage_2" href="javascript:__doPostBack(&#39;pager$numberPage_2&#39;,&#39;&#39;)">2</a>
    </div>
    <table id="dgSearchResult"><tr class="GridItem">
        <td>1</td><td>01/01/2026</td><td>31/12/2026</td>
        <td><a href="Notice.aspx?refID=001&amp;highlight=true">First</a></td>
    </tr></table>
</form>"#;

// PhilGEPS can echo the keyword and render the table headings without a result count
// or an explicit no-match message, including when a previous page promised more rows.
const HEADERS: &str = r#"<input id="txtKeyword" value="construction">
    <table id="pgCtrlDetailedSearch"></table>
    <table id="dgSearchResult"><tr class="GridHeader">
        <td></td><td>Publish</td><td>Closing</td><td>Title</td>
    </tr></table>"#;

const SECOND: &str = r#"<input id="txtKeyword" value="construction">
    <a id="pager_numberPage_2" disabled="disabled">2</a>
    <table id="dgSearchResult"><tr class="GridItem">
        <td>1</td><td></td><td></td><td><a href="Notice.aspx?refID=001">First again</a></td>
    </tr><tr class="GridAltItem">
        <td>2</td><td></td><td></td><td><a href="Notice.aspx?refID=002">Second</a></td>
    </tr></table>"#;

#[laravel::test]
async fn retries_the_same_numbered_postback_and_deduplicates_notice_references(app: Application) {
    let http = client::fake().with(
        "*",
        client::sequence().push(FORM).push(FIRST).push(HEADERS).push(SECOND),
    );
    let client = connect(app).await;
    let result = data(
        &client,
        "search_live_notices",
        json!({"query":"construction","pages":3}),
    )
    .await;
    assert_eq!(result["pages_read"], 2);
    assert_eq!(result["reported_total"], 2);
    assert_eq!(result["has_more"], false);
    assert!(result["warning"].is_null());
    assert_eq!(result["records"].as_array().unwrap().len(), 2);
    assert_eq!(result["records"][0]["title"], "First");
    assert_eq!(result["records"][1]["ref_no"], "002");
    let requests = http.recorded();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[2].0.body(), requests[3].0.body());
    let retry = std::str::from_utf8(requests[3].0.body()).unwrap();
    assert!(retry.contains("__EVENTTARGET=pager%24numberPage_2") && retry.contains("__VIEWSTATE=first-state"));
    client.cancel().await.unwrap();
}

#[laravel::test]
async fn header_only_is_not_a_confirmed_empty_search(app: Application) {
    let empty = r#"<input id="txtKeyword" value="construction"><span id="lblNoRecords">No opportunities found</span>"#;
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(FORM)
            .push(FIRST)
            .push(HEADERS)
            .push(HEADERS)
            .push(FORM)
            .push(503)
            .push(HEADERS)
            .push(FORM)
            .push(empty),
    );
    let client = connect(app).await;
    let args = json!({"query":"construction","pages":2});
    let partial = data(&client, "search_live_notices", args.clone()).await;
    assert_eq!(partial["pages_read"], 1);
    assert_eq!(partial["has_more"], true);
    assert_eq!(partial["records"].as_array().unwrap().len(), 1);
    assert!(partial["warning"].as_str().unwrap().contains("only column headings"));
    http.assert_sent_count(4);
    // The HTTP status retry and the incomplete-page retry share one budget.
    assert_eq!(
        call(&client, "search_live_notices", args.clone()).await.is_error,
        Some(true)
    );
    http.assert_sent_count(7);
    let confirmed = data(&client, "search_live_notices", args).await;
    assert_eq!(confirmed["records"], json!([]));
    assert_eq!(confirmed["reported_total"], 0);
    assert!(confirmed["warning"].is_null());
    http.assert_sent_count(9);
    client.cancel().await.unwrap();
}

#[laravel::test]
async fn inconsistent_pagers_do_not_lose_valid_rows_or_claim_complete_coverage(app: Application) {
    let broken = FIRST.replace("?results", "https://example.test/wrong");
    let no_link = FIRST.replace("id=\"pager_numberPage_2\"", "id=\"unexpected\"");
    let http = client::fake().with(
        "*",
        client::sequence()
            .push(FORM)
            .push(broken)
            .push(FORM)
            .push(no_link)
            .push(FORM)
            .push(FIRST)
            .push(FIRST),
    );
    let client = connect(app).await;
    for expected in ["destination", "advertised 2", "requested page 2"] {
        let result = data(
            &client,
            "search_live_notices",
            json!({"query":"construction","pages":2}),
        )
        .await;
        assert_eq!(result["pages_read"], 1);
        assert_eq!(result["records"][0]["ref_no"], "001");
        assert!(result["warning"].as_str().unwrap().contains(expected));
    }
    http.assert_sent_count(7);
    client.cancel().await.unwrap();
}
