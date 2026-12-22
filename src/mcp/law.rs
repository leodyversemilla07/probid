use rmcp::ErrorData;
use rmcp::model::{Resource, ResourceContents, ResourceTemplate};

const MARKDOWN: &str = "text/markdown";
const LAST_SECTION: u8 = 117;

struct Document {
    uri: &'static str,
    name: &'static str,
    title: &'static str,
    text: &'static str,
}

// Embed the snapshots so clients need neither a checkout nor access to the network.
const DOCUMENTS: [Document; 2] = [
    Document {
        uri: "probid://law/ra-12009",
        name: "ra-12009",
        title: "Republic Act No. 12009 — New Government Procurement Act",
        text: include_str!("../../docs/ra-12009.md"),
    },
    Document {
        uri: "probid://law/ra-12009-irr",
        name: "ra-12009-irr",
        title: "Implementing Rules and Regulations of RA 12009",
        text: include_str!("../../docs/ra-12009-irr.md"),
    },
];

pub fn resources() -> Vec<Resource> {
    DOCUMENTS.iter().map(|doc| {
        Resource::new(doc.uri, doc.name)
            .with_title(doc.title)
            .with_description("Bundled Markdown snapshot with source URL and retrieval date. Verify applicable amendments against the official text.")
            .with_mime_type(MARKDOWN)
            .with_size(doc.text.len() as u64)
    }).collect()
}

pub fn templates() -> Vec<ResourceTemplate> {
    DOCUMENTS
        .iter()
        .map(|doc| {
            ResourceTemplate::new(
                format!("{}/section/{{number}}", doc.uri),
                format!("{}-section", doc.name),
            )
            .with_title(format!("{} — section", doc.title))
            .with_description(format!(
                "One complete numbered section (1–{LAST_SECTION}), including subsections and source attribution."
            ))
            .with_mime_type(MARKDOWN)
        })
        .collect()
}

impl Document {
    fn section_start(&self, number: u8) -> Option<usize> {
        // Require a space after the period: the IRR also has headings like "Section 30.2".
        // Two headings in the extracted PDF are plain text; §110 is inline at the end of §109.
        let marker = match (self.name, number) {
            ("ra-12009-irr", 41) => "\nSECTION 41. The BAC and its Composition".to_owned(),
            ("ra-12009-irr", 110) => " SEC. 110. Oversight Committee".to_owned(),
            _ => format!("\n### Section {number}. "),
        };
        self.text.find(&marker).map(|offset| offset + 1)
    }

    fn section(&self, number: u8) -> Option<String> {
        let start = self.section_start(number)?;
        let end = if number == LAST_SECTION {
            self.text.len()
        } else {
            self.section_start(number + 1)?
        };
        let body = self.text.get(start..end)?;
        // Exclude the next article or rule heading. Retain the original source and retrieval date.
        let body = body.split_once("\n## ").map_or(body, |(section, _)| section);
        let (header, _) = self.text.split_once("\n---")?;
        Some(format!("{}\n\n---\n\n{}\n", header.trim_end(), body.trim_end()))
    }
}

fn not_found() -> ErrorData {
    ErrorData::resource_not_found("Unknown Probid law resource or section.", None)
}

pub fn read(uri: &str) -> Result<ResourceContents, ErrorData> {
    let (base, section) = match uri.split_once("/section/") {
        Some((base, value)) => {
            let number = value.parse::<u8>().map_err(|_| not_found())?;
            if !(1..=LAST_SECTION).contains(&number) || value != number.to_string() {
                return Err(not_found());
            }
            (base, Some(number))
        }
        None => (uri, None),
    };
    let doc = DOCUMENTS.iter().find(|doc| doc.uri == base).ok_or_else(not_found)?;
    let text = match section {
        Some(number) => doc.section(number).ok_or_else(not_found)?,
        None => doc.text.to_owned(),
    };
    Ok(ResourceContents::text(text, uri).with_mime_type(MARKDOWN))
}

pub fn section_pair(number: u8) -> Result<Vec<ResourceContents>, ErrorData> {
    DOCUMENTS
        .iter()
        .map(|doc| read(&format!("{}/section/{number}", doc.uri)))
        .collect()
}
