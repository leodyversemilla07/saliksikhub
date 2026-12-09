use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema().create("platform_settings", |table| {
        table.id();
        table.string("platform_name");
        table.string("platform_tagline").nullable();
        table.text("platform_description").nullable();
        table.string("admin_email").nullable();
        table.timestamps();
    }).await?;

    tx.schema().create("journal_user", |table| {
        table.id();
        table.foreign_id("journal_id").constrained().cascade_on_delete();
        table.foreign_id("user_id").constrained().cascade_on_delete();
        table.string("role").length(100);
        table.boolean("is_active").default(true);
        table.timestamp("assigned_at").nullable();
        table.timestamps();
        table.unique(["journal_id", "user_id", "role"]);
    }).await
}
