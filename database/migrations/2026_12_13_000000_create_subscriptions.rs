use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("subscription_types", |table| {
        table.id();
        table.foreign_id("journal_id").nullable().constrained().restrict_on_delete();
        table.string("name");
        table.text("description").nullable();
        table.big_integer("cost_minor");
        table.string("currency").length(3);
        table.integer("duration_months");
        table.string("subscription_type");
        table.boolean("format_online").default(true);
        table.boolean("format_print").default(false);
        table.integer("concurrent_users").nullable();
        table.boolean("is_active").default(true);
        table.integer("sequence").default(0);
        table.timestamps();
        table.index(["journal_id", "sequence"]);
    }).await?;
    tx.schema().create("subscriptions", |table| {
        table.id();
        table.foreign_id("subscription_type_id").constrained().restrict_on_delete();
        table.foreign_id("user_id").nullable().constrained().null_on_delete();
        table.foreign_id("institution_id").nullable().constrained().restrict_on_delete();
        table.date("date_start");
        table.date("date_end");
        table.string("status");
        table.text("ip_ranges").nullable();
        table.string("domain").nullable();
        table.boolean("auto_renew").default(false);
        table.timestamp("renewal_reminder_sent_at").nullable();
        table.text("notes").nullable();
        table.timestamps();
        table.index(["subscription_type_id", "status", "date_start", "date_end"]);
        table.index(["user_id", "status", "date_end"]);
    }).await
}
