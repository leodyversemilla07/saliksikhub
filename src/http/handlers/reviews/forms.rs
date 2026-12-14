use std::collections::BTreeMap;

use laravel::db::{self, col, values};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde::Serialize;
use serde_json::Value;

use super::super::administration;
use crate::models::User;

pub(super) type Answers = BTreeMap<String, Option<String>>;

#[derive(db::FromRow, Serialize)]
struct Template {
    id: i64,
    title: String,
    questions: Value,
    is_active: bool,
}

#[derive(db::FromRow, Serialize)]
pub(super) struct Snapshot {
    title: String,
    questions: Value,
}

#[derive(db::FromRow, Serialize)]
pub(super) struct Choice {
    id: i64,
    title: String,
}

#[laravel::input]
#[derive(Serialize)]
struct Question {
    #[validate(required, max_length(240))]
    prompt: String,
    required: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Fields {
    #[validate(required, max_length(120))]
    title: String,
    #[validate(required, bail, min_items(1), max_items(12))]
    questions: Vec<Question>,
    is_active: bool,
}

#[laravel::query]
pub struct Filters {
    form: Option<i64>,
}

pub async fn index(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Query(filters): Query<Filters>,
) -> laravel::Result<Page> {
    let journal = administration::for_journal(&user, journal).await?;
    let forms: Vec<Template> = templates(journal.id).order_by("title").order_by("id").get().await?;
    let selected = match filters.form {
        Some(id) => Some(forms.iter().find(|form| form.id == id).or_abort(404)?),
        None => None,
    };
    Ok(inertia::render(
        "AdminReviewForms",
        props! { journal => journal, forms => &forms, selected => selected },
    ))
}

pub async fn store(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Valid(form): Valid<Fields>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    let now = laravel::now().timestamp();
    let id = templates(journal)
        .insert_get_id(
            values! {
                journal_id: journal, title: &form.title, questions: db::Value::json(&form.questions),
                is_active: form.is_active, created_at: now, updated_at: now,
            },
            "id",
        )
        .await?;
    Ok(redirect(journal, id))
}

pub async fn update(
    user: Authenticated<User>,
    Params((journal, id)): Params<(i64, i64)>,
    Valid(form): Valid<Fields>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    let updated = templates(journal)
        .filter(col("id").eq(id))
        .update(values! {
            title: &form.title, questions: db::Value::json(&form.questions),
            is_active: form.is_active, updated_at: laravel::now().timestamp(),
        })
        .await?;
    if updated == 0 {
        return Err(laravel::abort(404));
    }
    Ok(redirect(journal, id))
}

pub(super) async fn choices(journal: i64) -> laravel::Result<Vec<Choice>> {
    templates(journal)
        .filter(col("is_active").eq(true))
        .select(["id", "title"])
        .order_by("title")
        .order_by("id")
        .get()
        .await
}

pub(super) async fn snapshot(journal: i64, id: i64) -> laravel::Result<Snapshot> {
    let Some(form) = templates(journal)
        .filter(col("id").eq(id) & col("is_active").eq(true))
        .select(["title", "questions"])
        .first()
        .await?
    else {
        laravel::validation::invalid!(review_form_id => "Choose an active review form from this journal.");
    };
    Ok(form)
}

pub(super) fn validate_answers(
    snapshot: Option<&Value>,
    answers: Option<&Answers>,
    submitted: bool,
) -> laravel::Result<()> {
    let questions = snapshot
        .and_then(|form| form["questions"].as_array())
        .map_or(&[][..], Vec::as_slice);
    let keys: Vec<_> = (0..questions.len()).map(|index| format!("q{index}")).collect();
    if answers.is_some_and(|answers| answers.keys().any(|key| !keys.contains(key))) {
        laravel::validation::invalid!(form_answers => "Use the questions assigned to this review.");
    }
    if submitted {
        let mut errors = InvalidInput::new();
        for (question, key) in questions.iter().zip(&keys) {
            let answer = answers.and_then(|answers| answers.get(key)).and_then(Option::as_deref);
            if question["required"].as_bool() == Some(true) && answer.is_none_or(|text| text.trim().is_empty()) {
                errors.add(
                    format!("form_answers.{key}"),
                    "Answer this question before submitting your review.",
                );
            }
        }
        if !errors.is_empty() {
            return Err(errors.into());
        }
    }
    Ok(())
}

fn templates(journal: i64) -> db::Builder {
    db::table("journal_review_forms").filter(col("journal_id").eq(journal))
}

fn redirect(journal: i64, id: i64) -> Redirect {
    Redirect::to(format!("/admin/journals/{journal}/review-forms?form={id}"))
}
