use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().alter("payments", |table| {
        table.string("paypal_order_id").nullable().unique();
        table.timestamp("paypal_capture_started_at").nullable();
    }).await?;
    tx.schema().alter("payment_refunds", |table| {
        table.string("paypal_refund_id").nullable().unique();
    }).await
}
