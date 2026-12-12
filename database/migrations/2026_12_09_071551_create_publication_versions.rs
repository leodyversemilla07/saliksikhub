use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("publications", |table| {
            table.id();
            table.foreign_id("manuscript_id").constrained().cascade_on_delete();
            table.integer("version_major").default(1);
            table.integer("version_minor").default(0);
            table.string("version_stage").default("preprint");
            table.string("status").default("draft");
            table.string("access_status").default("open");
            table.date("embargo_date").nullable();
            table.string("title").nullable();
            table.text("abstract").nullable();
            table.text("keywords").nullable();
            table.string("language").length(10).default("en");
            table.string("license_url").nullable();
            table.text("copyright_holder").nullable();
            table.integer("copyright_year").nullable();
            table.date("date_published").nullable();
            table.date("date_submitted").nullable();
            table.date("date_accepted").nullable();
            table.string("pages").nullable();
            table.integer("page_start").nullable();
            table.integer("page_end").nullable();
            table.string("url_path").nullable();
            table.string("cover_image").nullable();
            table.string("final_pdf_path").nullable();
            table.text("retraction_reason").nullable();
            table.timestamps();
            table.soft_deletes();
            table.unique(["manuscript_id", "version_major", "version_minor"]);
        })
        .await?;
    tx.schema()
        .alter("manuscripts", |table| {
            table.foreign_id("current_publication_id").nullable().references("publications").null_on_delete();
        })
        .await?;
    db::query!(tx, "
        INSERT INTO publications (
            manuscript_id, version_stage, status, title, abstract, keywords, date_published,
            pages, final_pdf_path, created_at, updated_at
        )
        SELECT id, 'published', 'published', title, abstract, keywords, publication_date,
            page_range, final_pdf_path, COALESCE(published_at, created_at), updated_at
        FROM manuscripts WHERE status IN ('published', 'published_online_first')
    ").insert().await?;
    db::query!(tx, "
        UPDATE manuscripts SET current_publication_id =
            (SELECT id FROM publications WHERE manuscript_id = manuscripts.id)
        WHERE status IN ('published', 'published_online_first')
    ").update().await?;
    Ok(())
}
