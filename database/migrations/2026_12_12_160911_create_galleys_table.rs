use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("galleys", |table| {
            table.id();
            table.foreign_id("publication_id").constrained().cascade_on_delete();
            table.string("label").length(50);
            table.string("locale").length(10).default("en");
            table.string("file_path").default("");
            table.string("mime_type").length(100).default("");
            table.big_integer("file_size").nullable();
            table.string("original_filename").nullable();
            table.string("remote_url").nullable();
            table.boolean("is_approved").default(false);
            table.integer("sequence").default(0);
            table.big_integer("download_count").default(0);
            table.timestamp("last_downloaded_at").nullable();
            table.timestamps();
            table.soft_deletes();
            table.index(["publication_id", "sequence"]);
        })
        .await
}
