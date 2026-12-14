use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().alter("journals", |table| {
        table.string("review_mode").length(32).default("single_anonymous");
        table.boolean("review_reminders").default(false);
    }).await?;

    tx.schema().alter("review_rounds", |table| {
        table.string("review_mode").length(32).default("legacy");
    }).await?;

    tx.schema().alter("reviews", |table| {
        table.timestamp("response_reminded_for").nullable();
        table.timestamp("report_reminded_for").nullable();
    }).await
}
