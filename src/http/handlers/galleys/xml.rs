use laravel::http::{IntoResponse, Response};
use laravel::{storage, task};
use xmlparser::{ElementEnd, Reference, Stream, Token, Tokenizer};

use super::super::metadata::escape;
use super::HTML_POLICY;

const SOURCE_LIMIT: u64 = 20 * 1024 * 1024;
const HTML_LIMIT: usize = 32 * 1024 * 1024;
const HEAD: &str = r#"<!doctype html>
<html>
<head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>Article full text</title>
    <style>
        :root { color-scheme: light dark; }
        body { margin: 0; font: 1.125rem/1.6 system-ui, sans-serif; }
        main { max-width: 75ch; margin: 2rem auto; padding: 0 1rem; overflow-wrap: anywhere; }
        h1, h2, figcaption { line-height: 1.25; }
        figure { margin: 1.5rem 0; overflow: auto; }
        table { border-collapse: collapse; }
        th, td { border: 1px solid; padding: 0.4em 0.65em; text-align: start; }
        blockquote { margin-inline: 0; padding-inline-start: 1em; border-inline-start: 2px solid; }
        pre { white-space: pre-wrap; }
    </style>
</head>
<body><main><article>"#;

pub(super) async fn preview(path: &str) -> laravel::Result<Option<Response>> {
    let disk = storage::disk("local")?;
    let bytes = match disk.get_with_limit(path, SOURCE_LIMIT).await {
        Ok(bytes) => bytes,
        Err(error) if error.is::<storage::TooLarge>() => return Ok(None),
        Err(error) if error.is::<storage::NotFound>() => return Err(laravel::abort(404)),
        Err(error) => return Err(error),
    };
    let html = task::spawn_blocking(move || render(std::str::from_utf8(&bytes).ok()?)).await?;
    Ok(html.map(|html| {
        html.with_headers([
            ("content-type", "text/html; charset=utf-8"),
            ("content-disposition", "inline; filename=\"article.html\""),
            ("content-security-policy", HTML_POLICY),
            ("referrer-policy", "no-referrer"),
            ("cache-control", "private, no-store"),
            ("x-content-type-options", "nosniff"),
        ])
    }))
}

#[derive(Clone, Copy)]
enum Section {
    Article,
    Metadata,
    Content,
    Hidden,
}

struct Element<'a> {
    prefix: &'a str,
    name: &'a str,
    section: Section,
    tag: Option<&'static str>,
    colspan: Option<u16>,
    rowspan: Option<u16>,
}

fn render(source: &str) -> Option<String> {
    let mut html = String::from(HEAD);
    let mut elements: Vec<Element<'_>> = Vec::new();
    let mut visible_text = false;
    for token in Tokenizer::from(source.trim_start_matches('\u{feff}')) {
        let token = token.ok()?;
        match token {
            Token::ElementStart { prefix, local, .. } => {
                let name = local.as_str();
                let (section, tag) = match elements.last() {
                    Some(parent) => html_element(parent.section, name),
                    None if name == "article" => (Section::Article, None),
                    None => return None,
                };
                if elements.len() == 128 {
                    return None;
                }
                elements.push(Element {
                    prefix: prefix.as_str(),
                    name,
                    section,
                    tag,
                    colspan: None,
                    rowspan: None,
                });
            }
            Token::Attribute {
                prefix, local, value, ..
            } if prefix.is_empty() => {
                let element = elements.last_mut()?;
                match (element.tag, local.as_str(), value.as_str()) {
                    (Some("ul"), "list-type", "order" | "ordered") => element.tag = Some("ol"),
                    (Some("td" | "th"), "colspan", value) => element.colspan = value.parse().ok(),
                    (Some("td" | "th"), "rowspan", value) => element.rowspan = value.parse().ok(),
                    _ => {}
                }
            }
            Token::ElementEnd { end, .. } => match end {
                ElementEnd::Open => open(&mut html, elements.last()?),
                ElementEnd::Empty => {
                    let element = elements.pop()?;
                    open(&mut html, &element);
                    close(&mut html, &element);
                }
                ElementEnd::Close(prefix, local) => {
                    let element = elements.pop()?;
                    if (element.prefix, element.name) != (prefix.as_str(), local.as_str()) {
                        return None;
                    }
                    close(&mut html, &element);
                }
            },
            Token::Text { text } | Token::Cdata { text, .. }
                if elements
                    .last()
                    .is_some_and(|element| matches!(element.section, Section::Content)) =>
            {
                let text_value = text.as_str();
                visible_text |= !text_value.trim().is_empty();
                if matches!(token, Token::Cdata { .. }) {
                    escape(&mut html, text_value);
                } else {
                    write_text(&mut html, text_value);
                }
            }
            _ => {}
        }
        if html.len() > HTML_LIMIT {
            return None;
        }
    }
    if !visible_text || !elements.is_empty() {
        return None;
    }
    html.push_str("</article></main></body></html>");
    Some(html)
}

fn html_element(parent: Section, name: &str) -> (Section, Option<&'static str>) {
    use Section::{Article, Content, Hidden, Metadata};

    match parent {
        Article => match name {
            "front" => (Metadata, None),
            "body" | "back" => (Content, None),
            _ => (Hidden, None),
        },
        Metadata => match name {
            "article-meta" | "title-group" => (Metadata, None),
            "article-title" => (Content, Some("h1")),
            "subtitle" => (Content, Some("p")),
            "abstract" => (Content, Some("section")),
            _ => (Hidden, None),
        },
        Hidden => (Hidden, None),
        Content => {
            let tag = match name {
                "sec" | "ref-list" | "fn-group" => "section",
                "title" => "h2",
                "p" => "p",
                "bold" => "strong",
                "italic" => "em",
                "underline" => "u",
                "monospace" | "code" => "code",
                "preformat" => "pre",
                "sup" => "sup",
                "sub" => "sub",
                "disp-quote" => "blockquote",
                "list" => "ul",
                "list-item" => "li",
                "fig" | "table-wrap" => "figure",
                "caption" => "figcaption",
                "table" => "table",
                "thead" => "thead",
                "tbody" => "tbody",
                "tfoot" => "tfoot",
                "tr" => "tr",
                "th" => "th",
                "td" => "td",
                "ref" | "fn" => "div",
                "break" => "br",
                "script" | "style" | "iframe" | "object" => return (Hidden, None),
                _ => return (Content, None),
            };
            (Content, Some(tag))
        }
    }
}

fn open(html: &mut String, element: &Element<'_>) {
    let Some(tag) = element.tag else { return };
    html.push('<');
    html.push_str(tag);
    for (attribute, count) in [(" colspan=\"", element.colspan), (" rowspan=\"", element.rowspan)] {
        if let Some(count) = count.filter(|count| *count > 0) {
            html.push_str(attribute);
            html.push_str(&count.to_string());
            html.push('"');
        }
    }
    html.push('>');
}

fn close(html: &mut String, element: &Element<'_>) {
    if let Some(tag) = element.tag.filter(|tag| *tag != "br") {
        html.push_str("</");
        html.push_str(tag);
        html.push('>');
    }
}

fn write_text(html: &mut String, mut text: &str) {
    while let Some(index) = text.find('&') {
        escape(html, &text[..index]);
        text = &text[index..];
        let mut reference = Stream::from(text);
        if let Some(Reference::Char(character)) = reference.try_consume_reference() {
            escape(html, character.encode_utf8(&mut [0; 4]));
            text = &text[reference.pos()..];
        } else {
            escape(html, "&");
            text = &text[1..];
        }
    }
    escape(html, text);
}
