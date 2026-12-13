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

#[derive(Clone, Section)]
pub struct Stripe {
    #[env("STRIPE_SECRET")]
    pub secret: Option<String>,
    #[env("STRIPE_WEBHOOK_SECRET")]
    pub webhook_secret: Option<String>,
    #[env("STRIPE_SUBSCRIPTION_AUTO_RENEW", default = false)]
    pub subscription_auto_renew: bool,
}

#[derive(Clone, Section)]
pub struct Paypal {
    #[env("PAYPAL_CLIENT_ID")]
    pub client_id: Option<String>,
    #[env("PAYPAL_SECRET")]
    pub secret: Option<String>,
    #[env("PAYPAL_WEBHOOK_ID")]
    pub webhook_id: Option<String>,
    #[env("PAYPAL_MODE", default = "sandbox")]
    pub mode: String,
}

#[derive(Clone, Section)]
pub struct ManuscriptFees {
    #[env("SUBMISSION_FEE_MINOR")]
    pub submission: Option<i64>,
    #[env("PUBLICATION_FEE_MINOR")]
    pub publication: Option<i64>,
    #[env("MANUSCRIPT_FEE_CURRENCY", default = "USD")]
    pub currency: String,
}
