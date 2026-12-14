use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().alter("manuscript_discussions", |table| {
        table.boolean("restricted").default(false);
        table.foreign_id("created_by").nullable().references("users").null_on_delete();
    }).await?;

    tx.schema().create("manuscript_discussion_participants", |table| {
        table.foreign_id("discussion_id").references("manuscript_discussions").cascade_on_delete();
        table.foreign_id("user_id").constrained().cascade_on_delete();
        table.primary(["discussion_id", "user_id"]);
    }).await?;

    tx.schema().create("manuscript_discussion_attachments", |table| {
        table.id();
        table.foreign_id("message_id").references("manuscript_discussion_messages").cascade_on_delete();
        table.string("path");
        table.string("name");
        table.index(["message_id"]);
    }).await
}
