use laravel::Application;
use laravel::http::client;
use rmcp::ServiceError;
use rmcp::model::{ContentBlock, GetPromptRequestParams, ReadResourceRequestParams, ResourceContents, Role};
use serde_json::json;

use super::{Client, connect};

const ACT: &str = "probid://law/ra-12009";
const IRR: &str = "probid://law/ra-12009-irr";

async fn read(client: &Client, expected: &str) -> String {
    let result = client
        .read_resource(ReadResourceRequestParams::new(expected))
        .await
        .unwrap();
    assert_eq!(result.contents.len(), 1);
    let ResourceContents::TextResourceContents {
        uri, mime_type, text, ..
    } = result.contents.into_iter().next().unwrap()
    else {
        panic!("Expected a Markdown resource");
    };
    assert_eq!(uri, expected);
    assert_eq!(mime_type.as_deref(), Some("text/markdown"));
    text
}

#[laravel::test]
async fn resources_preserve_sources_and_section_boundaries(app: Application) {
    let http = client::fake();
    let client = connect(app).await;
    assert!(client.peer_info().unwrap().capabilities.resources.is_some());
    let resources = client.list_all_resources().await.unwrap();
    let templates = client.list_all_resource_templates().await.unwrap();
    assert_eq!(resources.len(), 2);
    assert_eq!(templates.len(), 2);
    for (base, snapshot) in [
        (ACT, include_str!("../../docs/ra-12009.md")),
        (IRR, include_str!("../../docs/ra-12009-irr.md")),
    ] {
        let doc = resources.iter().find(|resource| resource.uri == base).unwrap();
        assert_eq!(doc.size, Some(snapshot.len() as u64));
        assert_eq!(doc.mime_type.as_deref(), Some("text/markdown"));
        assert_eq!(read(&client, base).await, snapshot);
        assert!(
            templates
                .iter()
                .any(|t| t.uri_template == format!("{base}/section/{{number}}"))
        );
        let (source, _) = snapshot.split_once("\n---").unwrap();
        let mut previous_end = 0;
        for number in 1..=117 {
            let text = read(&client, &format!("{base}/section/{number}")).await;
            assert!(text.starts_with(source.trim_end()));
            let (_, body) = text.split_once("---\n\n").unwrap();
            let heading = match (base, number) {
                (IRR, 41) => "SECTION 41. ".to_owned(),
                (IRR, 110) => "SEC. 110. ".to_owned(),
                _ => format!("### Section {number}. "),
            };
            assert!(body.starts_with(&heading), "{base} section {number}");
            assert!(!body.contains("\n## "));
            let start = snapshot.find(body.trim_end()).unwrap();
            assert!(start >= previous_end, "Overlapping {base} sections at {number}");
            previous_end = start + body.trim_end().len();
            if base == IRR {
                match number {
                    30 => assert!(body.contains("Section 30.2 within")),
                    39 => assert!(body.contains("#### 39.2")),
                    54 => assert!(body.contains("Section 52.1(b)")),
                    110 => assert!(body.contains("Joint Congressional Oversight Committee")),
                    _ => {}
                }
            }
        }
    }
    for uri in [
        "file:///etc/passwd",
        "probid://law/ra-9184",
        "probid://law/ra-12009/section/0",
        "probid://law/ra-12009-irr/section/118",
        "probid://law/ra-12009/section/039",
        "probid://law/ra-12009/section/39.1",
        "probid://law/ra-12009/section/39?other",
    ] {
        assert!(matches!(
            client.read_resource(ReadResourceRequestParams::new(uri)).await,
            Err(ServiceError::McpError(_))
        ));
    }
    http.assert_sent_count(0);
    client.cancel().await.unwrap();
}

#[laravel::test]
async fn investigation_prompts_embed_matching_law_and_irr_without_running_tools(app: Application) {
    let http = client::fake();
    let client = connect(app).await;
    assert!(client.peer_info().unwrap().capabilities.prompts.is_some());
    let prompts = client.list_all_prompts().await.unwrap();
    for (name, field, number, tool) in [
        ("investigate_agency", "agency", 26, "analyze_notices"),
        ("investigate_supplier", "supplier", 82, "analyze_supplier"),
        ("review_contract_splitting", "agency", 39, "analyze_awards"),
    ] {
        let prompt = prompts.iter().find(|p| p.name == name).unwrap();
        let arguments = prompt.arguments.as_ref().unwrap();
        assert_eq!(arguments.len(), 1);
        assert_eq!(arguments[0].name, field);
        assert_eq!(arguments[0].required, Some(true));
        let subject = "Example \"A\"";
        let params =
            GetPromptRequestParams::new(name).with_arguments(json!({(field):subject}).as_object().unwrap().clone());
        let result = client.get_prompt(params).await.unwrap();
        assert_eq!(result.messages.len(), 3);
        assert!(result.messages.iter().all(|m| m.role == Role::User));
        let ContentBlock::Text(text) = &result.messages[0].content else {
            panic!("Expected instructions")
        };
        assert!(text.text.contains(tool));
        assert!(text.text.contains(&json!(subject).to_string()));
        assert!(text.text.contains("read-only"));
        for (message, base) in result.messages[1..].iter().zip([ACT, IRR]) {
            let ContentBlock::Resource(attachment) = &message.content else {
                panic!("Expected embedded section")
            };
            let uri = format!("{base}/section/{number}");
            let expected = ResourceContents::text(read(&client, &uri).await, uri).with_mime_type("text/markdown");
            assert_eq!(attachment.resource, expected);
        }
    }
    for args in [
        json!({}),
        json!({"agency":"  "}),
        json!({"agency":"A\nB"}),
        json!({"agency":"A".repeat(257)}),
        json!({"agency":"A","extra":"B"}),
    ] {
        let params =
            GetPromptRequestParams::new("investigate_agency").with_arguments(args.as_object().unwrap().clone());
        assert!(matches!(
            client.get_prompt(params).await,
            Err(ServiceError::McpError(_))
        ));
    }
    http.assert_sent_count(0);
    client.cancel().await.unwrap();
}
