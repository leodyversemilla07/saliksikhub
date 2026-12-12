use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("dois", |table| {
        table.id();
        table.string("doiable_type");
        table.big_integer("doiable_id");
        table.string("doi").unique();
        table.string("prefix").length(50);
        table.string("suffix");
        table.string("status").default("assigned");
        table.string("registration_agency").nullable();
        table.timestamp("registered_at").nullable();
        table.text("registration_response").nullable();
        table.text("error_message").nullable();
        table.integer("retry_count").default(0);
        table.json("metadata").nullable();
        table.timestamps();
        table.soft_deletes();
        table.index(["doiable_type", "doiable_id"]);
    }).await
}
