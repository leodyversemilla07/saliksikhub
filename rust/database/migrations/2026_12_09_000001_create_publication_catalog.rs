use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema().create("issues", |table| {
        table.id();
        table.foreign_id("journal_id").nullable().constrained().null_on_delete();
        table.foreign_id("user_id").constrained().cascade_on_delete();
        table.integer("volume_number");
        table.integer("issue_number");
        table.string("issue_title");
        table.string("slug").nullable().unique();
        table.text("description");
        table.date("publication_date").nullable();
        table.string("cover_image").nullable();
        table.string("doi").nullable();
        table.string("theme").nullable();
        table.text("editorial_note").nullable();
        table.string("status").default("draft");
        table.text("resolution_notes").nullable();
        table.timestamps();
        table.unique(["journal_id", "volume_number", "issue_number"]);
        table.index(["journal_id", "status", "publication_date"]);
    }).await?;

    tx.schema().create("manuscripts", |table| {
        table.id();
        table.foreign_id("journal_id").nullable().constrained().null_on_delete();
        table.foreign_id("issue_id").nullable().constrained().null_on_delete();
        table.foreign_id("user_id").constrained().cascade_on_delete();
        table.string("title");
        table.string("slug").nullable().unique();
        table.text("authors");
        table.text("abstract");
        table.text("keywords");
        table.string("status").default("submitted");
        table.date("publication_date").nullable();
        table.string("doi").nullable().unique();
            table.string("volume").length(50).nullable();
            table.string("issue").length(50).nullable();
        table.string("page_range").nullable();
        table.string("final_pdf_path").nullable();
            table.timestamp("final_manuscript_uploaded_at").nullable();
            table.date("author_approval_date").nullable();
            table.string("manuscript_path").nullable();
            table.timestamp("submission_date").nullable();
            table.decimal("plagiarism_score", 5, 2).nullable();
            table.decimal("grammar_score", 5, 2).nullable();
            table.text("scope_assessment").nullable();
            table.text("initial_screening_notes").nullable();
            table.foreign_id("screened_by").nullable().references("users").null_on_delete();
            table.timestamp("screened_at").nullable();
            table.timestamp("decision_date").nullable();
            table.text("decision_comments").nullable();
            table.timestamp("revised_at").nullable();
        table.timestamp("published_at").nullable();
        table.timestamps();
        table.index(["journal_id", "status", "publication_date"]);
    }).await
}
