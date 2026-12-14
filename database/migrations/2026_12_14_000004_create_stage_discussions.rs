use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("manuscript_discussions", |table| {
        table.id();
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.string("stage").length(20);
        table.string("audience").length(20);
        table.string("subject").length(160);
        table.timestamps();
        table.index(["manuscript_id", "updated_at"]);
    }).await?;

    tx.schema().create("manuscript_discussion_messages", |table| {
        table.id();
        table.foreign_id("discussion_id").references("manuscript_discussions").cascade_on_delete();
        table.foreign_id("sender_id").nullable().references("users").null_on_delete();
        table.string("sender_role").length(20);
        table.text("body");
        table.timestamps();
        table.index(["discussion_id", "id"]);
    }).await
}
