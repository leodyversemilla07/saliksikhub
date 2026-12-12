use laravel::console::{Console, command};
use laravel::db::{self, col, values};
use laravel::http::client::{self, Attachment};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::config::services::{Crossref, Datacite};
use crate::http::handlers::metadata::{self, ArticleMetadata, escape, normalize_doi as normalize, text};

#[derive(Clone, Copy)]
enum Agency {
    Crossref,
    Datacite,
}

impl Agency {
    fn parse(agency: &str) -> laravel::Result<Self> {
        match agency {
            "crossref" => Ok(Self::Crossref),
            "datacite" => Ok(Self::Datacite),
            _ => Err(failure("Choose crossref or datacite.")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Crossref => "crossref",
            Self::Datacite => "datacite",
        }
    }
}

enum Deposit {
    Crossref { batch: String, xml: String },
    Datacite(Value),
}

struct Receipt {
    status: &'static str,
    note: String,
}

#[derive(db::FromRow)]
struct RegistrationStatus {
    status: String,
    registration_agency: Option<String>,
    registration_response: Option<String>,
    error_message: Option<String>,
}

/// Export or submit the DOI metadata for a published manuscript.
#[command("doi:deposit")]
async fn deposit(
    console: &mut Console,
    manuscript: i64,
    #[arg(long, default_value = "crossref")] agency: String,
    #[arg(long)] submit: bool,
    #[arg(long)] production: bool,
    #[arg(long)] update: bool,
) -> laravel::Result<()> {
    if !submit && (production || update) {
        return Err(failure("Use --submit to send a deposit or update."));
    }
    let agency = Agency::parse(&agency)?;
    let article: ArticleMetadata = metadata::released()
        .filter(col("manuscripts.id").eq(manuscript))
        .first()
        .await?
        .ok_or_else(|| failure("No public article matches this manuscript ID."))?;
    let doi = article
        .doi
        .as_deref()
        .and_then(normalize)
        .ok_or_else(|| failure("Assign a valid DOI to the manuscript first."))?;
    if article.retracted() {
        return Err(failure(
            "The article is retracted. Use your agency's retraction update workflow.",
        ));
    }
    let config = laravel::config();
    let crossref = config.section::<Crossref>();
    let datacite = config.section::<Datacite>();
    let payload = match agency {
        Agency::Crossref => crossref_xml(&article, &doi, crossref)?,
        Agency::Datacite => Deposit::Datacite(datacite_json(&article, &doi)?),
    };
    if !submit {
        let preview = match &payload {
            Deposit::Crossref { xml, .. } => xml.clone(),
            Deposit::Datacite(json) => serde_json::to_string_pretty(json)?,
        };
        console.line(preview);
        return Ok(());
    }

    let (username, password, prefix) = match agency {
        Agency::Crossref => (&crossref.username, &crossref.password, &crossref.prefix),
        Agency::Datacite => (&datacite.username, &datacite.password, &datacite.prefix),
    };
    let username = username
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| failure("Set the agency username before submitting."))?;
    let password = password
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| failure("Set the agency password before submitting."))?;
    if prefix
        .as_deref()
        .is_some_and(|prefix| !doi.split_once('/').is_some_and(|(actual, _)| actual == prefix))
    {
        return Err(failure("The DOI prefix does not match the configured agency prefix."));
    }
    let url = url::Url::parse(&metadata::resource_url(manuscript))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(failure("Set APP_URL to an HTTP or HTTPS URL for this site."));
    }
    let entry = if production {
        Some(reserve(&article, &doi, agency, update).await?)
    } else {
        None
    };
    let result = send(&payload, &doi, username, password, production).await;
    if let Some((entry, started)) = entry {
        record_result(entry, started, &result).await?;
    }
    let receipt = result?;
    console.line(if production {
        receipt.note
    } else {
        format!("Sandbox: {}", receipt.note)
    });
    Ok(())
}

/// Show the recorded DOI agency and submission state for a DOI.
#[command("doi:status")]
async fn status(console: &mut Console, doi: String) -> laravel::Result<()> {
    let doi = normalize(&doi).ok_or_else(|| failure("Supply a valid DOI."))?;
    let state: RegistrationStatus = db::table("dois")
        .filter(db::raw!("LOWER(doi) = {doi}") & col("deleted_at").is_null())
        .select([
            "status",
            "registration_agency",
            "registration_response",
            "error_message",
        ])
        .first()
        .await?
        .ok_or_else(|| failure("There is no deposit record for this DOI."))?;
    console.line(format!(
        "{}  {}  {}",
        doi,
        state.registration_agency.as_deref().unwrap_or("agency pending"),
        state.status
    ));
    if let Some(note) = state.error_message.or(state.registration_response) {
        console.line(note);
    }
    Ok(())
}

