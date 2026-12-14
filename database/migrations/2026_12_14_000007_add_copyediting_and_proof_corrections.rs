use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().alter("manuscripts", |table| {
        table.foreign_id("copyeditor_id").nullable().references("users").null_on_delete();
        table.integer("proof_version").default(0);
    }).await?;
    tx.schema().create("copyediting_files", |table| {
        table.id();
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.string("path");
        table.string("name");
        table.boolean("is_final").default(false);
        table.timestamp("handed_off_at").nullable();
        table.timestamps();
        table.index(["manuscript_id", "id"]);
    }).await?;
    tx.schema().create("proof_correction_requests", |table| {
        table.id();
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.integer("proof_version");
        table.string("proof_path");
        table.text("comments");
        table.timestamps();
        table.unique(["manuscript_id", "proof_version"]);
    }).await
}
