use laravel::db::{self, col, values};
use laravel::http::{Method, Next, middleware};
use laravel::prelude::*;

use crate::counter;

#[derive(Clone, Copy)]
pub(crate) enum Usage {
    Article(i64),
    FullText { manuscript: i64, galley: Option<i64> },
}

impl Usage {
    pub(crate) fn response(self, response: impl IntoResponse) -> Response {
        let mut response = response.into_response();
        response.extensions_mut().insert(self);
        response
    }
}

#[middleware]
pub async fn track(request: Request, next: Next) -> Response {
    let eligible = request.method() == Method::GET
        && !["purpose", "sec-purpose"]
            .iter()
            .any(|key| request.header(*key).is_some_and(|v| v.contains("prefetch")))
        && !request.header("user-agent").is_some_and(|agent| {
            let agent = agent.to_ascii_lowercase();
            ["bot", "spider", "crawler", "slurp"]
                .iter()
                .any(|term| agent.contains(term))
        });
    let session =
        if eligible && request.header("sec-gpc") != Some("1") && !counter::crawler(request.header("user-agent")) {
            request
                .session()
                .ok()
                .zip(request.encrypter().ok())
                .map(|(session, encrypter)| counter::reader_key(&session.id(), encrypter.key()))
        } else {
            None
        };
    let mut response = next.run(request).await;
    if let Some(usage) = response.extensions_mut().remove::<Usage>() {
        let successful = response.status() == 200
            || (matches!(usage, Usage::FullText { .. })
                && response.status() == 206
                && response
                    .headers()
                    .get("content-range")
                    .is_some_and(|range| range.as_bytes().starts_with(b"bytes 0-")));
        if eligible && successful {
            if let Err(error) = record(usage).await {
                tracing::warn!(?error, "article usage could not be recorded");
            }
            if let Some(reader) = session {
                let (manuscript, download) = match usage {
                    Usage::Article(id) => (id, false),
                    Usage::FullText { manuscript, .. } => (manuscript, true),
                };
                if let Err(error) = counter::record(manuscript, download, &reader).await {
                    tracing::warn!(?error, "COUNTER usage could not be recorded");
                }
            }
        }
    }
    response
}

async fn record(usage: Usage) -> laravel::Result<()> {
    let (manuscript, article_views, full_text_requests, galley) = match usage {
        Usage::Article(manuscript) => (manuscript, 1_i64, 0_i64, None),
        Usage::FullText { manuscript, galley } => (manuscript, 0, 1, galley),
    };
    let now = laravel::now();
    db::transaction(async |_| {
        db::table("article_usage").upsert(values! {
            manuscript_id: manuscript, date: now.date(), article_views: article_views, full_text_requests: full_text_requests,
        }, ["manuscript_id", "date"], values! {
            article_views: db::raw!("article_usage.article_views + excluded.article_views"),
            full_text_requests: db::raw!("article_usage.full_text_requests + excluded.full_text_requests"),
        }).await?;
        if let Some(galley) = galley {
            db::table("galleys").filter(col("id").eq(galley)).update(values! {
                download_count: db::raw!("download_count + 1"), last_downloaded_at: now.timestamp(),
            }).await?;
        }
        Ok(())
    }).await
}
