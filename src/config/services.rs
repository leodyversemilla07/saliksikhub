use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sushi {
    #[env("SUSHI_REGISTRY_URL")]
    pub registry_url: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct Harvesting {
    #[env("OAI_REPOSITORY_IDENTIFIER")]
    pub identifier: Option<String>,
    #[env("OAI_ADMIN_EMAIL")]
    pub admin_email: Option<String>,
}

#[derive(Clone, Section)]
pub struct Crossref {
    #[env("CROSSREF_USERNAME")]
    pub username: Option<String>,
    #[env("CROSSREF_PASSWORD")]
    pub password: Option<String>,
    #[env("CROSSREF_DOI_PREFIX")]
    pub prefix: Option<String>,
    #[env("CROSSREF_DEPOSITOR_NAME")]
    pub depositor: Option<String>,
    #[env("CROSSREF_DEPOSITOR_EMAIL")]
    pub email: Option<String>,
}

#[derive(Clone, Section)]
pub struct Datacite {
    #[env("DATACITE_USERNAME")]
    pub username: Option<String>,
    #[env("DATACITE_PASSWORD")]
    pub password: Option<String>,
    #[env("DATACITE_DOI_PREFIX")]
    pub prefix: Option<String>,
}
