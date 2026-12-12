use std::collections::BTreeMap;

use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::time::civil::Date;

use super::jats;
use super::metadata::{self, ArticleMetadata, escape, text};
use crate::config::services::Harvesting;

const NAMESPACE: &str = "http://www.openarchives.org/OAI/2.0/";
const DC: &str = "http://www.openarchives.org/OAI/2.0/oai_dc/";
const PAGE: usize = 100;

type Arguments = BTreeMap<String, String>;

enum ProtocolError {
    BadVerb,
    BadArgument,
    BadResumptionToken,
    CannotDisseminateFormat,
    IdDoesNotExist,
    NoRecordsMatch,
}

impl ProtocolError {
    fn details(&self) -> (&'static str, &'static str) {
        match self {
            Self::BadVerb => ("badVerb", "Supply one supported verb."),
            Self::BadArgument => ("badArgument", "The request contains illegal or missing arguments."),
            Self::BadResumptionToken => ("badResumptionToken", "The continuation token is invalid."),
            Self::CannotDisseminateFormat => ("cannotDisseminateFormat", "This repository supports oai_dc and jats."),
            Self::IdDoesNotExist => ("idDoesNotExist", "The record does not exist in this repository."),
            Self::NoRecordsMatch => ("noRecordsMatch", "No records match these arguments."),
        }
    }
}

#[derive(Clone, Copy)]
enum Format {
    DublinCore,
    Jats,
}

impl Format {
    fn parse(prefix: &str) -> Result<Self, ProtocolError> {
        match prefix {
            "oai_dc" => Ok(Self::DublinCore),
            "jats" => Ok(Self::Jats),
            "" => Err(ProtocolError::BadArgument),
            _ => Err(ProtocolError::CannotDisseminateFormat),
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::DublinCore => "oai_dc",
            Self::Jats => "jats",
        }
    }
}

struct Harvest {
    cursor: i64,
    format: Format,
    from: Option<Date>,
    until: Option<Date>,
    set: String,
}

impl Harvest {
    fn parse(args: &Arguments, verb: &str) -> Result<Self, ProtocolError> {
        if let Some(token) = args.get("resumptionToken") {
            allowed(args, &["resumptionToken"])?;
            let invalid = ProtocolError::BadResumptionToken;
            let parts: Vec<_> = token.split('|').collect();
            let (token_verb, format, cursor, from, until, set) = match *parts.as_slice() {
                [verb, prefix, cursor, from, until, set] => (
                    verb,
                    Format::parse(prefix).map_err(|_| ProtocolError::BadResumptionToken)?,
                    cursor,
                    from,
                    until,
                    set,
                ),
                [verb, cursor, from, until, set] => (verb, Format::DublinCore, cursor, from, until, set),
                _ => return Err(invalid),
            };
            if token_verb != verb {
                return Err(invalid);
            }
            let cursor = cursor
                .parse::<i64>()
                .ok()
                .filter(|cursor| *cursor > 0)
                .ok_or(ProtocolError::BadResumptionToken)?;
            return Self::new(cursor, format, from, until, set).map_err(|_| ProtocolError::BadResumptionToken);
        }
        allowed(args, &["metadataPrefix", "from", "until", "set"])?;
        let format = Format::parse(value(args, "metadataPrefix"))?;
        for key in ["from", "until", "set"] {
            if args.get(key).is_some_and(String::is_empty) {
                return Err(ProtocolError::BadArgument);
            }
        }
        Self::new(0, format, value(args, "from"), value(args, "until"), value(args, "set"))
    }

    fn new(cursor: i64, format: Format, from: &str, until: &str, set: &str) -> Result<Self, ProtocolError> {
        let from = day(from)?;
        let until = day(until)?;
        if from.zip(until).is_some_and(|(from, until)| from > until) {
            return Err(ProtocolError::BadArgument);
        }
        Ok(Self {
            cursor,
            format,
            from,
            until,
            set: set.to_owned(),
        })
    }

