use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema().create("sushi_credentials", |table| {
        table.id();
        table.foreign_id("institution_id").constrained().cascade_on_delete();
        table.string("requestor_id").length(128);
        table.string("api_key_hash").length(64);
        table.timestamps();
        table.unique(["institution_id", "requestor_id"]);
    }).await?;
    tx.schema().create("counter_daily_usage", |table| {
        table.id();
        table.foreign_id("manuscript_id").constrained().cascade_on_delete();
        table.foreign_id("journal_id").constrained().cascade_on_delete();
        table.foreign_id("institution_id").constrained().cascade_on_delete();
        table.date("date");
        table.string("access_type").length(20);
        table.big_integer("total_investigations").default(0);
        table.big_integer("unique_investigations").default(0);
        table.big_integer("total_requests").default(0);
        table.big_integer("unique_requests").default(0);
        table.unique(["manuscript_id", "journal_id", "institution_id", "date", "access_type"]).name("counter_daily_resource_date");
        table.index(["institution_id", "date"]);
    }).await?;
    tx.schema().create("counter_session_usage", |table| {
        table.id();
        table.date("date");
        table.string("fingerprint").length(64).unique();
        table.timestamp("last_view").nullable();
        table.timestamp("last_request").nullable();
        table.index(["date"]);
    }).await?;
    tx.schema().create("counter_reporting_start", |table| {
        table.id();
        table.date("date");
    }).await
}
