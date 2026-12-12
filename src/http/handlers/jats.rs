use laravel::prelude::*;
use laravel::validation::Valid;
use serde::Serialize;

use super::metadata::{self, ArticleMetadata, ExportBatch, escape, text};

pub(super) const NAMESPACE: &str = "https://jats.nlm.nih.gov/ns/publishing/1.3/";
const XSD: &str = "https://jats.nlm.nih.gov/publishing/1.3/xsd/JATS-journalpublishing1-3.xsd";
const XML_START: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE article SYSTEM \"https://jats.nlm.nih.gov/publishing/1.3/JATS-journalpublishing1-3.dtd\">\n";

#[derive(Serialize)]
struct ExportFile {
    id: i64,
    title: String,
    xml: String,
}

pub async fn show(Params(publication): Params<i64>) -> laravel::Result<Response> {
    let record = metadata::export_article(publication).await?;
    Ok(response(&record, publication, "inline"))
}

pub async fn download(Params(publication): Params<i64>) -> laravel::Result<Response> {
    let record = metadata::export_article(publication).await?;
    Ok(response(&record, publication, "attachment"))
}

pub async fn issue(Params(issue): Params<i64>) -> laravel::Result<Json<serde_json::Value>> {
    let files = archive(metadata::export_issue(issue).await?);
    Ok(Json(
        serde_json::json!({"issue_id": issue, "count": files.len(), "files": files}),
    ))
}

pub async fn batch(input: Valid<ExportBatch>) -> laravel::Result<Response> {
    let articles = metadata::export_batch(input).await?;
    if let [record] = articles.as_slice() {
        return Ok(response(
            record,
            record.publication_id.unwrap_or(record.id),
            "attachment",
        ));
    }
    let files = archive(articles);
    Ok(Json(serde_json::json!({"count": files.len(), "files": files})).into_response())
}

fn archive(articles: Vec<ArticleMetadata>) -> Vec<ExportFile> {
    articles
        .into_iter()
        .map(|record| ExportFile {
            id: record.publication_id.unwrap_or(record.id),
            xml: document(&record),
            title: record.title,
        })
        .collect()
}

fn response(record: &ArticleMetadata, publication: i64, disposition: &str) -> Response {
    metadata::xml_response(document(record)).with_header(
        "content-disposition",
        format!("{disposition}; filename=\"article-{publication}.xml\""),
    )
}

fn document(record: &ArticleMetadata) -> String {
    let mut xml = String::from(XML_START);
    article(&mut xml, record);
    xml
}

pub(super) fn schema_url() -> String {
    format!("{}/api/oai/jats.xsd", laravel::config().app.url.trim_end_matches('/'))
}

pub async fn harvest_schema() -> Response {
    // The OAI wrapper is namespaced while the enclosed NLM article keeps its unqualified schema.
    metadata::xml_response(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" targetNamespace="{NAMESPACE}"><xs:import schemaLocation="{XSD}"/><xs:element name="jats"><xs:complexType><xs:sequence><xs:element ref="article"/></xs:sequence></xs:complexType></xs:element></xs:schema>"#,
    ))
}

pub(super) fn harvest(xml: &mut String, record: &ArticleMetadata) {
    xml.push_str(&format!(
        r#"<jats:jats xmlns="" xmlns:jats="{NAMESPACE}" xsi:schemaLocation="{NAMESPACE} "#
    ));
    escape(xml, &schema_url());
    xml.push_str("\">");
    article(xml, record);
    xml.push_str("</jats:jats>");
}

fn article(xml: &mut String, record: &ArticleMetadata) {
    xml.push_str(r#"<article xmlns:xlink="http://www.w3.org/1999/xlink" dtd-version="1.3""#);
    if let Some(language) = &record.language {
        let language = language.replace('_', "-");
        if language
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        {
            xml.push_str(" xml:lang=\"");
            escape(xml, &language);
            xml.push('"');
        }
    }
    xml.push_str(r#"><front><journal-meta><journal-id journal-id-type="publisher-id">"#);
    xml.push_str(&record.journal_id.to_string());
    xml.push_str("</journal-id><journal-title-group>");
    text(xml, "journal-title", &record.journal);
    xml.push_str("</journal-title-group>");
    for (format, issn) in [("print", &record.issn), ("electronic", &record.eissn)] {
        if let Some(issn) = issn.as_deref().filter(|value| !value.is_empty()) {
            xml.push_str(&format!(r#"<issn publication-format="{format}">"#));
            escape(xml, issn);
            xml.push_str("</issn>");
        }
    }
    xml.push_str("<publisher>");
    text(xml, "publisher-name", &record.publisher);
    xml.push_str("</publisher></journal-meta><article-meta>");
    if let Some(doi) = record.doi.as_deref().filter(|value| !value.is_empty()) {
        xml.push_str(r#"<article-id pub-id-type="doi">"#);
        escape(xml, doi);
        xml.push_str("</article-id>");
    }
    xml.push_str(r#"<article-id pub-id-type="publisher-id">"#);
    xml.push_str(&record.id.to_string());
    xml.push_str("</article-id><title-group>");
    text(xml, "article-title", &record.title);
    xml.push_str("</title-group>");
    let authors = record.authors();
    if !authors.is_empty() {
        xml.push_str("<contrib-group>");
        for author in authors {
            let (given, surname) = metadata::split_author(&author);
            xml.push_str(r#"<contrib contrib-type="author"><name>"#);
            text(xml, "surname", surname);
            if !given.is_empty() {
                text(xml, "given-names", given);
            }
            xml.push_str("</name></contrib>");
        }
        xml.push_str("</contrib-group>");
    }
    if let Some(date) = record.published {
        xml.push_str(r#"<pub-date date-type="pub" publication-format="electronic">"#);
        text(xml, "day", &format!("{:02}", date.day()));
        text(xml, "month", &format!("{:02}", date.month()));
        text(xml, "year", &date.year().to_string());
        xml.push_str("</pub-date>");
    }
    if let Some(volume) = &record.volume {
        text(xml, "volume", volume);
    }
    if let Some(issue) = &record.issue {
        text(xml, "issue", issue);
    }
    if let Some(pages) = &record.pages {
        let (first, last) = pages.split_once(['–', '-']).unwrap_or((pages, ""));
        if !first.trim().is_empty() {
            text(xml, "fpage", first.trim());
        }
        if !last.trim().is_empty() {
            text(xml, "lpage", last.trim());
        }
    }
    xml.push_str("<self-uri xlink:href=\"");
    escape(xml, &metadata::resource_url(record.id));
    xml.push_str("\"/>");
    if !record.summary.trim().is_empty() {
        xml.push_str("<abstract>");
        for paragraph in record
            .summary
            .split("\n\n")
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            text(xml, "p", paragraph);
        }
        xml.push_str("</abstract>");
    }
    let mut terms = record
        .keywords
        .split(',')
        .map(str::trim)
        .filter(|term| !term.is_empty())
        .peekable();
    if terms.peek().is_some() {
        xml.push_str("<kwd-group>");
        for term in terms {
            text(xml, "kwd", term);
        }
        xml.push_str("</kwd-group>");
    }
    xml.push_str("</article-meta></front></article>");
}
