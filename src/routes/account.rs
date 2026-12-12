use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{passwords, profile, registration, session, two_factor, verification};

pub(super) fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", session::show);
        route.post("/login", session::store);
        route.get("/two-factor-challenge", two_factor::challenge);
        route
            .post("/two-factor-challenge", two_factor::verify)
            .middleware(Throttle::per_minute(15).bucket("two-factor-challenge"));
        route.get("/register", registration::show);
        route
            .post("/register", registration::store)
            .middleware(Throttle::per_minute(6).bucket("register"));
        route.get("/forgot-password", passwords::request);
        route
            .post("/forgot-password", passwords::send)
            .middleware(Throttle::per_minute(6).bucket("send-reset"));
        route.get("/reset-password/{token}", passwords::edit);
        route
            .post("/reset-password", passwords::update)
            .middleware(Throttle::per_minute(6).bucket("reset"));
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", session::destroy);
        route.get("/profile", profile::edit);
        route.patch("/profile", profile::update_profile);
        route.delete("/profile", profile::destroy);
        route.get("/profile/avatar", profile::show_avatar);
        route.post("/profile/avatar", profile::upload_avatar);
        route.put("/user/password", profile::update_password);
        route.get("/user/two-factor-authentication", two_factor::settings);
        route
            .post("/user/two-factor-authentication", two_factor::start)
            .middleware(Throttle::per_minute(10).bucket("two-factor-setup"));
        route
            .post("/user/confirmed-two-factor-authentication", two_factor::confirm)
            .middleware(Throttle::per_minute(10).bucket("two-factor-confirm"));
        route
            .delete("/user/two-factor-authentication", two_factor::disable)
            .middleware(Throttle::per_minute(10).bucket("two-factor-disable"));
        route
            .post("/user/two-factor-recovery-codes", two_factor::regenerate)
            .middleware(Throttle::per_minute(10).bucket("two-factor-recovery"));
        route.get("/verify-email", verification::notice);
        route
            .post("/verify-email", verification::resend)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", verification::verify)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));
    });
}
