use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().alter("galleys", |table| {
        table.text("remote_url").nullable().change();
    }).await
}
