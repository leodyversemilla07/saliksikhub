use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema().create("reviews", |table| {
        table.id();
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.foreign_id("reviewer_id").references("users").cascade_on_delete();
        table.integer("review_round").default(1);
        table.timestamp("invitation_sent_at").nullable();
        table.string("invitation_response").nullable();
        table.timestamp("response_date").nullable();
        table.timestamp("review_submitted_at").nullable();
        table.timestamp("due_date").nullable();
        table.boolean("extension_requested").default(false);
        table.text("extension_reason").nullable();
        table.text("decline_reason").nullable();
        table.string("recommendation").nullable();
        table.text("confidential_comments").nullable();
        table.text("author_comments").nullable();
        table.small_integer("quality_rating").nullable();
        table.small_integer("originality_rating").nullable();
        table.small_integer("methodology_rating").nullable();
        table.small_integer("significance_rating").nullable();
        table.string("annotated_file_path").nullable();
        table.string("status").default("invited");
        table.timestamps();
        table.timestamp("deleted_at").nullable();
        table.unique(["manuscript_id", "reviewer_id", "review_round"]);
        table.index(["reviewer_id", "status", "due_date"]);
    }).await
}
