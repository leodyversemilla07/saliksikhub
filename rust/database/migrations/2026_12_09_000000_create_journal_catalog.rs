use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {

    tx.schema().create("institutions", |table| {
        table.id();
        table.string("name");
        table.string("slug").unique();
        table.string("domain").nullable().unique();
        table.string("abbreviation").length(50).nullable();
        table.string("logo_path").nullable();
        table.text("address").nullable();
        table.string("contact_email").nullable();
        table.string("website").nullable();
        table.json("settings").nullable();
        table.boolean("is_active").default(true);
        table.timestamps();
    }).await?;

    tx.schema().create("journals", |table| {
        table.id();
        table.foreign_id("institution_id").constrained().cascade_on_delete();
        table.string("name");
        table.string("slug");
        table.string("abbreviation").length(50).nullable();
        table.text("description").nullable();
        table.string("issn").length(20).nullable();
        table.string("eissn").length(20).nullable();
        table.string("logo_path").nullable();
        table.string("cover_image_path").nullable();
        table.text("submission_guidelines").nullable();
        table.text("review_policy").nullable();
        table.string("publication_frequency").length(100).nullable();
        table.json("settings").nullable();
        table.json("theme_settings").nullable();
        table.boolean("is_active").default(true);
        table.timestamps();
        table.unique(["institution_id", "slug"]);
    }).await?;

    tx.schema().create("journal_pages", |table| {
        table.id();
        table.foreign_id("journal_id").constrained().cascade_on_delete();
        table.string("title");
        table.string("slug");
        table.string("type").default("custom");
        table.text("meta_description").nullable();
        table.string("meta_keywords").nullable();
        table.boolean("is_published").default(true);
        table.boolean("show_in_menu").default(true);
        table.integer("menu_order").default(0);
        table.timestamps();
        table.unique(["journal_id", "slug"]);
    }).await?;

    tx.schema().create("journal_page_sections", |table| {
        table.id();
        table.foreign_id("journal_page_id").constrained().cascade_on_delete();
        table.string("name");
        table.string("type");
        table.json("content").nullable();
        table.json("settings").nullable();
        table.integer("order").default(0);
        table.boolean("is_visible").default(true);
        table.timestamps();
        table.index(["journal_page_id", "order"]);
    }).await?;

    tx.schema().create("announcements", |table| {
        table.id();
        table.foreign_id("journal_id").constrained().cascade_on_delete();
        table.foreign_id("user_id").constrained().cascade_on_delete();
        table.string("title");
        table.string("slug").unique();
        table.text("content");
        table.text("excerpt").nullable();
        table.string("type").default("general");
        table.boolean("is_pinned").default(false);
        table.boolean("is_published").default(false);
        table.timestamp("published_at").nullable();
        table.timestamp("expires_at").nullable();
        table.timestamps();
        table.index(["journal_id", "is_published"]);
    }).await
}
