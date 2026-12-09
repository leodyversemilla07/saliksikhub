use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::{LimitUploads, PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    administration, announcement_admin, announcements, branding, catalog_admin, cms_admin, decisions, editorial,
    install, issues, journals, member_admin, menus, notifications, passwords, production, profile, publications,
    registration, reviews, search_index, session, submissions, themes, two_factor, verification,
};

pub fn routes(route: &mut Router) {
    route.get("/", journals::home);
    route.get("/robots.txt", search_index::robots);
    route.get("/sitemap.xml", search_index::sitemap);
    route.get("/install", install::show);
    route.post("/install", install::store);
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
        route.get("/profile/avatar", profile::show_avatar);
        route.post("/profile/avatar", profile::upload_avatar);
        route.get("/notifications", notifications::index);
        route.get("/api/notifications", notifications::recent);
        route.post("/api/notifications/read-all", notifications::read_all);
        route.post("/api/notifications/{id}/read", notifications::read);
        route.post("/notifications/{id}/open", notifications::open);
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
            route.get("/admin/institutions", catalog_admin::institutions);
            route.get("/admin/institutions/create", catalog_admin::new_institution);
            route.post("/admin/institutions", catalog_admin::store_institution);
            route.get("/admin/institutions/{id}", catalog_admin::institution);
            route.get("/admin/institutions/{id}/edit", catalog_admin::institution);
            route.put("/admin/institutions/{id}", catalog_admin::update_institution);
            route.delete("/admin/institutions/{id}", catalog_admin::destroy_institution);
            route.post("/admin/institutions/{id}/logo", branding::upload_institution);
            route.get("/admin/journals", catalog_admin::journals);
            route.get("/admin/journals/create", catalog_admin::new_journal);
            route.post("/admin/journals", catalog_admin::store_journal);
            route.get("/admin/journals/{id}", catalog_admin::journal);
            route.get("/admin/journals/{id}/edit", catalog_admin::journal);
            route.put("/admin/journals/{id}", catalog_admin::update_journal);
            route.delete("/admin/journals/{id}", catalog_admin::destroy_journal);
            route.post("/admin/journals/{id}/toggle-status", catalog_admin::toggle_journal);
            route.post("/admin/journals/{id}/logo", branding::upload_journal);
            route.post("/admin/journals/{id}/cover", branding::upload_cover);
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
            route.get("/admin/journals/{journal}/cms/menus", menus::index);
            route.post("/admin/journals/{journal}/cms/menus", menus::store);
            route.put("/admin/journals/{journal}/cms/menus/{item}", menus::update);
            route.delete("/admin/journals/{journal}/cms/menus/{item}", menus::destroy);
            route.post("/admin/journals/{journal}/cms/menus/reorder", menus::reorder);
            route.get("/admin/journals/{journal}/cms/theme", themes::edit);
            route.put("/admin/journals/{journal}/cms/theme", themes::update);
            route.post("/admin/journals/{journal}/cms/theme/favicon", themes::upload_favicon);
            route.post("/admin/journals/{journal}/cms/theme/reset", themes::reset);
            route.get("/admin/journals/{journal}/cms/theme/preview.css", themes::preview);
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
    route.get("/about/journal", async |request: Request| {
        journals::named_page(request, "about", "About the journal").await
    });
    route.get("/editorial-board", async |request: Request| {
        journals::named_page(request, "editorial_board", "Editorial board").await
    });
    route.get("/submissions", async |request: Request| {
        journals::named_page(request, "submission_guidelines", "Submission guidelines").await
    });
    route.get("/contact", async |request: Request| {
        journals::named_page(request, "contact", "Contact").await
    });
    route.get("/api/journals", journals::index);
    route.get("/api/menu", menus::public_index);
    route.post("/journals/{journal}/switch", journals::switch);
    route.get("/journals/{journal}/favicon", themes::favicon);
    route.get("/journals/{journal}/assets/{kind}", branding::public_asset);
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
