use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("journal_menus", |table| {
            table.id();
            table.foreign_id("journal_id").constrained().cascade_on_delete();
            table.foreign_id("parent_id").nullable().references("journal_menus").cascade_on_delete();
            table.string("label");
            table.string("url").length(500).nullable();
            table.foreign_id("journal_page_id").nullable().constrained().null_on_delete();
            table.string("location").default("header");
            table.integer("order").default(0);
            table.boolean("is_active").default(true);
            table.boolean("open_in_new_tab").default(false);
            table.timestamps();
            table.index(["journal_id", "location", "order"]);
            table.index(["parent_id"]);
        })
        .await
}
