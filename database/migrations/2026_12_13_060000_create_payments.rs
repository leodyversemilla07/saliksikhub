use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("payments", |table| {
        table.id();
        table.foreign_id("user_id").nullable().constrained().null_on_delete();
        table.foreign_id("journal_id").nullable().constrained().null_on_delete();
        table.foreign_id("manuscript_id").nullable().constrained().null_on_delete();
        table.string("payment_type");
        table.big_integer("amount_minor");
        table.string("currency").length(3);
        table.string("status");
        table.string("payment_gateway").nullable();
        table.string("transaction_id").nullable().unique();
        table.string("gateway_transaction_id").nullable();
        table.string("payment_method").nullable();
        table.timestamp("paid_at").nullable();
        table.big_integer("refunded_amount_minor").nullable();
        table.timestamp("refunded_at").nullable();
        table.timestamp("expires_at").nullable();
        table.text("description").nullable();
        table.text("notes").nullable();
        table.json("metadata").nullable();
        table.string("checkout_key").nullable().unique();
        table.string("stripe_session_id").nullable().unique();
        table.timestamps();
        table.index(["user_id", "id"]);
        table.index(["journal_id", "id"]);
        table.index(["manuscript_id", "payment_type", "status"]);
        table.index(["payment_gateway", "gateway_transaction_id"]);
    }).await?;

    tx.schema().alter("subscriptions", |table| {
        table.foreign_id("payment_id").nullable().constrained().null_on_delete();
    }).await
}
