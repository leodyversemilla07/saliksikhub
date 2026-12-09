use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("user_two_factor", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.unique(["user_id"]);
            table.text("secret");
            table.text("recovery_codes");
            table.big_integer("last_used_step");
            table.timestamp("confirmed_at");
        })
        .await
}
