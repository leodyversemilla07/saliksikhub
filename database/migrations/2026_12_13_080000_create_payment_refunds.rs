use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("payment_refunds", |table| {
        table.id();
        table.foreign_id("payment_id").constrained().restrict_on_delete();
        table.foreign_id("requested_by").nullable().references("users").null_on_delete();
        table.string("request_key").nullable().unique();
        table.string("stripe_refund_id").nullable().unique();
        table.big_integer("amount_minor");
        table.string("status");
        table.string("reason").nullable();
        table.timestamps();
        table.index(["payment_id", "status"]);
    }).await
}