    fn token(&self, verb: &str, cursor: i64) -> String {
        format!(
            "{verb}|{}|{cursor}|{}|{}|{}",
            self.format.prefix(),
            self.from.map(|date| date.to_string()).unwrap_or_default(),
            self.until.map(|date| date.to_string()).unwrap_or_default(),
            self.set
        )
    }
}

pub async fn index(request: Request) -> laravel::Result<Response> {
    let config = laravel::config();
    let harvesting = config.section::<Harvesting>();
    let base = format!("{}/api/oai", config.app.url.trim_end_matches('/'));
    let repository = harvesting.identifier.clone().unwrap_or_else(|| {
        url::Url::parse(&base)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "localhost".into())
    });
    let mut args = Arguments::new();
    let mut duplicate = None;
    for (key, value) in url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes()) {
        let key = key.into_owned();
        if args.insert(key.clone(), value.into_owned()).is_some() {
            duplicate = Some(key);
        }
    }
    let verb = value(&args, "verb");
    let result = match duplicate.as_deref() {
        Some("verb") => Err(ProtocolError::BadVerb),
        Some(_) => Err(ProtocolError::BadArgument),
        None => execute(verb, &args, &repository, &base).await?,
    };
    let mut xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><OAI-PMH xmlns="{NAMESPACE}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:schemaLocation="{NAMESPACE} {NAMESPACE}OAI-PMH.xsd">"#
    );
    text(
        &mut xml,
        "responseDate",
        &laravel::now()
            .timestamp()
            .round(laravel::time::Unit::Second)?
            .to_string(),
    );
    xml.push_str("<request");
    if !matches!(result, Err(ProtocolError::BadVerb | ProtocolError::BadArgument)) {
        for (key, value) in &args {
            if [
                "verb",
                "identifier",
                "metadataPrefix",
                "from",
                "until",
                "set",
                "resumptionToken",
            ]
            .contains(&key.as_str())
            {
                xml.push_str(&format!(" {key}=\""));
                escape(&mut xml, value);
                xml.push('"');
            }
        }
    }
    xml.push('>');
    escape(&mut xml, &base);
    xml.push_str("</request>");
    match result {
        Ok(content) => xml.push_str(&content),
        Err(error) => {
            let (code, detail) = error.details();
            xml.push_str(&format!(r#"<error code="{code}">{detail}</error>"#));
        }
    }
    xml.push_str("</OAI-PMH>");
    Ok(metadata::xml_response(xml))
}

async fn execute(
    verb: &str,
    args: &Arguments,
    repository: &str,
    base: &str,
) -> laravel::Result<Result<String, ProtocolError>> {
    let mut xml = String::new();
    match verb {
        "Identify" => {
            if let Err(error) = allowed(args, &[]) {
                return Ok(Err(error));
            }
            let config = laravel::config();
            let settings = config.section::<Harvesting>();
            let earliest = metadata::released()
                .order_by(updated().asc())
                .first::<ArticleMetadata>()
                .await?
                .map(|record| record.modified())
                .unwrap_or_else(|| laravel::now().date());
            xml.push_str("<Identify>");
            text(&mut xml, "repositoryName", &config.app.name);
            text(&mut xml, "baseURL", base);
            text(&mut xml, "protocolVersion", "2.0");
            text(
                &mut xml,
                "adminEmail",
                settings.admin_email.as_deref().unwrap_or(config.mail.from.email()),
            );
            text(&mut xml, "earliestDatestamp", &earliest.to_string());
            text(&mut xml, "deletedRecord", "transient");
            text(&mut xml, "granularity", "YYYY-MM-DD");
            xml.push_str("</Identify>");
        }
        "ListMetadataFormats" => {
            if let Err(error) = allowed(args, &["identifier"]) {
                return Ok(Err(error));
            }
            if let Some(identifier) = args.get("identifier")
                && find_record(repository, identifier).await?.is_none()
            {
                return Ok(Err(ProtocolError::IdDoesNotExist));
            }
            xml.push_str("<ListMetadataFormats>");
            for (format, schema, namespace) in [
                (Format::DublinCore, format!("{NAMESPACE}oai_dc.xsd"), DC),
                (Format::Jats, jats::schema_url(), jats::NAMESPACE),
            ] {
                xml.push_str("<metadataFormat>");
                text(&mut xml, "metadataPrefix", format.prefix());
                text(&mut xml, "schema", &schema);
                text(&mut xml, "metadataNamespace", namespace);
                xml.push_str("</metadataFormat>");
            }
            xml.push_str("</ListMetadataFormats>");
        }
        "ListSets" => {
            if let Err(error) = allowed(args, &[]) {
                return Ok(Err(error));
            }
            let journals: Vec<(i64, String)> = db::table("journals")
                .filter(col("is_active").eq(true))
                .select(["id", "name"])
                .order_by("id")
                .get()
                .await?;
            xml.push_str("<ListSets><set><setSpec>articles</setSpec><setName>Journal articles</setName></set>");
            for (id, name) in journals {
                xml.push_str("<set>");
                text(&mut xml, "setSpec", &format!("journal:{id}"));
                text(&mut xml, "setName", &name);
                xml.push_str("</set>");
            }
            xml.push_str("</ListSets>");
        }
        "GetRecord" => {
            let format = match allowed(args, &["identifier", "metadataPrefix"])
                .and_then(|()| Format::parse(value(args, "metadataPrefix")))
            {
                Ok(format) => format,
                Err(error) => return Ok(Err(error)),
            };
            let identifier = value(args, "identifier");
            if identifier.is_empty() {
                return Ok(Err(ProtocolError::BadArgument));
            }
            let Some(record) = find_record(repository, identifier).await? else {
                return Ok(Err(ProtocolError::IdDoesNotExist));
            };
            xml.push_str("<GetRecord>");
            write_record(&mut xml, &record, identifier, Some(format));
            xml.push_str("</GetRecord>");
        }
        "ListRecords" | "ListIdentifiers" => {
            let harvest = match Harvest::parse(args, verb) {
                Ok(harvest) => harvest,
                Err(error) => return Ok(Err(error)),
            };
            let mut query = metadata::released().filter(col("manuscripts.id").gt(harvest.cursor));
            match harvest.set.as_str() {
                "" | "articles" => {}
                set => {
                    let Some(journal) = set.strip_prefix("journal:").and_then(|id| id.parse::<i64>().ok()) else {
                        return Ok(Err(ProtocolError::NoRecordsMatch));
                    };
                    query = query.filter(col("manuscripts.journal_id").eq(journal));
                }
            }
            if let Some(from) = harvest.from {
                query = query.filter(updated().ge(from));
            }
            if let Some(until) = harvest.until {
                let end = until.tomorrow().ok();
                if let Some(end) = end {
                    query = query.filter(updated().lt(end));
                }
            }
            let records: Vec<ArticleMetadata> = query.order_by("manuscripts.id").limit(PAGE as u64 + 1).get().await?;
            if records.is_empty() {
                return Ok(Err(if harvest.cursor == 0 {
                    ProtocolError::NoRecordsMatch
                } else {
                    ProtocolError::BadResumptionToken
                }));
            }
            xml.push_str(&format!("<{verb}>"));
            for record in records.iter().take(PAGE) {
                write_record(
                    &mut xml,
                    record,
                    &format!("oai:{repository}:manuscript:{}", record.id),
                    (verb == "ListRecords").then_some(harvest.format),
                );
            }
            if records.len() > PAGE {
                text(&mut xml, "resumptionToken", &harvest.token(verb, records[PAGE - 1].id));
            } else if harvest.cursor > 0 {
                xml.push_str("<resumptionToken/>");
            }
            xml.push_str(&format!("</{verb}>"));
        }
        _ => return Ok(Err(ProtocolError::BadVerb)),
    }
    Ok(Ok(xml))
}

fn write_record(xml: &mut String, record: &ArticleMetadata, identifier: &str, format: Option<Format>) {
    if format.is_some() {
        xml.push_str("<record>");
    }
    xml.push_str(if record.retracted() {
        r#"<header status="deleted">"#
    } else {
        "<header>"
    });
    text(xml, "identifier", identifier);
    text(xml, "datestamp", &record.modified().to_string());
    text(xml, "setSpec", "articles");
    text(xml, "setSpec", &format!("journal:{}", record.journal_id));
    xml.push_str("</header>");
    if let Some(format) = format {
        if !record.retracted() {
            xml.push_str("<metadata>");
            match format {
                Format::DublinCore => write_dublin_core(xml, record),
                Format::Jats => jats::harvest(xml, record),
            }
            xml.push_str("</metadata>");
        }
        xml.push_str("</record>");
    }
}

fn write_dublin_core(xml: &mut String, record: &ArticleMetadata) {
    xml.push_str(&format!(r#"<oai_dc:dc xmlns:oai_dc="{DC}" xmlns:dc="http://purl.org/dc/elements/1.1/" xsi:schemaLocation="{DC} {NAMESPACE}oai_dc.xsd">"#));
    text(xml, "dc:title", &record.title);
    for author in record.authors() {
        text(xml, "dc:creator", &author);
    }
    for term in record
        .keywords
        .split(',')
        .map(str::trim)
        .filter(|term| !term.is_empty())
    {
        text(xml, "dc:subject", term);
    }
    text(xml, "dc:description", &record.summary);
    text(xml, "dc:source", &record.journal);
    text(xml, "dc:publisher", &record.publisher);
    if let Some(date) = record.published {
        text(xml, "dc:date", &date.to_string());
    }
    if let Some(language) = &record.language {
        text(xml, "dc:language", language);
    }
    text(xml, "dc:type", "Text");
    text(xml, "dc:identifier", &metadata::resource_url(record.id));
    if let Some(doi) = &record.doi {
        text(xml, "dc:identifier", &format!("doi:{doi}"));
    }
    xml.push_str("</oai_dc:dc>");
}

async fn find_record(repository: &str, identifier: &str) -> laravel::Result<Option<ArticleMetadata>> {
    let Some(local) = identifier.strip_prefix(&format!("oai:{repository}:")) else {
        return Ok(None);
    };
    let Some((kind, id)) = local.split_once(':') else {
        return Ok(None);
    };
    let Ok(id) = id.parse::<i64>() else { return Ok(None) };
    let column = match kind {
        "publication" => "publications.id",
        "manuscript" => "manuscripts.id",
        _ => return Ok(None),
    };
    metadata::released().filter(col(column).eq(id)).first().await
}

fn updated() -> db::Expr {
    db::raw!(
        "COALESCE(CASE WHEN publications.updated_at > manuscripts.updated_at THEN publications.updated_at ELSE manuscripts.updated_at END, publications.updated_at, manuscripts.published_at, manuscripts.created_at, manuscripts.publication_date, '1970-01-01')"
    ).into()
}

fn allowed(args: &Arguments, keys: &[&str]) -> Result<(), ProtocolError> {
    if args.keys().all(|key| key == "verb" || keys.contains(&key.as_str())) {
        Ok(())
    } else {
        Err(ProtocolError::BadArgument)
    }
}

fn value<'a>(args: &'a Arguments, key: &str) -> &'a str {
    args.get(key).map_or("", String::as_str)
}

fn day(value: &str) -> Result<Option<Date>, ProtocolError> {
    if value.is_empty() {
        return Ok(None);
    }
    let parsed = value.parse::<Date>().map_err(|_| ProtocolError::BadArgument)?;
    if parsed.to_string() == value && value.len() == 10 {
        Ok(Some(parsed))
    } else {
        Err(ProtocolError::BadArgument)
    }
}
