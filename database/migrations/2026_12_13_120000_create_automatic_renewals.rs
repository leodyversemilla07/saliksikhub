use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("subscription_renewal_cards", |table| {
        table.foreign_id("subscription_id").constrained().cascade_on_delete();
        table.primary(["subscription_id"]);
        table.string("stripe_customer_id");
        table.string("stripe_payment_method_id");
    }).await?;
    tx.schema().alter("subscription_checkouts", |table| {
        table.boolean("save_card").default(false);
        table.foreign_id("renewing_subscription_id").nullable().references("subscriptions").restrict_on_delete();
        table.unique(["renewing_subscription_id"]);
    }).await?;
    tx.schema().alter("payments", |table| {
        table.string("stripe_intent_id").nullable().unique();
    }).await
}
