use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("review_round_files", |table| {
        table.big_integer("manuscript_id");
        table.integer("round_number");
        table.integer("position");
        table.string("path");
        table.string("name");
        table.primary(["manuscript_id", "round_number", "position"]);
        table.foreign(["manuscript_id", "round_number"])
            .references("review_rounds", ["manuscript_id", "number"])
            .cascade_on_delete();
    }).await?;

    tx.schema().alter("review_rounds", |table| {
        table.boolean("anonymized").default(false);
    }).await
}