/// Assign a DOI to a published manuscript that does not already have one.
#[command("doi:assign")]
async fn assign(console: &mut Console, manuscript: i64, doi: String) -> laravel::Result<()> {
    let doi = normalize(&doi).ok_or_else(|| failure("Supply a valid DOI."))?;
    db::transaction(async |_| {
        let article: ArticleMetadata = metadata::released()
            .filter(col("manuscripts.id").eq(manuscript))
            .first()
            .await?
            .ok_or_else(|| failure("No public article matches this manuscript ID."))?;
        if article.retracted() || article.doi.as_deref().is_some_and(|value| !value.trim().is_empty()) {
            return Err(failure("Assign a DOI only to a current article without a DOI."));
        }
        let exists = db::table("manuscripts")
            .filter(db::raw!("LOWER(doi) = {doi}"))
            .exists()
            .await?
            || db::table("dois")
                .filter(db::raw!("LOWER(doi) = {doi}"))
                .exists()
                .await?;
        if exists {
            return Err(failure("This DOI already belongs to a registration or manuscript."));
        }
        let now = laravel::now().timestamp();
        let updated = db::table("manuscripts")
            .filter(col("id").eq(manuscript) & (col("doi").is_null() | db::raw!("TRIM(doi) = ''")))
            .update(values! { doi: &doi, updated_at: now })
            .await?;
        if updated == 0 {
            return Err(failure("This manuscript already has a DOI."));
        }
        let (prefix, suffix) = doi.split_once('/').expect("validated DOI");
        db::table("dois")
            .insert(values! {
                doi: &doi, prefix: prefix, suffix: suffix, doiable_type: "manuscript", doiable_id: manuscript,
                status: "assigned", created_at: now, updated_at: now,
            })
            .await?;
        Ok(())
    })
    .await?;
    console.line(format!("Assigned {doi}."));
    Ok(())
}

