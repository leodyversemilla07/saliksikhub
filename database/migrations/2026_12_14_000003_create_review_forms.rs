use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("journal_review_forms", |table| {
        table.id();
        table.foreign_id("journal_id").constrained().cascade_on_delete();
        table.string("title").length(120);
        table.json("questions");
        table.boolean("is_active").default(true);
        table.timestamps();
        table.index(["journal_id", "is_active"]);
    }).await?;

    tx.schema().alter("review_rounds", |table| {
        table.json("review_form").nullable();
    }).await?;

    tx.schema().alter("reviews", |table| {
        table.json("form_answers").nullable();
    }).await
}
