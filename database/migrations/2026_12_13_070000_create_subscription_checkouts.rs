use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("subscription_types", |table| {
            table.boolean("self_service").default(false);
        })
        .await?;
    tx.schema()
        .create("subscription_checkouts", |table| {
            table.foreign_id("payment_id").constrained().cascade_on_delete();
            table.primary(["payment_id"]);
            table.foreign_id("subscription_type_id").constrained().restrict_on_delete();
            table.integer("duration_months");
            table.index(["subscription_type_id"]);
        })
        .await
}
