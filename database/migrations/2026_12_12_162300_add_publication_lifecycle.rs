use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("publications", |table| {
            table.date("date_retracted").nullable();
            table.index(["status", "date_published"]);
        })
        .await
}
