use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::{LimitUploads, PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    administration, announcement_admin, announcements, cms_admin, decisions, editorial, install, issues, journals,
    member_admin, passwords, production, publications, registration, reviews, session, submissions, verification,
};

pub fn routes(route: &mut Router) {
    route.get("/", journals::home);
    route.get("/install", install::show);
    route.post("/install", install::store);
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", session::show);
        route.post("/login", session::store);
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
        route.get("/verify-email", verification::notice);
        route
            .post("/verify-email", verification::resend)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", verification::verify)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));
        route.middleware(RequireVerifiedEmail).group(|route| {
            route.get("/dashboard", session::dashboard);
            route.get("/admin", administration::index);
            route.post("/admin/journals/{id}/select", administration::select);
            route.get("/admin/journals/{journal}/cms/pages", cms_admin::index);
            route.get("/admin/journals/{journal}/cms/pages/create", cms_admin::create);
            route.post("/admin/journals/{journal}/cms/pages", cms_admin::store);
            route.get("/admin/journals/{journal}/cms/pages/{page}", cms_admin::edit);
            route.put("/admin/journals/{journal}/cms/pages/{page}", cms_admin::update);
            route.delete("/admin/journals/{journal}/cms/pages/{page}", cms_admin::destroy);
            route.post(
                "/admin/journals/{journal}/cms/pages/{page}/sections",
                cms_admin::store_section,
            );
            route.put(
                "/admin/journals/{journal}/cms/pages/{page}/sections/{section}",
                cms_admin::update_section,
            );
            route.delete(
                "/admin/journals/{journal}/cms/pages/{page}/sections/{section}",
                cms_admin::destroy_section,
            );
            route.get("/admin/journal-users", member_admin::index);
            route.post("/admin/journal-users", member_admin::store);
            route.put("/admin/journal-users/{id}", member_admin::update);
            route.delete("/admin/journal-users/{id}", member_admin::destroy);
            route.get("/admin/announcements", announcement_admin::index);
            route.get("/admin/announcements/create", announcement_admin::create);
            route.post("/admin/announcements", announcement_admin::store);
            route.get("/admin/announcements/{id}/edit", announcement_admin::edit);
            route.put("/admin/announcements/{id}", announcement_admin::update);
            route.delete("/admin/announcements/{id}", announcement_admin::destroy);
            route.get("/editor", editorial::index);
            route.get("/editor/issues", issues::index);
            route.get("/editor/issues/create", issues::create);
            route.post("/editor/issues", issues::store);
            route.get("/editor/issues/{id}", issues::show);
            route.put("/editor/issues/{id}", issues::update);
            route.post("/editor/issues/{id}/assign-manuscripts", issues::assign);
            route.delete("/editor/issues/{issue}/manuscripts/{manuscript}", issues::unassign);
            route.get("/editor/manuscripts", editorial::index);
            route.get("/editor/manuscripts/{id}", editorial::show);
            route.get("/editor/manuscripts/{id}/download", editorial::download);
            route.post(
                "/editor/manuscripts/{id}/start-copyediting",
                production::start_copyediting,
            );
            route
                .post("/editor/manuscripts/{id}/upload-finalized", production::upload)
                .middleware(LimitUploads::megabytes(21));
            route.get("/editor/manuscripts/{id}/prepare-publication", production::show);
            route.post("/editor/manuscripts/{id}/prepare-publication", production::publish);
            route.get("/editor/manuscripts/{id}/decision", decisions::show);
            route.post("/editor/manuscripts/{id}/decision", decisions::store);
            route.get("/editor/manuscripts/{id}/decisions", decisions::show);
            route.get("/editor/manuscripts/{id}/initial-screening", editorial::screen);
            route.post("/editor/manuscripts/{id}/initial-screening", editorial::store_screening);
            route.get("/editor/manuscripts/{id}/assign-reviewers", reviews::assignments);
            route.post("/editor/manuscripts/{id}/assign-reviewers", reviews::assign);
            route.get("/editor/manuscripts/{id}/reviews", reviews::assignments);
            route.get("/reviewer", reviews::index);
            route.get("/reviewer/reviews", reviews::index);
            route.get("/reviewer/reviews/history", reviews::history);
            route.get("/reviewer/reviews/{id}", reviews::show);
            route.get("/reviewer/reviews/{id}/download", reviews::download);
            route.post("/reviewer/reviews/{id}/accept", reviews::accept);
            route.post("/reviewer/reviews/{id}/decline", reviews::decline);
            route.post("/reviewer/reviews/{id}/save-draft", reviews::draft);
            route.post("/reviewer/reviews/{id}/request-extension", reviews::extension);
            route.post("/reviewer/reviews/{id}/submit", reviews::submit);
            route.get("/author", submissions::index);
            route.get("/author/manuscripts/index", submissions::index);
            route.get("/author/manuscripts/create", submissions::create);
            route.post("/author/manuscripts", submissions::store);
            route.get("/author/manuscripts/{id}", submissions::show);
            route.get("/author/manuscripts/{id}/download", submissions::download);
            route.get("/author/manuscripts/{id}/approve", production::author_proof);
            route.get("/author/manuscripts/{id}/proof", production::download_proof);
            route.post("/author/manuscripts/{id}/approve", production::approve);
            route.get("/author/manuscripts/{id}/revision", submissions::revise);
            route.post("/author/manuscripts/{id}/revision", submissions::store_revision);
        });
    });
    route.get("/page/{slug}", journals::show);
    route.get("/api/journals", journals::index);
    route.post("/journals/{journal}/switch", journals::switch);
    route.get("/announcements", announcements::index);
    route.get("/announcements/{slug}", announcements::show);
    route.get("/archives", publications::archives);
    route.get("/current", publications::current);
    route.get("/issues/{slug}", publications::issue);
    route.get("/manuscripts/{slug}/pdf", publications::pdf);
    route.get("/manuscripts/{slug}", publications::article);
    route.get("/search", publications::search);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
