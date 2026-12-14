use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use laravel::validation::Valid;

use super::publications;

#[derive(db::FromRow)]
pub(crate) struct ArticleMetadata {
    pub id: i64,
    pub publication_id: Option<i64>,
    pub title: String,
    authors: String,
    pub summary: String,
    pub keywords: String,
    pub doi: Option<String>,
    pub published: Option<Date>,
    pub language: Option<String>,
    pub journal_id: i64,
    pub journal: String,
    pub publisher: String,
    pub issn: Option<String>,
    pub eissn: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub issue_date: Option<Date>,
    pub pages: Option<String>,
    version_stage: Option<String>,
    manuscript_updated: Option<Timestamp>,
    version_updated: Option<Timestamp>,
    created_at: Option<Timestamp>,
    published_at: Option<Timestamp>,
}

impl ArticleMetadata {
    pub fn retracted(&self) -> bool {
        self.version_stage.as_deref() == Some("retracted")
    }

    pub fn authors(&self) -> Vec<String> {
        let names = serde_json::from_str::<Vec<String>>(&self.authors)
            .unwrap_or_else(|_| self.authors.split([';', '\n']).map(str::to_owned).collect());
        names
            .into_iter()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect()
    }

    pub fn modified(&self) -> Date {
        self.manuscript_updated
            .max(self.version_updated)
            .or(self.published_at)
            .or(self.created_at)
            .map(|time| time.to_zoned_datetime(laravel::time::tz::TimeZone::UTC).date())
            .or(self.published)
            .unwrap_or(Date::new(1970, 1, 1).expect("valid epoch date"))
    }
}

pub(crate) fn split_author(name: &str) -> (&str, &str) {
    if let Some((surname, given)) = name.split_once(',')
        && !surname.trim().is_empty()
        && !given.trim().is_empty()
    {
        return (given.trim(), surname.trim());
    }
    name.rsplit_once(char::is_whitespace)
        .map_or(("", name), |(given, surname)| (given.trim(), surname))
}

pub(crate) fn released() -> db::Builder {
    db::table("manuscripts")
        .join("journals", col("journals.id").eq(col("manuscripts.journal_id")))
        .join(
            "institutions",
            col("institutions.id").eq(col("journals.institution_id")),
        )
        .left_join(
            "publications",
            col("publications.id").eq(col("manuscripts.current_publication_id")),
        )
        .left_join(
            "issues as article_issue",
            col("article_issue.id").eq(col("manuscripts.issue_id"))
                & col("article_issue.journal_id").eq(col("manuscripts.journal_id"))
                & publications::released_issue("article_issue.status", "article_issue.publication_date"),
        )
        .filter(col("journals.is_active").eq(true) & col("manuscripts.slug").is_not_null())
        .filter(publications::released_article())
        .select([
            "manuscripts.id",
            "manuscripts.title",
            "manuscripts.authors",
            "manuscripts.keywords",
            "manuscripts.doi",
            "manuscripts.volume",
            "manuscripts.issue",
            "manuscripts.journal_id",
            "journals.issn",
            "journals.eissn",
            "publications.language",
            "publications.version_stage",
            "manuscripts.created_at",
            "manuscripts.published_at",
        ])
        .add_select([
            col("manuscripts.current_publication_id").alias("publication_id"),
            col("manuscripts.abstract").alias("summary"),
            col("journals.name").alias("journal"),
            col("institutions.name").alias("publisher"),
            col("manuscripts.publication_date").alias("published"),
            col("article_issue.publication_date").alias("issue_date"),
            col("manuscripts.page_range").alias("pages"),
            col("manuscripts.updated_at").alias("manuscript_updated"),
            col("publications.updated_at").alias("version_updated"),
        ])
}

#[laravel::input]
#[validate(anyone)]
pub struct ExportBatch {
    publication_ids: Vec<i64>,
}

fn exportable() -> db::Builder {
    released().filter(col("publications.version_stage").is_null() | col("publications.version_stage").ne("retracted"))
}

pub(super) async fn export_article(publication: i64) -> laravel::Result<ArticleMetadata> {
    exportable()
        .filter(col("publications.id").eq(publication))
        .first()
        .await?
        .or_abort(404)
}

pub(super) async fn export_issue(issue: i64) -> laravel::Result<Vec<ArticleMetadata>> {
    let articles: Vec<_> = exportable()
        .filter(col("article_issue.id").eq(issue))
        .order_by("manuscripts.id")
        .get()
        .await?;
    (!articles.is_empty()).then_some(articles).or_abort(404)
}

pub(super) async fn export_batch(Valid(input): Valid<ExportBatch>) -> laravel::Result<Vec<ArticleMetadata>> {
    let mut ids = input.publication_ids;
    if !(1..=100).contains(&ids.len()) || ids.iter().any(|id| *id <= 0) {
        return Err(laravel::abort_with(
            422,
            "Choose between 1 and 100 valid publication IDs.",
        ));
    }
    ids.sort_unstable();
    ids.dedup();
    let expected = ids.len();
    let articles: Vec<_> = exportable()
        .filter(col("publications.id").is_in(ids))
        .order_by("publications.id")
        .get()
        .await?;
    (articles.len() == expected).then_some(articles).or_abort(404)
}

pub(crate) fn resource_url(id: i64) -> String {
    format!("{}/publications/{id}", laravel::config().app.url.trim_end_matches('/'))
}

pub(crate) fn normalize_doi(input: &str) -> Option<String> {
    let input = input.trim().to_ascii_lowercase();
    let input = input.strip_prefix("https://doi.org/").unwrap_or(&input);
    let (prefix, suffix) = input.split_once('/')?;
    let registrant = prefix.strip_prefix("10.")?;
    let valid = (4..=9).contains(&registrant.len())
        && registrant.bytes().all(|ch| ch.is_ascii_digit())
        && suffix.split('/').all(|segment| !matches!(segment, "" | "." | ".."))
        && input.len() <= 255
        && suffix
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"-._;()/:".contains(&ch));
    valid.then(|| input.to_owned())
}

pub(crate) fn xml_response(xml: String) -> Response {
    xml.with_header("content-type", "application/xml; charset=utf-8")
}

pub(crate) fn text(xml: &mut String, tag: &str, value: &str) {
    xml.push('<');
    xml.push_str(tag);
    xml.push('>');
    escape(xml, value);
    xml.push_str("</");
    xml.push_str(tag);
    xml.push('>');
}

pub(crate) fn escape(xml: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '"' => xml.push_str("&quot;"),
            '\'' => xml.push_str("&apos;"),
            '\u{0}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            _ => xml.push(ch),
        }
    }
}
