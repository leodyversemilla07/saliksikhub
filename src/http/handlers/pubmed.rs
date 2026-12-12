use laravel::db::col;
use laravel::prelude::*;
use laravel::validation::Valid;

use super::metadata::{self, ArticleMetadata, text};

const XML_START: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE ArticleSet SYSTEM \"https://www.ncbi.nlm.nih.gov/entrez/query/static/PubMed.dtd\">\n<ArticleSet>";

#[laravel::input]
#[validate(anyone)]
pub struct Batch {
    publication_ids: Vec<i64>,
}

pub async fn show(Params(publication): Params<i64>) -> laravel::Result<Response> {
    export_publication(publication, "inline").await
}

pub async fn download(Params(publication): Params<i64>) -> laravel::Result<Response> {
    export_publication(publication, "attachment").await
}

async fn export_publication(publication: i64, disposition: &str) -> laravel::Result<Response> {
    let article: ArticleMetadata = metadata::released()
        .filter(col("publications.id").eq(publication) & col("publications.version_stage").ne("retracted"))
        .first()
        .await?
        .or_abort(404)?;
    let xml = export(&[article])?;
    Ok(metadata::xml_response(xml).with_header(
        "content-disposition",
        format!("{disposition}; filename=\"pubmed-article-{publication}.xml\""),
    ))
}

pub async fn issue(Params(issue): Params<i64>) -> laravel::Result<Response> {
    let articles: Vec<ArticleMetadata> = metadata::released()
        .join(
            "issues",
            col("issues.id").eq(col("manuscripts.issue_id"))
                & col("issues.journal_id").eq(col("manuscripts.journal_id")),
        )
        .filter(col("issues.id").eq(issue) & col("issues.status").eq("published"))
        .filter(col("publications.version_stage").is_null() | col("publications.version_stage").ne("retracted"))
        .order_by("manuscripts.id")
        .get()
        .await?;
    let xml = export(&articles)?;
    Ok(metadata::xml_response(xml).with_header(
        "content-disposition",
        format!("attachment; filename=\"pubmed-issue-{issue}.xml\""),
    ))
}

pub async fn batch(Valid(input): Valid<Batch>) -> laravel::Result<Response> {
    let mut ids = input.publication_ids;
    if !(1..=100).contains(&ids.len()) || ids.iter().any(|id| *id <= 0) {
        return Err(laravel::abort_with(
            422,
            "Choose between 1 and 100 valid publication IDs.",
        ));
    }
    ids.sort_unstable();
    ids.dedup();
    let articles: Vec<ArticleMetadata> = metadata::released()
        .filter(col("publications.id").is_in(ids.clone()) & col("publications.version_stage").ne("retracted"))
        .order_by("publications.id")
        .get()
        .await?;
    if articles.len() != ids.len() {
        return Err(laravel::abort(404));
    }
    Ok(metadata::xml_response(export(&articles)?)
        .with_header("content-disposition", "attachment; filename=\"pubmed-batch.xml\""))
}

fn export(articles: &[ArticleMetadata]) -> laravel::Result<String> {
    if articles.is_empty() {
        return Err(laravel::abort(404));
    }
    let mut xml = String::from(XML_START);
    for article in articles {
        write_article(&mut xml, article)?;
    }
    xml.push_str("</ArticleSet>");
    Ok(xml)
}

fn write_article(xml: &mut String, article: &ArticleMetadata) -> laravel::Result<()> {
    let date = article
        .published
        .ok_or_else(|| laravel::abort_with(422, "A publication date is required for PubMed XML."))?;
    let issn = article
        .issn
        .as_deref()
        .filter(|issn| !issn.is_empty())
        .or(article.eissn.as_deref())
        .filter(|issn| !issn.is_empty())
        .ok_or_else(|| laravel::abort_with(422, "A journal ISSN is required for PubMed XML."))?;
    xml.push_str("<Article><Journal>");
    text(xml, "PublisherName", &article.publisher);
    text(xml, "JournalTitle", &article.journal);
    text(xml, "Issn", issn);
    if let Some(volume) = &article.volume {
        text(xml, "Volume", volume);
    }
    if let Some(issue) = &article.issue {
        text(xml, "Issue", issue);
    }
    xml.push_str(r#"<PubDate PubStatus="epublish">"#);
    text(xml, "Year", &date.year().to_string());
    text(xml, "Month", &format!("{:02}", date.month()));
    text(xml, "Day", &format!("{:02}", date.day()));
    xml.push_str("</PubDate></Journal>");
    text(xml, "ArticleTitle", &article.title);
    if let Some(pages) = &article.pages {
        let (first, last) = pages.split_once(['–', '-']).unwrap_or((pages, ""));
        if !first.trim().is_empty() {
            text(xml, "FirstPage", first.trim());
        }
        if !last.trim().is_empty() {
            text(xml, "LastPage", last.trim());
        }
    }
    if let Some(language) = &article.language {
        text(xml, "Language", language);
    }
    let authors = article.authors();
    if !authors.is_empty() {
        xml.push_str("<AuthorList>");
        for author in authors {
            let (given, surname) = metadata::split_author(&author);
            xml.push_str("<Author>");
            if given.is_empty() {
                xml.push_str(r#"<FirstName EmptyYN="Y"/>"#);
            } else {
                text(xml, "FirstName", given);
            }
            text(xml, "LastName", surname);
            xml.push_str("</Author>");
        }
        xml.push_str("</AuthorList>");
    }
    xml.push_str("<ArticleIdList>");
    if let Some(doi) = &article.doi {
        xml.push_str(r#"<ArticleId IdType="doi">"#);
        metadata::escape(xml, doi);
        xml.push_str("</ArticleId>");
    }
    xml.push_str(r#"<ArticleId IdType="pii">"#);
    xml.push_str(&article.publication_id.unwrap_or(article.id).to_string());
    xml.push_str("</ArticleId></ArticleIdList>");
    if !article.summary.is_empty() {
        text(xml, "Abstract", &article.summary);
    }
    xml.push_str("</Article>");
    Ok(())
}
