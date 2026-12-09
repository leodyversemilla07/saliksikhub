use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema().create("editorial_decisions", |table| {
        table.id();
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.foreign_id("editor_id").references("users").cascade_on_delete();
        table.timestamp("decision_date").nullable();
        table.string("decision_type");
        table.text("comments_to_author").nullable();
        table.string("decision_file_path").nullable();
        table.date("revision_deadline").nullable();
        table.string("status").default("Pending");
        table.timestamps();
        table.index(["manuscript_id", "decision_date"]);
    }).await?;

    tx.schema().create("manuscript_revisions", |table| {
        table.id();
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.integer("version").default(1);
        table.string("previous_status").nullable();
        table.string("manuscript_path").nullable();
        table.timestamp("submitted_at");
        table.text("comments").nullable();
        table.foreign_id("user_id").constrained().cascade_on_delete();
        table.timestamps();
        table.unique(["manuscript_id", "version"]);
    }).await
}
