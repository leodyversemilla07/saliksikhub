use std::path::Path;

use laravel::db::{self, col, values};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use serde::Serialize;

use super::{editorial, review_query, reviewer_journal, rounds, with_file_access};
use crate::models::User;

#[derive(db::FromRow, Serialize)]
pub(super) struct Supplement {
    round_number: i32,
    position: i32,
    name: String,
}

#[derive(db::FromRow)]
struct StoredSupplement {
    path: String,
    name: String,
}

pub async fn show(
    user: Authenticated<User>,
    Params((id, number, position)): Params<(i64, i32, i32)>,
    request: Request,
) -> laravel::Result<FileResponse> {
    let journal = editorial::editing_journal(&user, &request).await?;
    let manuscripts = rounds::manuscript_row(journal.id, id).select(["id"]);
    download(
        db::table("review_round_files as rf")
            .filter(col("rf.manuscript_id").is_in(manuscripts) & col("rf.round_number").eq(number)),
        position,
    )
    .await
}

pub async fn show_for_reviewer(
    user: Authenticated<User>,
    Params((id, position)): Params<(i64, i32)>,
    request: Request,
) -> laravel::Result<FileResponse> {
    let journal = reviewer_journal(&user, &request).await?;
    download(
        for_review(with_file_access(review_query(journal.id, user.id, id))),
        position,
    )
    .await
}

async fn download(query: db::Builder, position: i32) -> laravel::Result<FileResponse> {
    let file: StoredSupplement = query
        .filter(col("rf.position").eq(position))
        .select(["rf.path", "rf.name"])
        .first()
        .await?
        .or_abort(404)?;
    Ok(storage::download(&file.path)?.name(&file.name))
}

pub(super) async fn list(query: db::Builder) -> laravel::Result<Vec<Supplement>> {
    query
        .select(["rf.round_number", "rf.position", "rf.name"])
        .order_by(col("rf.round_number").desc())
        .order_by("rf.position")
        .get()
        .await
}

pub(super) fn for_manuscript(id: i64) -> db::Builder {
    db::table("review_round_files as rf").filter(col("rf.manuscript_id").eq(id))
}

pub(super) fn for_review(review: db::Builder) -> db::Builder {
    review.join(
        "review_round_files as rf",
        col("rf.manuscript_id").eq(col("rr.manuscript_id")) & col("rf.round_number").eq(col("rr.number")),
    )
}

pub(super) async fn attach(id: i64, number: i32, paths: &[String]) -> laravel::Result<()> {
    for (index, path) in paths.iter().enumerate() {
        let position = index + 1;
        let extension = Path::new(path)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("bin");
        let name = format!("supplement-{position}.{extension}");
        db::table("review_round_files")
            .insert(
                values! { manuscript_id: id, round_number: number, position: position as i32, path: path, name: name },
            )
            .await?;
    }
    Ok(())
}
