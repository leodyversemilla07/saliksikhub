use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::{CacheHeaders, LimitUploads};
use laravel::prelude::*;

use crate::http::handlers::{
    administration, announcement_admin, announcements, branding, catalog_admin, checkout, cms_admin, copyediting,
    decisions, discussions, editorial, galleys, install, issues, journals, member_admin, menus, notifications,
    payment_history, payment_refunds, paypal_checkout, production, publication_versions, publications,
    reader_subscriptions, reviews, search_index, session, submissions, subscription_checkout, subscription_plans,
    subscriptions, themes, usage,
};
use crate::http::middleware::record_usage::track;

use super::account;

pub fn routes(route: &mut Router) {
    route.get("/", journals::home);
    route.get("/robots.txt", search_index::robots);
    route.get("/sitemap.xml", search_index::sitemap);
    route.get("/install", install::show);
    route.post("/install", install::store);
    account::routes(route);
    route.middleware(Authenticate).group(|route| {
        route.get("/notifications", notifications::index);
        route.get("/api/notifications", notifications::recent);
        route.post("/api/notifications/read-all", notifications::read_all);
        route.post("/api/notifications/{id}/read", notifications::read);
        route.post("/notifications/{id}/open", notifications::open);
        route.middleware(RequireVerifiedEmail).group(|route| {
            route.get("/dashboard", session::dashboard);
            route.get("/admin", administration::index);
            route.get("/payments", payment_history::index);
            route.get("/payments/paypal/{id}/return", paypal_checkout::approve);
            route.get("/payments/paypal/{id}/cancel", paypal_checkout::cancel);
            route.get("/my/subscriptions", reader_subscriptions::index);
            route.delete(
                "/my/subscriptions/{journal}/auto-renewal",
                reader_subscriptions::destroy,
            );
            route.post(
                "/journals/{journal}/subscriptions/{plan}/checkout",
                subscription_checkout::store,
            );
            route.get("/admin/payments", payment_history::platform);
            route.get("/admin/payments/{id}/refunds", payment_refunds::index);
            route.post("/admin/payments/{id}/refunds", payment_refunds::store);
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
            route.get("/admin/journals/{journal}/payments", payment_history::journal);
            route.get("/admin/journals/{id}/edit", catalog_admin::journal);
            route.put("/admin/journals/{id}", catalog_admin::update_journal);
            route.get("/admin/journals/{journal}/review-forms", reviews::forms::index);
            route.post("/admin/journals/{journal}/review-forms", reviews::forms::store);
            route.put("/admin/journals/{journal}/review-forms/{form}", reviews::forms::update);
            route.delete("/admin/journals/{id}", catalog_admin::destroy_journal);
            route.post("/admin/journals/{id}/toggle-status", catalog_admin::toggle_journal);
            route.post("/admin/journals/{id}/logo", branding::upload_journal);
            route.post("/admin/journals/{id}/cover", branding::upload_cover);
            route.post("/admin/journals/{id}/select", administration::select);
            route.get("/admin/journals/{journal}/subscriptions", subscriptions::index);
            route.post("/admin/journals/{journal}/subscriptions", subscriptions::store);
            route.put(
                "/admin/journals/{journal}/subscriptions/{subscription}",
                subscriptions::update,
            );
            route.post(
                "/admin/journals/{journal}/subscription-plans",
                subscription_plans::store,
            );
            route.put(
                "/admin/journals/{journal}/subscription-plans/{plan}",
                subscription_plans::update,
            );
            route.patch(
                "/admin/journals/{journal}/legacy-subscription-plans/{plan}",
                subscription_plans::legacy::update,
            );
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
            route.get("/statistics", usage::index);
            route.get("/statistics/export", usage::export);
            route.get("/statistics/manuscripts/{id}", usage::show);
            route.get("/statistics/manuscripts/{id}/export", usage::export_article);
            route.get("/editor/issues", issues::index);
            route.get("/editor/issues/create", issues::create);
            route.post("/editor/issues", issues::store);
            route.get("/editor/issues/{id}", issues::show);
            route.put("/editor/issues/{id}", issues::update);
            route.post("/editor/issues/{id}/assign-manuscripts", issues::assign);
            route.delete("/editor/issues/{issue}/manuscripts/{manuscript}", issues::unassign);
            route.get("/editor/manuscripts", editorial::index);
            route.get("/editor/manuscripts/{id}", editorial::show);
            route.get("/editor/manuscripts/{id}/discussions", discussions::index);
            route.get("/editor/manuscripts/{id}/discussions/{thread}", discussions::show);
            route
                .post("/editor/manuscripts/{id}/discussions", discussions::store)
                .middleware(LimitUploads::megabytes(31));
            route.put(
                "/editor/manuscripts/{id}/discussions/{thread}/participants",
                discussions::participants::update,
            );
            route
                .get(
                    "/editor/manuscripts/{id}/discussions/{thread}/attachments/{attachment}",
                    discussions::attachments::show,
                )
                .middleware(CacheHeaders::new().private().no_store());
            route
                .post(
                    "/editor/manuscripts/{id}/discussions/{thread}/replies",
                    discussions::reply,
                )
                .middleware(LimitUploads::megabytes(31));
            route.get("/author/manuscripts/{id}/discussions", discussions::index);
            route.get("/author/manuscripts/{id}/discussions/{thread}", discussions::show);
            route
                .post("/author/manuscripts/{id}/discussions", discussions::store)
                .middleware(LimitUploads::megabytes(31));
            route
                .get(
                    "/author/manuscripts/{id}/discussions/{thread}/attachments/{attachment}",
                    discussions::attachments::show,
                )
                .middleware(CacheHeaders::new().private().no_store());
            route
                .post(
                    "/author/manuscripts/{id}/discussions/{thread}/replies",
                    discussions::reply,
                )
                .middleware(LimitUploads::megabytes(31));
            route.get("/editor/manuscripts/{id}/download", editorial::download);
            route.post(
                "/editor/manuscripts/{id}/start-copyediting",
                production::start_copyediting,
            );
            route
                .post("/editor/manuscripts/{id}/upload-finalized", production::upload)
                .middleware(LimitUploads::megabytes(21));
            route.get("/editor/manuscripts/{id}/copyediting", copyediting::show);
            route.post("/editor/manuscripts/{id}/copyediting/assignee", copyediting::assign);
            route
                .post("/editor/manuscripts/{id}/copyediting/files", copyediting::store)
                .middleware(LimitUploads::megabytes(21));
            route
                .get(
                    "/editor/manuscripts/{id}/copyediting/files/{file}",
                    copyediting::download,
                )
                .middleware(CacheHeaders::new().private().no_store());
            route.post("/editor/manuscripts/{id}/copyediting/handoff", copyediting::handoff);
            route.get("/editor/manuscripts/{id}/prepare-publication", production::show);
            route.post("/editor/manuscripts/{id}/prepare-publication", production::publish);
            route.get("/editor/manuscripts/{id}/versions", publication_versions::index);
            route.post("/editor/manuscripts/{id}/versions", publication_versions::store);
            route.post(
                "/editor/manuscripts/{id}/versions/initial",
                publication_versions::prepare_initial,
            );
            route.put(
                "/editor/manuscripts/{id}/versions/{version}",
                publication_versions::update,
            );
            route.put(
                "/editor/manuscripts/{id}/versions/{version}/access",
                publication_versions::access::update,
            );
            route.post(
                "/editor/manuscripts/{id}/versions/{version}/publish",
                publication_versions::publish,
            );
            route.post(
                "/editor/manuscripts/{id}/versions/{version}/schedule",
                publication_versions::lifecycle::schedule,
            );
            route.delete(
                "/editor/manuscripts/{id}/versions/{version}/schedule",
                publication_versions::lifecycle::cancel,
            );
            route.post(
                "/editor/manuscripts/{id}/versions/{version}/retract",
                publication_versions::lifecycle::retract,
            );
            route
                .post("/editor/manuscripts/{id}/versions/{version}/galleys", galleys::store)
                .middleware(LimitUploads::megabytes(21));
            route.post(
                "/editor/manuscripts/{id}/versions/{version}/external-galleys",
                galleys::external::store,
            );
            route.put(
                "/editor/manuscripts/{id}/versions/{version}/external-galleys/{galley}",
                galleys::external::update,
            );
            route.get(
                "/editor/manuscripts/{id}/versions/{version}/galleys/{galley}",
                galleys::preview,
            );
            route.post(
                "/editor/manuscripts/{id}/versions/{version}/galleys/{galley}/approve",
                galleys::approve,
            );
            route.delete(
                "/editor/manuscripts/{id}/versions/{version}/galleys/{galley}",
                galleys::destroy,
            );
            route.get("/editor/manuscripts/{id}/decision", decisions::show);
            route.post("/editor/manuscripts/{id}/decision", decisions::store);
            route.get("/editor/manuscripts/{id}/decisions", decisions::show);
            route.get("/editor/manuscripts/{id}/initial-screening", editorial::screen);
            route.post("/editor/manuscripts/{id}/initial-screening", editorial::store_screening);
            route.get("/editor/manuscripts/{id}/assign-reviewers", reviews::assignments);
            route.post("/editor/manuscripts/{id}/assign-reviewers", reviews::assign);
            route.get("/editor/manuscripts/{id}/reviews", reviews::assignments);
            route
                .post("/editor/manuscripts/{id}/review-rounds", reviews::rounds::store)
                .middleware(LimitUploads::megabytes(51));
            route.get(
                "/editor/manuscripts/{id}/review-rounds/{round}/download",
                reviews::rounds::download,
            );
            route.get(
                "/editor/manuscripts/{id}/review-rounds/{round}/files/{position}",
                reviews::files::show,
            );
            route.get("/reviewer", reviews::index);
            route.get("/reviewer/reviews", reviews::index);
            route.get("/reviewer/reviews/history", reviews::history);
            route.get("/reviewer/reviews/{id}", reviews::show);
            route.post(
                "/editor/manuscripts/{id}/reviews/{review}/actions",
                reviews::actions::store,
            );
            route.get(
                "/editor/manuscripts/{id}/reviews/{review}/conversation",
                reviews::conversation::show,
            );
            route
                .post(
                    "/editor/manuscripts/{id}/reviews/{review}/conversation",
                    reviews::conversation::store,
                )
                .middleware(LimitUploads::megabytes(31));
            route
                .get(
                    "/editor/manuscripts/{id}/reviews/{review}/conversation/attachments/{attachment}",
                    reviews::conversation::download,
                )
                .middleware(CacheHeaders::new().private().no_store());
            route.get("/reviewer/reviews/{review}/conversation", reviews::conversation::show);
            route
                .post("/reviewer/reviews/{review}/conversation", reviews::conversation::store)
                .middleware(LimitUploads::megabytes(31));
            route
                .get(
                    "/reviewer/reviews/{review}/conversation/attachments/{attachment}",
                    reviews::conversation::download,
                )
                .middleware(CacheHeaders::new().private().no_store());
            route.get("/reviewer/reviews/{id}/download", reviews::download);
            route.get(
                "/reviewer/reviews/{id}/files/{position}",
                reviews::files::show_for_reviewer,
            );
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
            route.post("/author/manuscripts/{id}/payments/{fee}", checkout::store);
            route.get("/author/manuscripts/{id}/download", submissions::download);
            route.get("/author/manuscripts/{id}/approve", production::author_proof);
            route.get("/author/manuscripts/{id}/proof", production::download_proof);
            route.post("/author/manuscripts/{id}/approve", production::approve);
            route.post(
                "/author/manuscripts/{id}/proof-corrections",
                production::request_corrections,
            );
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
    route.get("/journals/{journal}/subscriptions", reader_subscriptions::show);
    route.get("/journals/{journal}/favicon", themes::favicon);
    route.get("/journals/{journal}/assets/{kind}", branding::public_asset);
    route.get("/announcements", announcements::index);
    route.get("/announcements/{slug}", announcements::show);
    route.get("/archives", publications::archives);
    route.get("/current", publications::current);
    route.get("/issues/{slug}", publications::issue);
    route.middleware(track).group(|route| {
        route.get("/manuscripts/{slug}/pdf", publications::pdf);
        route.get("/manuscripts/{slug}/galleys/{galley}", publications::galley);
        route.get("/galleys/{id}/view", galleys::view);
        route.get("/galleys/{id}/download", galleys::download);
        route.get("/manuscripts/{slug}", publications::article);
        route.get("/publications/{id}", publications::permanent_article);
        route.get("/publications/{id}/pdf", publications::permanent_pdf);
        route.get("/publications/{id}/galleys/{galley}", publications::permanent_galley);
    });
    route.get("/search", publications::search);

    route.fallback(async || laravel::abort(404));
}
