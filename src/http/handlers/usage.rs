use std::collections::BTreeMap;

use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Serialize;

use super::{editorial, journals::Journal};
use crate::models::User;

#[laravel::query]
pub struct Filters {
    start_date: Option<Date>,
    end_date: Option<Date>,
    page: Option<u64>,
}

#[derive(Clone, Copy, Serialize)]
struct Period {
    start_date: Date,
    end_date: Date,
}

impl Period {
    fn from_filters(filters: &Filters) -> laravel::Result<Self> {
        let end_date = filters.end_date.unwrap_or_else(|| laravel::now().date());
        let start_date = match filters.start_date {
            Some(date) => date,
            None => end_date.checked_sub(1.year())?,
        };
        if start_date > end_date {
            return Err(laravel::abort_with(
                422,
                "Start date must be on or before the end date.",
            ));
        }
        Ok(Self { start_date, end_date })
    }
}

#[derive(db::FromRow, Serialize)]
struct Article {
    id: i64,
    title: String,
}

#[derive(Default, Serialize)]
struct Counts {
    article_views: i64,
    full_text_requests: i64,
}

impl Counts {
    fn add(&mut self, views: i64, requests: i64) {
        self.article_views += views;
        self.full_text_requests += requests;
    }
}

#[derive(db::FromRow, Serialize)]
struct ArticleTotals {
    id: i64,
    title: String,
    article_views: i64,
    full_text_requests: i64,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    render(journal, None, filters).await
}

pub async fn show(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Page> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let article = article(journal.id, id).await?;
    render(journal, Some(article), filters).await
}

pub async fn export(
    user: Authenticated<User>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Response> {
    let journal = editorial::editing_journal(&user, &request).await?;
    csv(journal.id, None, Period::from_filters(&filters)?).await
}

pub async fn export_article(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Query(filters): Query<Filters>,
    request: Request,
) -> laravel::Result<Response> {
    let journal = editorial::editing_journal(&user, &request).await?;
    article(journal.id, id).await?;
    csv(journal.id, Some(id), Period::from_filters(&filters)?).await
}

async fn article(journal: i64, id: i64) -> laravel::Result<Article> {
    db::table("manuscripts")
        .filter(col("journal_id").eq(journal) & col("id").eq(id))
        .select(["id", "title"])
        .first()
        .await?
        .or_abort(404)
}

async fn render(journal: Journal, article: Option<Article>, filters: Filters) -> laravel::Result<Page> {
    let period = Period::from_filters(&filters)?;
    let query = dataset(journal.id, article.as_ref().map(|record| record.id), period);
    let daily: Vec<(Date, i64, i64)> = query
        .clone()
        .select([col("article_usage.date").alias("date")])
        .add_select(sums())
        .group_by(["article_usage.date"])
        .get()
        .await?;
    let mut totals = Counts::default();
    let mut monthly = BTreeMap::<String, Counts>::new();
    for (date, views, requests) in daily {
        totals.add(views, requests);
        monthly
            .entry(format!("{:04}-{:02}", date.year(), date.month()))
            .or_default()
            .add(views, requests);
    }
    let page = filters.page.unwrap_or(1).clamp(1, 1_000_000);
    let (article_rows, last_page) = if article.is_none() {
        let (total,): (i64,) = query
            .clone()
            .select([col("manuscripts.id").count_distinct()])
            .first()
            .await?
            .or_abort(500)?;
        let rows: Vec<ArticleTotals> = article_totals(query).for_page(page, 20).get().await?;
        (rows, u64::try_from(total)?.div_ceil(20).max(1))
    } else {
        (Vec::new(), 1)
    };
    Ok(inertia::render(
        "UsageReport",
        props! {
            journal => journal, article => article, totals => totals, monthly => monthly, articles => article_rows,
            period => period, page => page, lastPage => last_page,
        },
    ))
}

async fn csv(journal: i64, id: Option<i64>, period: Period) -> laravel::Result<Response> {
    let mut csv = String::from("Article ID,Article title,Article views,Full-text requests\r\n");
    if let Some(id) = id {
        let record = article(journal, id).await?;
        let (views, requests): (i64, i64) = dataset(journal, Some(id), period)
            .select(sums())
            .first()
            .await?
            .or_abort(500)?;
        write_row(&mut csv, id, &record.title, views, requests);
    } else {
        let rows: Vec<ArticleTotals> = article_totals(dataset(journal, None, period)).get().await?;
        for row in rows {
            write_row(&mut csv, row.id, &row.title, row.article_views, row.full_text_requests);
        }
    }
    Ok(csv
        .with_header("content-type", "text/csv; charset=utf-8")
        .with_header(
            "content-disposition",
            format!(
                "attachment; filename=\"usage-{}-{}.csv\"",
                period.start_date, period.end_date
            ),
        )
        .with_header("cache-control", "private, no-store"))
}

fn write_row(csv: &mut String, id: i64, title: &str, views: i64, requests: i64) {
    let escaped = title.replace('"', "\"\"");
    let prefix = if title.trim_start().starts_with(['=', '+', '-', '@']) || title.starts_with(['\t', '\r', '\n']) {
        "'"
    } else {
        ""
    };
    csv.push_str(&format!("{id},\"{prefix}{escaped}\",{views},{requests}\r\n"));
}

fn dataset(journal: i64, id: Option<i64>, period: Period) -> db::Builder {
    let query = db::table("article_usage")
        .join(
            "manuscripts",
            col("manuscripts.id").eq(col("article_usage.manuscript_id")),
        )
        .filter(
            col("manuscripts.journal_id").eq(journal)
                & col("article_usage.date").ge(period.start_date)
                & col("article_usage.date").le(period.end_date),
        );
    match id {
        Some(id) => query.filter(col("manuscripts.id").eq(id)),
        None => query,
    }
}

fn article_totals(query: db::Builder) -> db::Builder {
    query
        .select(["manuscripts.id", "manuscripts.title"])
        .add_select(sums())
        .group_by(["manuscripts.id", "manuscripts.title"])
        .order_by(col("full_text_requests").desc())
        .order_by(col("article_views").desc())
        .order_by("manuscripts.id")
}

fn sums() -> [db::Selection; 2] {
    [
        db::raw!("CAST(COALESCE(SUM(article_usage.article_views), 0) AS BIGINT)").alias("article_views"),
        db::raw!("CAST(COALESCE(SUM(article_usage.full_text_requests), 0) AS BIGINT)").alias("full_text_requests"),
    ]
}
