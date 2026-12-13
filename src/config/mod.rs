use laravel::config::Section;

mod cors;
mod database;
pub mod services;

#[derive(Section)]
pub(crate) struct ReverseProxy {
    #[env("APP_TRUSTED_PROXIES")]
    pub trusted_proxies: Option<String>,
}