fn crossref_xml(article: &ArticleMetadata, doi: &str, config: &Crossref) -> laravel::Result<Deposit> {
    let date = article
        .published
        .ok_or_else(|| failure("A publication date is required for DOI registration."))?;
    let authors = article.authors();
    if authors.is_empty() {
        return Err(failure("At least one author is required for DOI registration."));
    }
    let batch = format!("saliksikhub-{}-{}", article.id, laravel::str::ulid());
    let app = laravel::config();
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><doi_batch xmlns="http://www.crossref.org/schema/5.3.0" xmlns:jats="http://www.ncbi.nlm.nih.gov/JATS1" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:schemaLocation="http://www.crossref.org/schema/5.3.0 https://www.crossref.org/schemas/crossref5.3.0.xsd" version="5.3.0"><head>"#,
    );
    text(&mut xml, "doi_batch_id", &batch);
    let now = laravel::now().timestamp();
    let timestamp = now.as_second() * 1000 + i64::from(now.subsec_millisecond());
    text(&mut xml, "timestamp", &timestamp.to_string());
    xml.push_str("<depositor>");
    text(
        &mut xml,
        "depositor_name",
        config.depositor.as_deref().unwrap_or(&app.app.name),
    );
    text(
        &mut xml,
        "email_address",
        config.email.as_deref().unwrap_or(app.mail.from.email()),
    );
    xml.push_str("</depositor>");
    text(&mut xml, "registrant", &article.publisher);
    xml.push_str("</head><body><journal><journal_metadata>");
    text(&mut xml, "full_title", &article.journal);
    for (format, issn) in [("print", &article.issn), ("electronic", &article.eissn)] {
        if let Some(issn) = issn.as_deref().filter(|issn| !issn.is_empty()) {
            xml.push_str(&format!(r#"<issn media_type="{format}">"#));
            escape(&mut xml, issn);
            xml.push_str("</issn>");
        }
    }
    xml.push_str("</journal_metadata>");
    if let Some(issue_date) = article.issue_date {
        xml.push_str("<journal_issue>");
        crossref_date(&mut xml, issue_date);
        if let Some(volume) = &article.volume {
            xml.push_str("<journal_volume>");
            text(&mut xml, "volume", volume);
            xml.push_str("</journal_volume>");
        }
        if let Some(issue) = &article.issue {
            text(&mut xml, "issue", issue);
        }
        xml.push_str("</journal_issue>");
    }
    xml.push_str(r#"<journal_article publication_type="full_text"><titles>"#);
    text(&mut xml, "title", &article.title);
    xml.push_str("</titles><contributors>");
    for (index, author) in authors.iter().enumerate() {
        let (given, surname) = metadata::split_author(author);
        let sequence = if index == 0 { "first" } else { "additional" };
        xml.push_str(&format!(
            r#"<person_name sequence="{sequence}" contributor_role="author">"#
        ));
        if !given.is_empty() {
            text(&mut xml, "given_name", given);
        }
        text(&mut xml, "surname", surname);
        xml.push_str("</person_name>");
    }
    xml.push_str("</contributors>");
    if !article.summary.is_empty() {
        xml.push_str("<jats:abstract>");
        text(&mut xml, "jats:p", &article.summary);
        xml.push_str("</jats:abstract>");
    }
    crossref_date(&mut xml, date);
    xml.push_str("<doi_data>");
    text(&mut xml, "doi", doi);
    text(&mut xml, "resource", &metadata::resource_url(article.id));
    xml.push_str("</doi_data></journal_article></journal></body></doi_batch>");
    Ok(Deposit::Crossref { batch, xml })
}

fn crossref_date(xml: &mut String, date: laravel::time::civil::Date) {
    xml.push_str(r#"<publication_date media_type="online">"#);
    text(xml, "month", &format!("{:02}", date.month()));
    text(xml, "day", &format!("{:02}", date.day()));
    text(xml, "year", &date.year().to_string());
    xml.push_str("</publication_date>");
}

fn datacite_json(article: &ArticleMetadata, doi: &str) -> laravel::Result<Value> {
    let date = article
        .published
        .ok_or_else(|| failure("A publication date is required for DOI registration."))?;
    let creators: Vec<_> = article
        .authors()
        .into_iter()
        .map(|name| json!({"name": name}))
        .collect();
    if creators.is_empty() {
        return Err(failure("At least one author is required for DOI registration."));
    }
    Ok(json!({"data": {"id": doi, "type": "dois", "attributes": {
        "doi": doi, "event": "publish", "url": metadata::resource_url(article.id),
        "creators": creators, "titles": [{"title": article.title}], "publisher": article.publisher,
        "publicationYear": date.year(), "dates": [{"date": date.to_string(), "dateType": "Issued"}],
        "types": {"resourceTypeGeneral": "JournalArticle", "resourceType": "Journal article"},
        "descriptions": [{"description": article.summary, "descriptionType": "Abstract"}],
    }}}))
}

async fn send(payload: &Deposit, doi: &str, username: &str, password: &str, live: bool) -> laravel::Result<Receipt> {
    match payload {
        Deposit::Crossref { batch, xml } => {
            let host = if live { "doi.crossref.org" } else { "test.crossref.org" };
            let response = client::post(format!("https://{host}/servlet/deposit"))
                .timeout(30.seconds())
                .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
                .form([
                    ("operation", "doMDUpload"),
                    ("login_id", username),
                    ("login_passwd", password),
                ])
                .attach(
                    "fname",
                    Attachment::from_data(xml.as_bytes().to_vec(), format!("{batch}.xml")).mime("application/xml"),
                )
                .await
                .map_err(|_| failure("Crossref could not be reached."))?;
            if !response.successful() {
                return Err(failure(format!(
                    "Crossref returned HTTP {}.",
                    response.status().as_u16()
                )));
            }
            let body = response.text().to_ascii_lowercase();
            if !(body.contains("success") && (body.contains("submission") || body.contains("received")))
                || ["unsuccessful", "not successful", "submission failed", "status: error"]
                    .iter()
                    .any(|message| body.contains(message))
            {
                return Err(failure(
                    "Crossref did not acknowledge the submission. Check the deposit console before retrying.",
                ));
            }
            Ok(Receipt {
                status: "submitted",
                note: format!("Crossref accepted batch {batch} for processing."),
            })
        }
        Deposit::Datacite(payload) => send_datacite(doi, payload, username, password, live).await,
    }
}

async fn send_datacite(
    doi: &str,
    payload: &Value,
    username: &str,
    password: &str,
    live: bool,
) -> laravel::Result<Receipt> {
    let host = if live {
        "api.datacite.org"
    } else {
        "api.test.datacite.org"
    };
    let base = format!("https://{host}/dois");
    let mut resource = url::Url::parse(&format!("{base}/"))?;
    resource
        .path_segments_mut()
        .expect("HTTPS URL is a base")
        .pop_if_empty()
        .extend(doi.split('/'));
    let request = client::get(resource.as_str())
        .accept("application/vnd.api+json")
        .basic_auth(username, password)
        .timeout(30.seconds())
        .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()));
    let existing = request
        .clone()
        .await
        .map_err(|_| failure("DataCite could not be reached."))?;
    let mut payload = payload.clone();
    let outgoing = if existing.status() == 404 {
        payload["data"].as_object_mut().expect("data is an object").remove("id");
        request.post(base)
    } else if existing.successful() {
        let current: Value = existing
            .json()
            .map_err(|_| failure("DataCite returned an invalid DOI response."))?;
        if current.pointer("/data/attributes/state").and_then(Value::as_str) == Some("findable") {
            payload["data"]["attributes"]
                .as_object_mut()
                .expect("attributes are an object")
                .remove("event");
        }
        request.put(resource.as_str())
    } else {
        return Err(failure(format!(
            "DataCite lookup returned HTTP {}.",
            existing.status().as_u16()
        )));
    };
    let response = outgoing
        .json(payload)
        .headers([("content-type", "application/vnd.api+json")])
        .await
        .map_err(|_| failure("The DataCite deposit could not be confirmed."))?;
    if !response.successful() {
        return Err(failure(format!(
            "DataCite returned HTTP {}.",
            response.status().as_u16()
        )));
    }
    let data: Value = response
        .json()
        .map_err(|_| failure("DataCite returned an invalid deposit receipt."))?;
    if data
        .pointer("/data/id")
        .and_then(Value::as_str)
        .and_then(normalize)
        .as_deref()
        != Some(doi)
        || data.pointer("/data/attributes/state").and_then(Value::as_str) != Some("findable")
    {
        return Err(failure("DataCite did not confirm that this DOI is findable."));
    }
    Ok(Receipt {
        status: "deposited",
        note: format!("DataCite confirmed {doi} is findable."),
    })
}

#[derive(db::FromRow)]
struct Entry {
    id: i64,
    doiable_type: String,
    doiable_id: i64,
    registration_agency: Option<String>,
    status: String,
    updated_at: Option<Timestamp>,
    deleted_at: Option<Timestamp>,
}

async fn reserve(
    article: &ArticleMetadata,
    doi: &str,
    agency: Agency,
    update: bool,
) -> laravel::Result<(i64, Timestamp)> {
    db::transaction(async |_| {
        let current: Option<Entry> = db::table("dois").filter(db::raw!("LOWER(doi) = {doi}"))
            .lock_for_update().first().await?;
        let now = laravel::now();
        if let Some(entry) = current {
            let belongs = match entry.doiable_type.as_str() {
                "manuscript" | r"App\Models\Manuscript" => entry.doiable_id == article.id,
                r"App\Models\Publication" => db::table("publications")
                    .filter(col("id").eq(entry.doiable_id) & col("manuscript_id").eq(article.id)).exists().await?,
                _ => false,
            };
            if entry.deleted_at.is_some() || !belongs { return Err(failure("This DOI belongs to another registration record.")); }
            if entry.registration_agency.as_deref().is_some_and(|stored| stored != agency.name()) {
                return Err(failure("The DOI already has a different registration agency."));
            }
            if entry.status == "submitting" && entry.updated_at.is_some_and(|time| time.as_second() > now.timestamp().as_second() - 900) {
                return Err(failure("A deposit is already in progress for this DOI."));
            }
            if !update && matches!(entry.status.as_str(), "submitted" | "deposited" | "stale") {
                return Err(failure("This DOI already has a deposit. Pass --update to send revised metadata."));
            }
            db::table("dois").filter(col("id").eq(entry.id)).update(values! {
                status: "submitting", registration_agency: agency.name(), updated_at: now.timestamp(),
                retry_count: db::raw!("retry_count + 1"),
            }).await?;
            return Ok((entry.id, now.timestamp()));
        }
        let (prefix, suffix) = doi.split_once('/').expect("validated DOI");
        let id = db::table("dois").insert_get_id(values! {
            doi: doi, prefix: prefix, suffix: suffix, doiable_type: "manuscript", doiable_id: article.id,
            status: "submitting", registration_agency: agency.name(), created_at: now.timestamp(), updated_at: now.timestamp(),
        }, "id").await?;
        Ok((id, now.timestamp()))
    }).await
}

async fn record_result(id: i64, started: Timestamp, result: &laravel::Result<Receipt>) -> laravel::Result<()> {
    let entry =
        db::table("dois").filter(col("id").eq(id) & col("status").eq("submitting") & col("updated_at").eq(started));
    let now = laravel::now().timestamp();
    let changed = match result {
        Ok(receipt) => {
            let registered = (receipt.status == "deposited").then_some(now);
            entry.update(values! {
                status: receipt.status, registration_response: &receipt.note, error_message: Option::<&str>::None, updated_at: now,
                registered_at: db::raw!("COALESCE({registered}, registered_at)"),
            }).await?
        }
        Err(error) => {
            entry
                .update(values! { status: "error", error_message: error.to_string(), updated_at: now })
                .await?
        }
    };
    (changed == 1)
        .then_some(())
        .ok_or_else(|| failure("The deposit state changed before its receipt was saved."))
}

fn failure(details: impl Into<String>) -> laravel::Error {
    std::io::Error::other(details.into()).into()
}
