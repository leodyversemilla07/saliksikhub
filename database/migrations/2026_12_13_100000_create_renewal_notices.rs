use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().alter("subscriptions", |table| {
        table.index(["status", "date_end", "id"]);
    }).await?;
    tx.schema().create("subscription_renewal_notices", |table| {
        table.id();
        table.foreign_id("journal_id").constrained().cascade_on_delete();
        table.foreign_id("user_id").constrained().cascade_on_delete();
        table.date("date_end");
        table.boolean("email_pending").default(false);
        table.timestamp("email_lease_until").nullable();
        table.timestamp("emailed_at").nullable();
        table.timestamps();
        table.unique(["journal_id", "user_id", "date_end"]);
        table.index(["email_pending", "id"]);
    }).await
}
