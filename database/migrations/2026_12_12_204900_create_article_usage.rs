use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("article_usage", |table| {
        table.id();
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.date("date");
        table.big_integer("article_views").default(0);
        table.big_integer("full_text_requests").default(0);
        table.unique(["manuscript_id", "date"]);
        table.index(["date"]);
    }).await
}
