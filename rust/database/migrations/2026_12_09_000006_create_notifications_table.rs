use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notifications", |table| {
            table.string("id").length(36).primary();
            table.string("type");
            table.string("notifiable_type");
            table.foreign_id("notifiable_id").references("users").cascade_on_delete();
            table.json("data");
            table.timestamp("read_at").nullable();
            table.timestamps();
            table.index(["notifiable_type", "notifiable_id", "created_at"]);
            table.index(["notifiable_type", "notifiable_id", "read_at"]);
        })
        .await
}
