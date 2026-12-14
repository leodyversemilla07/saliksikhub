use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().alter("reviews", |table| {
        table.timestamp("requested_due_date").nullable();
    }).await?;
    tx.schema().create("review_activity", |table| {
        table.id();
        table.foreign_id("review_id").references("reviews").cascade_on_delete();
        table.foreign_id("actor_id").nullable().references("users").null_on_delete();
        table.string("action").length(24);
        table.string("detail");
        table.timestamps();
        table.index(["review_id", "id"]);
    }).await?;
    tx.schema().alter("manuscript_discussions", |table| {
        table.foreign_id("review_id").nullable().references("reviews").cascade_on_delete();
        table.unique(["review_id"]);
    }).await
}
