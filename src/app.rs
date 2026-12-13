use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::config::ReverseProxy;
use crate::http::middleware::HandleInertiaRequests;
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            if let Some(proxies) = config.section::<ReverseProxy>().trusted_proxies.as_deref()
                && let Err(error) =
                    middleware.try_trust_proxies(proxies.split(',').map(str::trim).filter(|ip| !ip.is_empty()))
            {
                tracing::warn!(%error, "Invalid APP_TRUSTED_PROXIES setting");
            }
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .with_errors(|errors, _| {
            errors.dont_flash(["code"]);
        })
}

pub fn create() -> Application {
    configure().create()
}
