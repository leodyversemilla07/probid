use std::collections::BTreeMap;

use reqwest::Url;
use scraper::{ElementRef, Html, Selector};

use super::AgencyListing;
use super::client::Postback;

pub(super) fn select(css: &str) -> Selector {
    Selector::parse(css).expect("valid internal PhilGEPS selector")
}

pub(super) fn text(node: ElementRef<'_>) -> String {
    node.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

// The form action changes after Search. Only allow query-string changes on our fixed endpoint.
fn postback(doc: &Html, endpoint: &Url, keyword: &str, target: &str) -> Result<Postback, String> {
    let form = doc
        .select(&select("form[action]"))
        .next()
        .ok_or("Missing PhilGEPS form.")?;
    let action = endpoint
        .join(form.attr("action").unwrap())
        .map_err(|_| "Invalid form URL.")?;
    if action.origin() != endpoint.origin()
        || action.path() != endpoint.path()
        || !action.username().is_empty()
        || action.password().is_some()
    {
        return Err("Unexpected PhilGEPS form destination.".into());
    }
    let mut fields: BTreeMap<String, String> = form
        .select(&select("input[type=hidden][name]"))
        .map(|item| {
            (
                item.attr("name").unwrap().to_string(),
                item.attr("value").unwrap_or_default().to_string(),
            )
        })
        .collect();
    if !fields.contains_key("__VIEWSTATE") {
        return Err("Missing PhilGEPS form state.".into());
    }
    fields.insert("__EVENTTARGET".into(), target.into());
    fields.insert("__EVENTARGUMENT".into(), String::new());
    if !keyword.is_empty() {
        fields.insert("txtKeyword".into(), keyword.into());
    }
    Ok(Postback {
        url: action.into(),
        fields,
    })
}

pub(super) fn search_form(html: &str, endpoint: &Url, keyword: &str) -> Result<Postback, String> {
    let doc = Html::parse_document(html);
    if doc.select(&select("#txtKeyword")).next().is_none() || doc.select(&select("#btnSearch")).next().is_none() {
        return Err("Missing PhilGEPS keyword search controls.".into());
    }
    let mut post = postback(&doc, endpoint, keyword, "")?;
    post.fields.insert("btnSearch".into(), "Search".into());
    Ok(post)
}

pub(super) struct Page<T> {
    pub rows: Vec<(String, T)>,
    pub reported_total: Option<usize>,
    // A broken pager must not discard the valid records on this page.
    pub next: Result<Option<Postback>, String>,
}

fn reported_total(doc: &Html) -> Option<usize> {
    doc.select(&select(
        "#pgCtrlDetailedSearch span, #pgCtrlAwardNoticeSearch span, #pgCtrlOpp span",
    ))
    .find_map(|node| {
        let value = text(node);
        let (number, label) = value.split_once(' ')?;
        match label {
            "opportunities found"
            | "opportunity found"
            | "award notices found"
            | "award notice found"
            | "agencies found"
            | "agency found" => number.replace(',', "").parse().ok(),
            _ => None,
        }
    })
}

fn empty_page<T>(
    doc: &Html,
    total: Option<usize>,
    grid_selector: &str,
    no_matches: &str,
) -> Result<Option<Page<T>>, String> {
    let message = doc.select(&select("#lblNoRecords")).next().map(text);
    let confirmed = message.as_deref().is_some_and(|s| {
        let label = s.trim_end_matches('.');
        label.eq_ignore_ascii_case(no_matches) || label.eq_ignore_ascii_case("no records found")
    });
    if confirmed && total.is_none_or(|n| n == 0) {
        return Ok(Some(Page {
            rows: Vec::new(),
            reported_total: Some(0),
            next: Ok(None),
        }));
    }
    // A successful HTTP response can carry just the grid headings, with no
    // no-results message. Only this recognized incomplete layout is retryable.
    let grid_rows = select(grid_selector);
    let mut grid = doc.select(&grid_rows);
    if message.is_none()
        && grid
            .next()
            .is_some_and(|row| row.value().classes().any(|c| c == "GridHeader"))
        && grid.next().is_none()
    {
        return Ok(None);
    }
    Err("Unrecognized PhilGEPS results page.".into())
}

pub(super) fn agencies(
    html: &str,
    endpoint: &Url,
    page: u8,
    first_rank: usize,
) -> Result<Option<Page<AgencyListing>>, String> {
    let doc = Html::parse_document(html);
    let mut rows = Vec::new();
    for row in doc.select(&select(
        "#dgSearchAgencyResult tr.GridItem, #dgSearchAgencyResult tr.GridAltItem",
    )) {
        let cells: Vec<_> = row
            .child_elements()
            .filter(|c| c.value().name() == "td")
            .map(text)
            .collect();
        let [rank, name, count] = cells.as_slice() else {
            return Err("Unexpected PhilGEPS agency columns.".into());
        };
        let rank = rank.parse::<usize>().map_err(|_| "Invalid PhilGEPS agency rank.")?;
        if rank != first_rank + rows.len() {
            return Err(format!("Unexpected agency rank {rank} on page {page}."));
        }
        if name.is_empty() || name.eq_ignore_ascii_case("agency") {
            return Err("Missing PhilGEPS agency name.".into());
        }
        let opportunity_count = count.parse().map_err(|_| "Invalid PhilGEPS opportunity count.")?;
        rows.push((
            rank.to_string(),
            AgencyListing {
                rank,
                name: name.clone(),
                opportunity_count,
            },
        ));
    }
    let total = reported_total(&doc);
    if rows.is_empty() {
        return empty_page(&doc, total, "#dgSearchAgencyResult tr", "no agencies found");
    }
    let next = agency_postback(&doc, endpoint, page, first_rank + rows.len());
    Ok(Some(Page {
        rows,
        reported_total: total,
        next,
    }))
}

// Unlike notice links, the directory dropdown posts the first rank of the next page.
fn agency_postback(doc: &Html, endpoint: &Url, page: u8, next_rank: usize) -> Result<Option<Postback>, String> {
    let Some(pager) = doc.select(&select("select#pgCtrlOpp_pageDropDownList")).next() else {
        return Ok(None);
    };
    let Some(option) = pager.select(&select("option")).nth(usize::from(page)) else {
        return Ok(None);
    };
    let value = option.attr("value").ok_or("Missing agency page value.")?;
    if value.parse::<usize>().ok() != Some(next_rank) {
        return Err("Unexpected first rank in PhilGEPS agency pager.".into());
    }
    let target = pager
        .attr("name")
        .filter(|name| {
            matches!(
                *name,
                "pgCtrlOpp$pageDropDownList" | "pgCtrlOpp:pageDropDownList" | "pgCtrlOpp_pageDropDownList"
            )
        })
        .ok_or("Unexpected PhilGEPS agency pagination control.")?;
    let mut post = postback(doc, endpoint, "", target)?;
    post.fields.insert(target.into(), value.into());
    Ok(Some(post))
}

fn next_page(doc: &Html, endpoint: &Url, keyword: &str, page: u8) -> Result<Option<Postback>, String> {
    // Next advances a group of pages on WebForms, not necessarily the next page.
    let pager = select(&format!("a[id$='_numberPage_{}']", page + 1));
    let Some(link) = doc.select(&pager).next() else {
        return Ok(None);
    };
    let target = link
        .attr("href")
        .and_then(|s| s.strip_prefix("javascript:__doPostBack('"))
        .and_then(|s| s.strip_suffix("','')"))
        .filter(|target| !target.is_empty())
        .ok_or("Unexpected PhilGEPS pagination control.")?;
    postback(doc, endpoint, keyword, target).map(Some)
}

pub(super) fn parse<T>(
    html: &str,
    endpoint: &Url,
    keyword: &str,
    page: u8,
    parse_row: fn(&[ElementRef<'_>], String, String, String) -> Option<T>,
) -> Result<Option<Page<T>>, String> {
    let doc = Html::parse_document(html);
    if !keyword.is_empty()
        && doc
            .select(&select("#txtKeyword"))
            .next()
            .and_then(|field| field.attr("value"))
            != Some(keyword)
    {
        return Err("PhilGEPS did not confirm the requested keyword.".into());
    }
    if let Some(current) = doc.select(&select("a[id*='_numberPage_'][disabled]")).next()
        && text(current).parse::<u8>().ok() != Some(page)
    {
        return Err(format!("PhilGEPS did not return the requested page {page}."));
    }
    let mut rows = Vec::new();
    let link = select("a[href]");
    for row in doc.select(&select("#dgSearchResult tr.GridItem, #dgSearchResult tr.GridAltItem")) {
        let cells: Vec<_> = row
            .child_elements()
            .filter(|cell| cell.value().name() == "td")
            .collect();
        let anchor = row.select(&link).next().ok_or("Missing PhilGEPS result link.")?;
        let url = endpoint
            .join(anchor.attr("href").unwrap())
            .map_err(|_| "Invalid result link.")?;
        if url.origin() != endpoint.origin() || !url.username().is_empty() || url.password().is_some() {
            return Err("Unexpected PhilGEPS result destination.".into());
        }
        let ref_no = url
            .query_pairs()
            .find(|(key, _)| key.eq_ignore_ascii_case("refID"))
            .map(|(_, value)| value.into_owned())
            .filter(|value| !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()))
            .ok_or("Missing PhilGEPS reference number.")?;
        let title = text(anchor);
        if title.is_empty() {
            return Err("Empty PhilGEPS listing title.".into());
        }
        // Notice links can vary by highlight/query flags. Awards under one reference
        // may represent different contracts, so retain their full URLs as keys.
        let key = if keyword.is_empty() {
            url.to_string()
        } else {
            ref_no.clone()
        };
        let item = parse_row(&cells, ref_no, title, url.into()).ok_or("Unexpected PhilGEPS listing columns.")?;
        rows.push((key, item));
    }

    let total = reported_total(&doc);
    if rows.is_empty() {
        let no_matches = if keyword.is_empty() {
            "no award notices found"
        } else {
            "no opportunities found"
        };
        return empty_page(&doc, total, "#dgSearchResult tr", no_matches);
    }

    Ok(Some(Page {
        rows,
        reported_total: total,
        next: next_page(&doc, endpoint, keyword, page),
    }))
}
