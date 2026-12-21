use std::collections::BTreeMap;

use reqwest::Url;
use scraper::{ElementRef, Html, Selector};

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
    fields.insert("txtKeyword".into(), keyword.into());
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
    pub next: Option<Postback>,
}

pub(super) fn parse<T>(
    html: &str,
    endpoint: &Url,
    keyword: &str,
    page: u8,
    parse_row: fn(&[ElementRef<'_>], String, String, String) -> Option<T>,
) -> Result<Page<T>, String> {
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
        let item = parse_row(&cells, ref_no, title, url.to_string()).ok_or("Unexpected PhilGEPS listing columns.")?;
        rows.push((url.into(), item));
    }
    if rows.is_empty() && !doc.select(&select("#lblNoRecords")).any(|n| !text(n).is_empty()) {
        return Err("Unrecognized PhilGEPS results page.".into());
    }

    // Next advances a group of pages on WebForms. Use the numbered link for the very next page.
    let number = page + 1;
    let pager = select(&format!("a[id$='_numberPage_{number}'][href]"));
    let next = if let Some(link) = doc.select(&pager).next() {
        let target = link
            .attr("href")
            .unwrap()
            .strip_prefix("javascript:__doPostBack('")
            .and_then(|s| s.strip_suffix("','')"))
            .ok_or("Unexpected PhilGEPS pagination control.")?;
        Some(postback(&doc, endpoint, keyword, target)?)
    } else {
        None
    };
    Ok(Page { rows, next })
}
