use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("review_rounds", |table| {
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.integer("number");
        table.primary(["manuscript_id", "number"]);
        table.string("manuscript_path").nullable();
        table.timestamp("closed_at").nullable();
        table.timestamps();
    }).await?;
    tx.schema().alter("reviews", |table| {
        table.timestamp("response_due_date").nullable();
    }).await?;
    tx.query(include_str!("../legacy_review_rounds.sql")).unprepared().await?;
    Ok(())
}
