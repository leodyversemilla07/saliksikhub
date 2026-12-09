use laravel::db::{self, AnyTransaction};
use laravel::str::Str;

const EXPERTISES: [&str; 36] = [
    "Artificial Intelligence", "Machine Learning", "Data Science", "Software Engineering",
    "Cybersecurity", "Cloud Computing", "Internet of Things", "Blockchain", "Computer Networks",
    "Database Systems", "Human-Computer Interaction", "Environmental Science", "Climate Change",
    "Biodiversity Conservation", "Sustainable Agriculture", "Renewable Energy", "Marine Biology",
    "Public Health", "Epidemiology", "Nursing", "Mental Health", "Economics", "Sociology",
    "Anthropology", "Political Science", "History", "Philosophy", "Education", "Curriculum Development",
    "Indigenous Studies", "Gender Studies", "Urban Planning", "Business Management", "Marketing",
    "Finance", "Entrepreneurship",
];

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema().alter("users", |table| {
        table.string("avatar").nullable();
        table.boolean("email_notification_enabled").default(true);
    }).await?;
    tx.schema().create("expertises", |table| {
        table.id();
        table.string("name").unique();
        table.string("slug").unique();
        table.timestamps();
    }).await?;
    tx.schema().create("expertise_user", |table| {
        table.id();
        table.foreign_id("expertise_id").references("expertises").cascade_on_delete();
        table.foreign_id("user_id").constrained().cascade_on_delete();
        table.timestamps();
        table.unique(["expertise_id", "user_id"]);
    }).await?;

    let now = laravel::now().timestamp();
    for name in EXPERTISES {
        let slug = name.slug();
        db::query!(tx, "INSERT INTO expertises (name, slug, created_at, updated_at) VALUES ({name}, {slug}, {now}, {now})")
            .insert().await?;
    }
    Ok(())
}
