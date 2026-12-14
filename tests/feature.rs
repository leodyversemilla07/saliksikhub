use app::models::User;
use laravel::db::{self, values};
use laravel::testing::prelude::*;

#[laravel::test]
async fn journal_pages_and_announcements_are_scoped_to_the_active_journal(app: Application) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let author = User::factory().create().await?;
    let about = db::table("journal_pages")
        .insert_get_id(
            values! {
                journal_id: primary, title: "About the first journal", slug: "about", type: "about",
            },
            "id",
        )
        .await?;
    db::table("journal_page_sections")
        .insert(values! {
            journal_page_id: about, name: "Introduction", type: "text",
            content: db::Value::json(json!({ "text": "Public journal introduction" })),
        })
        .await?;
    db::table("journal_page_sections")
        .insert(values! {
            journal_page_id: about, name: "Hidden content", type: "text", is_visible: false,
            content: db::Value::json(json!({ "text": "Hidden journal introduction" })),
        })
        .await?;
    db::table("journal_pages")
        .insert(values! {
            journal_id: primary, title: "Draft content", slug: "draft", is_published: false,
        })
        .await?;
    db::table("announcements")
        .insert(values! {
            journal_id: secondary, user_id: author.id, title: "Conference",
            slug: "conference", content: "Public announcement", is_published: true,
        })
        .await?;
    db::table("announcements")
        .insert(values! {
            journal_id: secondary, user_id: author.id, title: "Closed call",
            slug: "closed", content: "Expired announcement", is_published: true,
            expires_at: "2000-01-01 00:00:00",
        })
        .await?;

    let first_journal = json!({ "selected_journal_id": primary });
    app.get("/page/about")
        .with_session(first_journal.clone())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Journal")
        .equals("page.title", "About the first journal")
        .equals("sections.0.content.text", "Public journal introduction")
        .missing("sections.1");
    app.get("/page/draft")
        .with_session(first_journal.clone())
        .await
        .assert_status(404);
    app.get("/sitemap.xml")
        .await
        .assert_ok()
        .assert_see_html("/page/about</loc>")
        .assert_dont_see_html("/page/draft");
    app.get("/announcements/conference")
        .with_session(first_journal)
        .await
        .assert_status(404);
    app.get("/announcements/closed")
        .with_session(json!({ "selected_journal_id": secondary }))
        .await
        .assert_status(404);

    let switched = app.post(format!("/journals/{secondary}/switch")).await;
    switched
        .assert_redirect_to("/")
        .assert_session_has("selected_journal_id", secondary);
    app.get("/announcements/conference")
        .with_cookies_from(&switched)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Announcement")
        .equals("announcement.title", "Conference")
        .equals("announcement.author", &author.name);
    Ok(())
}

#[laravel::test]
async fn published_articles_and_issues_can_be_found_without_leaking_drafts_or_other_journals(
    app: Application,
) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let author = User::factory().create().await?;
    let issue = db::table("issues")
        .insert_get_id(
            values! {
                journal_id: primary, user_id: author.id, volume_number: 1, issue_number: 1,
                issue_title: "First issue", slug: "first-issue", description: "Research", status: "published",
                publication_date: "2026-02-05",
            },
            "id",
        )
        .await?;
    for (journal_id, slug, status) in [
        (primary, "public-paper", "published"),
        (primary, "early-paper", "published_online_first"),
        (primary, "draft-paper", "submitted"),
        (secondary, "other-paper", "published"),
    ] {
        db::table("manuscripts")
            .insert(values! {
                journal_id: journal_id, issue_id: (slug != "early-paper").then_some(issue), user_id: author.id, slug: slug, status: status,
                title: "Marine conservation", authors: "A. Santos", abstract: "An abstract", keywords: "coast",
                publication_date: "2026-02-05",
            })
            .await?;
    }

    let session = json!({ "selected_journal_id": primary });
    app.get("/issues/first-issue")
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Issue")
        .equals("articles.0.slug", "public-paper")
        .missing("articles.1");
    app.get("/search?q=conservation")
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Search")
        .equals("articles.0.slug", "early-paper")
        .equals("articles.1.slug", "public-paper")
        .missing("articles.2");
    app.get("/manuscripts/public-paper")
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Article")
        .equals("article.abstract", "An abstract");
    app.get("/manuscripts/public-paper")
        .await
        .assert_ok()
        .assert_head()
        .title("Marine conservation · primary")
        .meta("description", "An abstract")
        .meta("citation_journal_title", "primary")
        .meta("citation_author", "A. Santos")
        .meta("citation_publication_date", "2026/02/05")
        .schema("ScholarlyArticle");
    app.get("/manuscripts/draft-paper")
        .with_session(session.clone())
        .await
        .assert_status(404);
    app.get("/manuscripts/other-paper")
        .with_session(session)
        .await
        .assert_status(404);

    app.get("/sitemap.xml")
        .with_session(json!({ "selected_journal_id": secondary }))
        .await
        .assert_ok()
        .assert_header("content-type", "application/xml; charset=utf-8")
        .assert_see_html("/issues/first-issue</loc>")
        .assert_see_html("/manuscripts/public-paper</loc>")
        .assert_see_html("/manuscripts/early-paper</loc>")
        .assert_see_html("<lastmod>2026-02-05</lastmod>")
        .assert_dont_see_html("/manuscripts/draft-paper")
        .assert_dont_see_html("/manuscripts/other-paper");
    app.get("/sitemap.xml")
        .header("Host", "secondary.example.test")
        .await
        .assert_ok()
        .assert_see_html("/manuscripts/other-paper</loc>")
        .assert_dont_see_html("/manuscripts/public-paper");
    app.get("/robots.txt")
        .await
        .assert_ok()
        .assert_header("content-type", "text/plain; charset=utf-8")
        .assert_see("Disallow: /\n")
        .assert_see("/sitemap.xml");
    Ok(())
}

async fn journal(slug: &str) -> laravel::Result<i64> {
    let institution = db::table("institutions")
        .insert_get_id(
            values! {
                name: slug, slug: slug,
            },
            "id",
        )
        .await?;
    db::table("journals")
        .insert_get_id(
            values! {
                institution_id: institution, name: slug, slug: slug,
            },
            "id",
        )
        .await
}

#[laravel::test]
async fn the_empty_install_has_a_public_home(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Journal")
        .equals("journal", serde_json::Value::Null);
}

#[laravel::test]
async fn the_empty_journal_directory_has_no_active_journal(app: Application) {
    app.get("/api/journals")
        .await
        .assert_ok()
        .assert_json(json!({ "journals": [], "current_journal_id": null }));
}

#[laravel::test]
async fn installation_creates_a_single_initial_admin_who_can_sign_in(app: Application) {
    let setup = [
        ("firstname", "Rosa"),
        ("lastname", "Santos"),
        ("username", "rosa"),
        ("email", "rosa@example.test"),
        ("password", "an-example-password"),
        ("password_confirmation", "an-example-password"),
        ("institution_name", "University Press"),
        ("journal_name", "Research Journal"),
        ("journal_abbreviation", "RJ"),
        ("platform_name", "SaliksikHub"),
    ];

    app.get("/install")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Install");
    app.get("/dashboard").await.assert_redirect_to("/login");
    app.post("/install").form(setup).await.assert_redirect_to("/login");
    app.get("/install").await.assert_redirect_to("/");
    app.assert_database_count("users", 1).await;
    app.assert_database_has("users", json!({ "email": "rosa@example.test", "role": "super_admin" }))
        .await;
    app.assert_database_has("journals", json!({ "slug": "research-journal" }))
        .await;
    app.assert_database_has("journal_user", json!({ "role": "managing_editor" }))
        .await;

    let logged_in = app
        .post("/login")
        .form([("email", "rosa@example.test"), ("password", "an-example-password")])
        .await;
    logged_in.assert_redirect_to("/dashboard").assert_authenticated();

    app.get("/dashboard")
        .with_cookies_from(&logged_in)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("role", "super_admin");
    app.post("/logout")
        .with_cookies_from(&logged_in)
        .await
        .assert_redirect_to("/")
        .assert_guest();
}

fn proxy_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("APP_URL", "https://journals.example.test"),
            ("APP_TRUSTED_PROXIES", "10.0.0.2"),
        ])
        .create()
}

#[laravel::test(app = proxy_app)]
async fn admin_sign_in_keeps_the_public_https_url_behind_a_trusted_proxy(app: Application) -> laravel::Result<()> {
    let admin = User::factory()
        .state(|user, _| user.role("super_admin"))
        .create()
        .await?;
    let via_proxy = |request: laravel::testing::TestRequest| {
        request
            .with_ip([10, 0, 0, 2])
            .header("Host", "internal.example.test")
            .header("X-Forwarded-Proto", "https")
            .header("X-Forwarded-Host", "journals.example.test")
    };
    let signed_in = via_proxy(app.post("/login"))
        .form([("email", admin.email.as_str()), ("password", "password")])
        .await;
    signed_in
        .assert_authenticated_as(&admin)
        .assert_header("location", "https://journals.example.test/dashboard");
    via_proxy(app.get("/dashboard"))
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("role", "super_admin");
    Ok(())
}

#[laravel::test]
async fn registration_only_grants_public_roles_and_has_to_be_verified(app: Application) -> laravel::Result<()> {
    use laravel::auth::VerificationEmail;
    use laravel::mail;

    let _journal = journal("primary").await?;
    let mail = mail::fake();
    let registration = [
        ("firstname", "Ana"),
        ("lastname", "Santos"),
        ("username", "ana"),
        ("email", "ana@example.test"),
        ("password", "an-example-password"),
        ("password_confirmation", "an-example-password"),
    ];

    app.post("/register")
        .form(
            registration
                .into_iter()
                .chain([("role", "super_admin")])
                .collect::<Vec<_>>(),
        )
        .await
        .assert_invalid(&["role"]);
    app.assert_database_count("users", 0).await;

    let response = app
        .post("/register")
        .form(registration.into_iter().chain([("role", "author")]).collect::<Vec<_>>())
        .await;
    response.assert_redirect_to("/verify-email").assert_authenticated();
    app.assert_database_has("journal_user", json!({ "role": "author" }))
        .await;
    app.get("/dashboard")
        .with_cookies_from(&response)
        .await
        .assert_redirect_to("/verify-email");

    let emails = mail.queued::<VerificationEmail>();
    assert_eq!(emails.len(), 1);
    app.get(&emails[0].mailable().url)
        .with_cookies_from(&response)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/dashboard").with_cookies_from(&response).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn authors_can_submit_and_download_manuscripts_with_private_ownership(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let journal = journal("primary").await?;
    let author = User::factory().create().await?;
    let another_author = User::factory().create().await?;
    let title = "Coastal research in the Philippines";
    let result = app.post("/author/manuscripts")
        .acting_as(&author)
        .form([
            ("title", title), ("authors", "A. Santos"), ("keywords", "ocean"),
            ("abstract_text", "This research investigates coastal water quality and local responses over several seasons to inform restoration."),
        ])
        .attach("manuscript", Attachment::from_path("tests/fixtures/manuscript.docx"))
        .await;
    result.assert_redirect();
    app.assert_database_has(
        "manuscripts",
        json!({
            "journal_id": journal, "user_id": author.id, "title": title, "status": "submitted"
        }),
    )
    .await;
    let id: i64 = db::table("manuscripts")
        .filter(db::col("user_id").eq(author.id))
        .value("id")
        .await?
        .unwrap();

    app.get(format!("/author/manuscripts/{id}"))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Submission")
        .equals("submission.has_manuscript", true);
    app.get(format!("/author/manuscripts/{id}/download"))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_download("manuscript.docx");
    app.get(format!("/author/manuscripts/{id}/download"))
        .acting_as(&another_author)
        .await
        .assert_status(404);
    app.get(format!("/author/manuscripts/{id}/download"))
        .await
        .assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn screening_is_journal_scoped_and_cannot_reapply_a_transition(app: Application) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let author = User::factory().create().await?;
    let editor = User::factory().create().await?;
    db::table("journal_user")
        .insert(values! {
            user_id: editor.id, journal_id: primary, role: "managing_editor",
        })
        .await?;
    let id = db::table("manuscripts")
        .insert_get_id(
            values! {
                user_id: author.id, journal_id: primary, title: "Research submission",
                authors: "A. Santos", abstract: "Summary", keywords: "research",
            },
            "id",
        )
        .await?;
    let url = format!("/editor/manuscripts/{id}/initial-screening");
    let form = [
        ("plagiarism_score", "30"),
        ("grammar_score", "60"),
        ("scope_assessment", "The manuscript fits the scope."),
        ("initial_screening_notes", "The manuscript meets all requirements."),
    ];

    app.post(&url).acting_as(&author).form(form).await.assert_status(403);
    app.post(&url)
        .acting_as(&editor)
        .with_session(json!({ "selected_journal_id": secondary }))
        .form(form)
        .await
        .assert_status(403);
    app.post(&url)
        .acting_as(&editor)
        .with_session(json!({ "selected_journal_id": primary }))
        .form(form)
        .await
        .assert_redirect_to(format!("/editor/manuscripts/{id}"));
    app.assert_database_has(
        "manuscripts",
        json!({
            "id": id, "status": "under_review", "screened_by": editor.id,
        }),
    )
    .await;
    app.post(&url)
        .acting_as(&editor)
        .with_session(json!({ "selected_journal_id": primary }))
        .form(form)
        .await
        .assert_status(409);
    Ok(())
}

#[laravel::test]
async fn reviewers_only_access_files_for_their_round_and_authors_can_submit_revisions(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db::col;
    use laravel::http::client::Attachment;
    use laravel::model::create;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let original = "%PDF-1.4\nRound one\n%%EOF";
    let revised = "%PDF-1.4\nRound two\n%%EOF";
    let anonymized = "%PDF-1.4\nAnonymized round two\n%%EOF";
    let diagram = "%PDF-1.4\nStudy diagram\n%%EOF";
    let appendix = "%PDF-1.4\nStudy appendix\n%%EOF";
    storage::disk("local")?
        .put("manuscripts/round-one.pdf", original)
        .await?;
    let journal = journal("primary").await?;
    let second_journal = self::journal("secondary").await?;
    let author = User::factory().create().await?;
    let editor = User::factory().create().await?;
    let reviewer = create!(User {
        name: "R. Cruz",
        email: "reviewer@example.test",
        role: "reviewer",
        password: "reviewer-test-password",
        email_verified_at: laravel::now(),
    })
    .await?;
    let other_reviewer = create!(User {
        name: "M. Reyes",
        email: "other-reviewer@example.test",
        role: "reviewer",
        password: "reviewer-test-password",
        email_verified_at: laravel::now(),
    })
    .await?;
    db::table("journal_user")
        .insert([
            values! { journal_id: journal, user_id: editor.id, role: "managing_editor" },
            values! { journal_id: journal, user_id: reviewer.id, role: "reviewer" },
            values! { journal_id: journal, user_id: other_reviewer.id, role: "reviewer" },
            values! { journal_id: second_journal, user_id: editor.id, role: "managing_editor" },
            values! { journal_id: second_journal, user_id: reviewer.id, role: "reviewer" },
        ])
        .await?;
    let manuscript = db::table("manuscripts").insert_get_id(values! {
        journal_id: journal, user_id: author.id, title: "Private research manuscript", abstract: "Study abstract",
        keywords: "research", authors: "A. Santos", status: "under_review", manuscript_path: "manuscripts/round-one.pdf",
    }, "id").await?;
    let assignments = format!("/editor/manuscripts/{manuscript}/assign-reviewers");
    app.post(&assignments)
        .acting_as(&editor)
        .json(json!({
            "reviewer_ids": [reviewer.id], "due_date": "2099-02-01", "review_round": 1,
        }))
        .await
        .assert_redirect_to(format!("/editor/manuscripts/{manuscript}/reviews"));
    app.post(&assignments)
        .acting_as(&editor)
        .json(json!({
            "reviewer_ids": [reviewer.id], "due_date": "2099-02-01", "review_round": 1,
        }))
        .await
        .assert_redirect();
    app.assert_database_count("reviews", 1).await;
    app.assert_database_count("notifications", 1).await;
    app.get("/api/notifications")
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_json(json!({
            "unreadCount": 1, "notifications": [{"title": "Peer review invitation", "read": false}]
        }));
    let review: i64 = db::table("reviews")
        .filter(db::col("reviewer_id").eq(reviewer.id))
        .value("id")
        .await?
        .unwrap();
    let path = format!("/reviewer/reviews/{review}");
    let report = [
        ("recommendation", "accept"),
        (
            "author_comments",
            "The study has addressed the main concerns and the findings are suitable for publication after the standard editorial checks.",
        ),
        ("confidential_comments", "Confidential assessment"),
        ("quality_rating", "8"),
        ("originality_rating", "8"),
        ("methodology_rating", "9"),
        ("significance_rating", "8"),
    ];
    app.get(&path).acting_as(&other_reviewer).await.assert_status(404);
    app.get(format!("{path}/download"))
        .acting_as(&reviewer)
        .await
        .assert_status(404);
    app.get(&path)
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Review")
        .equals("review.status", "invited")
        .equals("review.review_mode", "single_anonymous")
        .equals("review.authors", "A. Santos");
    app.post(format!("{path}/submit"))
        .acting_as(&reviewer)
        .form(report)
        .await
        .assert_status(409);
    app.post(format!("{path}/accept"))
        .acting_as(&reviewer)
        .await
        .assert_redirect_to(&path);
    assert_eq!(
        app.get(format!("{path}/download"))
            .acting_as(&reviewer)
            .await
            .assert_ok()
            .text(),
        original
    );
    app.post(format!("{path}/save-draft"))
        .acting_as(&reviewer)
        .form([("quality_rating", "7")])
        .await
        .assert_redirect_to(&path);
    app.post(format!("{path}/submit"))
        .acting_as(&reviewer)
        .form(report)
        .await
        .assert_redirect_to("/reviewer/reviews/history");
    app.assert_database_has(
        "reviews",
        json!({
            "id": review, "status": "completed", "recommendation": "accept",
        }),
    )
    .await;
    app.get(format!("/author/manuscripts/{manuscript}"))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_dont_see("Confidential assessment");
    app.get(format!("/editor/manuscripts/{manuscript}/reviews"))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("ReviewAssignments")
        .equals("reviews.0.confidential_comments", "Confidential assessment");

    let workspace = format!("/editor/manuscripts/{manuscript}");
    let author_path = format!("/author/manuscripts/{manuscript}");
    let round_path = format!("{workspace}/review-rounds");
    app.put(format!("/admin/journals/{journal}"))
        .acting_as(&editor)
        .form([
            ("name", "Primary"),
            ("review_mode", "double_anonymous"),
            ("review_reminders", "1"),
        ])
        .await
        .assert_redirect();
    app.get(format!("/admin/journals/{journal}/edit"))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("record.review_mode", "double_anonymous")
        .equals("record.review_reminders", true);
    app.get(&path)
        .acting_as(&reviewer)
        .await
        .assert_inertia()
        .equals("review.review_mode", "single_anonymous");
    let next_round = [("review_round", "2")];
    app.post(&round_path)
        .acting_as(&editor)
        .form(next_round)
        .await
        .assert_invalid(&["review_round"]);
    app.post(format!("{workspace}/decision"))
        .acting_as(&editor)
        .form([
            ("decision", "minor_revision"),
            ("comments", "Please address the requested clarification."),
        ])
        .await
        .assert_redirect();
    app.post(format!("{author_path}/revision"))
        .acting_as(&author)
        .form([(
            "revision_comments",
            "I clarified the selection criteria and updated the diagram.",
        )])
        .attach(
            "revised_manuscript",
            Attachment::from_data(revised.as_bytes().to_vec(), "revision.pdf"),
        )
        .await
        .assert_redirect_to(&author_path);
    app.assert_database_has(
        "manuscripts",
        json!({ "id": manuscript, "status": "revision_submitted" }),
    )
    .await;
    app.get(format!("{path}/download"))
        .acting_as(&reviewer)
        .with_session(json!({ "selected_journal_id": second_journal }))
        .await
        .assert_status(404);
    app.post(&round_path)
        .acting_as(&editor)
        .with_session(json!({ "selected_journal_id": second_journal }))
        .form(next_round)
        .await
        .assert_status(404);
    assert_eq!(
        app.get(format!("{path}/download"))
            .acting_as(&reviewer)
            .await
            .assert_ok()
            .text(),
        original
    );

    app.post(&round_path)
        .form(next_round)
        .await
        .assert_redirect_to("/login");
    app.post(&round_path)
        .acting_as(&reviewer)
        .form(next_round)
        .await
        .assert_status(403);
    app.post(&round_path)
        .acting_as(&editor)
        .form([("review_round", "2"), ("review_mode", "single_anonymous")])
        .await
        .assert_invalid(&["review_mode"]);
    app.post(&round_path)
        .acting_as(&editor)
        .form(next_round)
        .await
        .assert_invalid(&["anonymized_manuscript"]);
    app.post(&round_path)
        .acting_as(&editor)
        .form(next_round)
        .attach(
            "anonymized_manuscript",
            Attachment::from_data("Plain text", "invalid.pdf"),
        )
        .await
        .assert_invalid(&["anonymized_manuscript"]);
    app.post(&round_path)
        .acting_as(&editor)
        .form(next_round)
        .attach("supplements[]", Attachment::from_data("Plain text", "invalid.pdf"))
        .await
        .assert_invalid(&["supplements"]);
    app.assert_database_count("review_rounds", 1).await;
    app.post(&round_path)
        .acting_as(&editor)
        .form(next_round)
        .attach(
            "anonymized_manuscript",
            Attachment::from_data(anonymized.as_bytes(), "Author anonymized.pdf"),
        )
        .attach(
            "supplements[]",
            Attachment::from_data(diagram.as_bytes(), "Author diagram.pdf"),
        )
        .attach(
            "supplements[]",
            Attachment::from_data(appendix.as_bytes(), "Author appendix.pdf"),
        )
        .await
        .assert_redirect_to(format!("{workspace}/reviews"));
    app.post(&round_path)
        .acting_as(&editor)
        .form(next_round)
        .attach(
            "anonymized_manuscript",
            Attachment::from_data(revised.as_bytes(), "Replacement.pdf"),
        )
        .await
        .assert_redirect();
    app.assert_database_count("review_rounds", 2).await;
    app.assert_database_count("review_round_files", 2).await;
    app.get(format!("{workspace}/reviews"))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("activeRound", 2)
        .equals("rounds.0.has_file", true)
        .equals("rounds.0.anonymized", true)
        .equals("supplements.0.name", "supplement-1.pdf")
        .equals("supplements.1.name", "supplement-2.pdf")
        .missing("supplements.0.path");
    assert_eq!(
        app.get(format!("{round_path}/1/download"))
            .acting_as(&editor)
            .await
            .assert_ok()
            .text(),
        original
    );
    app.get(format!("{round_path}/2/download"))
        .acting_as(&reviewer)
        .await
        .assert_status(403);
    let editor_supplement = format!("{round_path}/2/files/1");
    assert_eq!(
        app.get(&editor_supplement).acting_as(&editor).await.assert_ok().text(),
        diagram
    );
    app.get(&editor_supplement)
        .acting_as(&editor)
        .with_session(json!({ "selected_journal_id": second_journal }))
        .await
        .assert_status(404);
    app.get(&editor_supplement).acting_as(&author).await.assert_status(403);

    let invitation = json!({
        "reviewer_ids": [other_reviewer.id], "response_due_date": "2099-02-02", "due_date": "2099-02-12", "review_round": 2,
    });
    let mut stale = invitation.clone();
    stale["review_round"] = json!(1);
    app.post(&assignments)
        .acting_as(&editor)
        .json(stale)
        .await
        .assert_invalid(&["review_round"]);
    let mut invalid_date = invitation.clone();
    invalid_date["response_due_date"] = json!("2099-02-15");
    app.post(&assignments)
        .acting_as(&editor)
        .json(invalid_date)
        .await
        .assert_invalid(&["response_due_date"]);
    app.post(&assignments)
        .acting_as(&editor)
        .json(invitation)
        .await
        .assert_redirect();
    let next_review: i64 = db::table("reviews")
        .filter(col("reviewer_id").eq(other_reviewer.id))
        .value("id")
        .await?
        .unwrap();
    let next_path = format!("/reviewer/reviews/{next_review}");
    let supplement = format!("{next_path}/files/1");
    app.get(&next_path)
        .acting_as(&other_reviewer)
        .await
        .assert_inertia()
        .equals("review.review_round", 2)
        .equals("review.review_mode", "double_anonymous")
        .missing("review.authors")
        .equals("supplements", json!([]));
    app.get(&supplement).acting_as(&other_reviewer).await.assert_status(404);
    app.post(format!("{next_path}/accept"))
        .acting_as(&other_reviewer)
        .await
        .assert_redirect();
    assert_eq!(
        app.get(format!("{next_path}/download"))
            .acting_as(&other_reviewer)
            .await
            .assert_ok()
            .text(),
        anonymized
    );
    app.get(&next_path)
        .acting_as(&other_reviewer)
        .await
        .assert_inertia()
        .equals("supplements.0.name", "supplement-1.pdf")
        .missing("supplements.0.path");
    assert_eq!(
        app.get(&supplement).acting_as(&other_reviewer).await.assert_ok().text(),
        diagram
    );
    assert_eq!(
        app.get(format!("{next_path}/files/2"))
            .acting_as(&other_reviewer)
            .await
            .assert_ok()
            .text(),
        appendix
    );
    app.get(&supplement).acting_as(&reviewer).await.assert_status(404);
    app.get(format!("{path}/files/1"))
        .acting_as(&reviewer)
        .await
        .assert_status(404);
    app.get(format!("{next_path}/download"))
        .acting_as(&reviewer)
        .await
        .assert_status(404);
    app.get(format!("{path}/download"))
        .acting_as(&other_reviewer)
        .await
        .assert_status(404);
    app.post(format!("{workspace}/decision"))
        .acting_as(&editor)
        .form([
            ("decision", "accept"),
            ("comments", "The revised manuscript addresses the remaining issues."),
        ])
        .await
        .assert_redirect();
    app.assert_database_has("reviews", json!({ "id": next_review, "status": "cancelled" }))
        .await;
    app.get(format!("{next_path}/download"))
        .acting_as(&other_reviewer)
        .await
        .assert_status(404);
    app.get(&supplement).acting_as(&other_reviewer).await.assert_status(404);
    assert_eq!(
        app.get(format!("{path}/download"))
            .acting_as(&reviewer)
            .await
            .assert_ok()
            .text(),
        original
    );
    Ok(())
}

#[laravel::test]
async fn editors_can_replace_reviewers_without_sharing_their_conversations(app: Application) -> laravel::Result<()> {
    use laravel::db::col;
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let journal = journal("review-management").await?;
    let editor = cms_editor(journal).await?;
    let author = User::factory().create().await?;
    let outgoing = User::factory().create().await?;
    let incoming = User::factory().create().await?;
    let completed = User::factory().create().await?;
    db::table("journal_user")
        .insert([
            values! { journal_id: journal, user_id: outgoing.id, role: "reviewer" },
            values! { journal_id: journal, user_id: incoming.id, role: "reviewer" },
            values! { journal_id: journal, user_id: completed.id, role: "reviewer" },
        ])
        .await?;
    db::table("journals")
        .filter(col("id").eq(journal))
        .update(values! { review_mode: "double_anonymous" })
        .await?;
    let manuscript = db::table("manuscripts").insert_get_id(values! {
        journal_id: journal, user_id: author.id, title: "Test article", abstract: "Research abstract",
        authors: "A. Santos", keywords: "testing", status: "under_review", manuscript_path: "manuscripts/author.pdf",
    }, "id").await?;
    let base = format!("/editor/manuscripts/{manuscript}");
    let pin = "%PDF-1.4\nAnonymous round manuscript\n%%EOF";
    app.post(format!("{base}/review-rounds"))
        .acting_as(&editor)
        .form([("review_round", "1")])
        .attach("anonymized_manuscript", Attachment::from_data(pin, "Round.pdf"))
        .await
        .assert_redirect();
    app.post(format!("{base}/assign-reviewers"))
        .acting_as(&editor)
        .json(json!({
            "review_round":1,"reviewer_ids":[outgoing.id,completed.id],"due_date":"2099-10-10"
        }))
        .await
        .assert_redirect();
    let review: i64 = db::table("reviews")
        .filter(col("reviewer_id").eq(outgoing.id))
        .value("id")
        .await?
        .unwrap();
    let finished: i64 = db::table("reviews")
        .filter(col("reviewer_id").eq(completed.id))
        .value("id")
        .await?
        .unwrap();
    db::table("reviews")
        .filter(col("id").eq(finished))
        .update(values! { status:"completed", author_comments:"Preserved report" })
        .await?;
    let reviewer = format!("/reviewer/reviews/{review}");
    let conversation = format!("{base}/reviews/{review}/conversation");
    let actions = format!("{base}/reviews/{review}/actions");
    app.post(format!("{base}/reviews/{finished}/actions"))
        .acting_as(&editor)
        .json(json!({"action":"cancel"}))
        .await
        .assert_status(409);
    for _ in 0..2 {
        app.post(&actions)
            .acting_as(&editor)
            .json(json!({"action":"remind"}))
            .await
            .assert_redirect();
    }
    app.assert_database_count("review_activity", 1).await;
    app.post(format!("{reviewer}/accept"))
        .acting_as(&outgoing)
        .await
        .assert_redirect();
    app.post(format!("{reviewer}/request-extension"))
        .acting_as(&outgoing)
        .json(json!({"new_due_date":"2099-10-17","reason":"The study requires additional analysis time."}))
        .await
        .assert_redirect();
    app.get(format!("{base}/reviews"))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("reviews.0.due_date", "2099-10-10T23:59:59.999999Z")
        .equals("reviews.0.requested_due_date", "2099-10-17T23:59:59.999999Z");
    app.post(&actions)
        .acting_as(&editor)
        .json(json!({"action":"deadlines","due_date":"2099-10-17"}))
        .await
        .assert_redirect();

    let private = "%PDF-1.4\nConfidential editor response\n%%EOF";
    app.post(&conversation)
        .acting_as(&editor)
        .form([("body", "Please check the revised diagram.")])
        .attach("attachments[]", Attachment::from_data(private, "Diagram.pdf"))
        .await
        .assert_redirect();
    let file: i64 = db::table("manuscript_discussion_attachments")
        .value("id")
        .await?
        .unwrap();
    let messages = format!("{reviewer}/conversation");
    let download = format!("{messages}/attachments/{file}");
    app.get(&messages)
        .acting_as(&outgoing)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("messages.0.name", "Editorial team");
    assert_eq!(
        app.get(&download).acting_as(&outgoing).await.assert_ok().text(),
        private
    );
    app.get(&messages).acting_as(&incoming).await.assert_status(404);
    app.get(format!("/author/manuscripts/{manuscript}/discussions"))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("discussions", json!([]));
    app.post(&messages)
        .acting_as(&outgoing)
        .form([("body", "I can check the diagram.")])
        .await
        .assert_redirect();
    app.post(&actions)
        .acting_as(&editor)
        .json(json!({"action":"replace","replacement_id":completed.id,"due_date":"2099-10-20"}))
        .await
        .assert_invalid(&["replacement_id"]);
    app.post(&actions)
        .acting_as(&editor)
        .json(json!({"action":"replace","replacement_id":incoming.id,"due_date":"2099-10-20"}))
        .await
        .assert_redirect();

    app.get(&download).acting_as(&outgoing).await.assert_status(404);
    app.get(format!("{reviewer}/download"))
        .acting_as(&outgoing)
        .await
        .assert_status(404);
    let replacement: i64 = db::table("reviews")
        .filter(col("reviewer_id").eq(incoming.id))
        .value("id")
        .await?
        .unwrap();
    let next = format!("/reviewer/reviews/{replacement}");
    app.post(format!("{next}/accept"))
        .acting_as(&incoming)
        .await
        .assert_redirect();
    assert_eq!(
        app.get(format!("{next}/download"))
            .acting_as(&incoming)
            .await
            .assert_ok()
            .text(),
        pin
    );
    app.get(format!("{next}/conversation"))
        .acting_as(&incoming)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("messages", json!([]));
    app.get(format!("{next}/conversation/attachments/{file}"))
        .acting_as(&incoming)
        .await
        .assert_status(404);
    app.assert_database_has(
        "reviews",
        json!({"id":finished,"status":"completed","author_comments":"Preserved report"}),
    )
    .await;
    app.assert_database_has("review_activity", json!({"review_id":review,"action":"replace"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn review_forms_are_journal_scoped_and_rounds_keep_their_questions(app: Application) -> laravel::Result<()> {
    use laravel::db::col;

    let journal_id = journal("forms").await?;
    let other_journal = journal("unrelated-forms").await?;
    let editor = cms_editor(journal_id).await?;
    let author = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    db::table("journal_user")
        .insert(values! { journal_id: journal_id, user_id: reviewer.id, role: "reviewer" })
        .await?;

    let forms = format!("/admin/journals/{journal_id}/review-forms");
    let template = json!({
        "title": "Methods checklist", "questions": [{"prompt":"Are the methods reproducible?", "required":true}], "is_active":true,
    });
    app.post(format!("/admin/journals/{other_journal}/review-forms"))
        .acting_as(&editor)
        .json(template.clone())
        .await
        .assert_status(404);
    app.post(&forms)
        .acting_as(&editor)
        .json(template)
        .await
        .assert_redirect();
    let form_id: i64 = db::table("journal_review_forms").value("id").await?.unwrap();
    let other_form = db::table("journal_review_forms")
        .insert_get_id(
            values! {
                journal_id: other_journal, title: "Other journal form", questions: db::Value::json(json!([])),
            },
            "id",
        )
        .await?;

    let manuscript = db::table("manuscripts").insert_get_id(values! {
        journal_id: journal_id, user_id: author.id, title: "A manuscript to review", abstract: "Study abstract",
        keywords: "methods", authors: "A. Santos", status: "under_review", manuscript_path: "manuscripts/study.pdf",
    }, "id").await?;
    let workspace = format!("/editor/manuscripts/{manuscript}");
    app.post(format!("{workspace}/review-rounds"))
        .acting_as(&editor)
        .json(json!({"review_round": 1,"review_form_id": other_form}))
        .await
        .assert_invalid(&["review_form_id"]);
    app.post(format!("{workspace}/review-rounds"))
        .acting_as(&editor)
        .json(json!({"review_round": 1,"review_form_id": form_id}))
        .await
        .assert_redirect();
    app.put(format!("{forms}/{form_id}"))
        .acting_as(&editor)
        .json(json!({
            "title": "Updated checklist", "questions": [{"prompt":"New prompt", "required":false}], "is_active":false,
        }))
        .await
        .assert_redirect();
    app.post(format!("{workspace}/assign-reviewers"))
        .acting_as(&editor)
        .json(json!({"review_round": 1,"reviewer_ids": [reviewer.id], "due_date": "2099-02-01"}))
        .await
        .assert_redirect();

    let review_id: i64 = db::table("reviews")
        .filter(col("manuscript_id").eq(manuscript))
        .value("id")
        .await?
        .unwrap();
    let review = format!("/reviewer/reviews/{review_id}");
    app.post(format!("{review}/accept"))
        .acting_as(&reviewer)
        .await
        .assert_redirect();
    app.get(&review)
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("review.review_form.title", "Methods checklist")
        .equals("review.review_form.questions.0.prompt", "Are the methods reproducible?");
    let report = json!({
        "recommendation": "accept",
        "author_comments": "The study has addressed the main concerns and the findings are suitable for publication after the standard editorial checks.",
        "quality_rating": 8, "originality_rating": 8, "methodology_rating": 9, "significance_rating": 8,
    });
    app.post(format!("{review}/submit"))
        .acting_as(&reviewer)
        .json(report.clone())
        .await
        .assert_invalid(&["form_answers.q0"]);
    app.post(format!("{review}/save-draft"))
        .acting_as(&reviewer)
        .json(json!({"form_answers":{"q9":"Unknown question"}}))
        .await
        .assert_invalid(&["form_answers"]);
    let answer = "The protocol and source data are documented.";
    app.post(format!("{review}/save-draft"))
        .acting_as(&reviewer)
        .json(json!({"form_answers":{"q0":answer}}))
        .await
        .assert_redirect_to(&review);
    app.get(&review)
        .acting_as(&reviewer)
        .await
        .assert_inertia()
        .equals("review.form_answers.q0", answer);
    app.get(format!("{workspace}/reviews"))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("reviews.0.form_answers", serde_json::Value::Null);
    let mut report = report;
    report["form_answers"] = json!({ "q0": answer });
    app.post(format!("{review}/submit"))
        .acting_as(&reviewer)
        .json(report)
        .await
        .assert_redirect_to("/reviewer/reviews/history");
    app.get(format!("{workspace}/reviews"))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("reviews.0.form_answers.q0", answer);
    app.get(format!("/author/manuscripts/{manuscript}"))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_dont_see(answer);
    Ok(())
}

#[laravel::test]
async fn stage_discussions_keep_private_threads_and_replies_scoped_to_the_manuscript(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db::col;

    let primary = journal("discussions").await?;
    let secondary = journal("other-discussions").await?;
    let editor = cms_editor(primary).await?;
    let author = User::factory().create().await?;
    let unrelated = User::factory().create().await?;
    db::table("journal_user")
        .insert(values! { journal_id: secondary, user_id: editor.id, role: "managing_editor" })
        .await?;
    let manuscript = db::table("manuscripts").insert_get_id(values! {
        journal_id: primary, user_id: author.id, title: "A manuscript under discussion", abstract: "Study abstract",
        keywords: "methods", authors: "A. Santos", status: "under_review",
    }, "id").await?;
    let editor_path = format!("/editor/manuscripts/{manuscript}/discussions");
    let author_path = format!("/author/manuscripts/{manuscript}/discussions");
    app.post(&editor_path)
        .acting_as(&editor)
        .form([
            ("stage", "production"),
            ("audience", "editorial"),
            ("subject", "Future stage"),
            ("body", "This stage is unavailable."),
        ])
        .await
        .assert_invalid(&["stage"]);
    app.post(&editor_path)
        .acting_as(&editor)
        .form([
            ("stage", "review"),
            ("audience", "editorial"),
            ("subject", "Private review discussion"),
            ("body", "Discuss the editorial plan."),
        ])
        .await
        .assert_redirect();
    let secret: i64 = db::table("manuscript_discussions")
        .filter(col("audience").eq("editorial"))
        .value("id")
        .await?
        .unwrap();
    app.post(&author_path)
        .acting_as(&author)
        .form([
            ("stage", "review"),
            ("audience", "shared"),
            ("subject", "Data availability"),
            ("body", "May I send an updated data statement?"),
        ])
        .await
        .assert_redirect();
    let shared: i64 = db::table("manuscript_discussions")
        .filter(col("audience").eq("shared"))
        .value("id")
        .await?
        .unwrap();
    app.get(&author_path)
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("discussions.0.subject", "Data availability")
        .missing("discussions.1");
    app.get(format!("{author_path}/{secret}"))
        .acting_as(&author)
        .await
        .assert_status(404);
    app.post(format!("{author_path}/{secret}/replies"))
        .acting_as(&author)
        .form([("body", "Attempted private reply")])
        .await
        .assert_status(404);
    app.get(format!("{author_path}/{shared}"))
        .acting_as(&unrelated)
        .await
        .assert_status(404);
    app.get(format!("{editor_path}/{shared}"))
        .acting_as(&editor)
        .with_session(json!({"selected_journal_id": secondary}))
        .await
        .assert_status(404);
    app.post(format!("{editor_path}/{shared}/replies"))
        .acting_as(&editor)
        .form([("body", "Please include that statement with your revision.")])
        .await
        .assert_redirect();
    app.get(format!("{author_path}/{shared}"))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("messages.0.sender_role", "author")
        .equals("messages.1.body", "Please include that statement with your revision.");
    app.assert_database_count("manuscript_discussion_messages", 3).await;
    app.assert_database_has(
        "notifications",
        json!({"notifiable_id": author.id, "type": "stage_discussion"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn discussion_attachments_follow_selected_participants_and_author_visibility(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db::col;
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let journal_id = journal("discussion-files").await?;
    let other_journal = journal("other-discussion-files").await?;
    let manager = cms_editor(journal_id).await?;
    let author = User::factory().create().await?;
    let creator = User::factory().create().await?;
    let invited = User::factory().create().await?;
    let replacement = User::factory().create().await?;
    let outside = User::factory().create().await?;
    db::table("journal_user")
        .insert([
            values! { journal_id: journal_id, user_id: creator.id, role: "associate_editor" },
            values! { journal_id: journal_id, user_id: invited.id, role: "associate_editor" },
            values! { journal_id: journal_id, user_id: replacement.id, role: "language_editor" },
            values! { journal_id: other_journal, user_id: outside.id, role: "associate_editor" },
            values! { journal_id: other_journal, user_id: manager.id, role: "managing_editor" },
        ])
        .await?;
    let manuscript = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal_id, user_id: author.id, title: "Discussion files", abstract: "Study abstract",
                keywords: "methods", authors: "A. Santos", status: "under_review",
            },
            "id",
        )
        .await?;
    let editor_path = format!("/editor/manuscripts/{manuscript}/discussions");
    let author_path = format!("/author/manuscripts/{manuscript}/discussions");
    app.post(&editor_path)
        .acting_as(&creator)
        .json(json!({"stage":"review","audience":"editorial","subject":"Private planning","body":"Editorial notes","participant_ids":[outside.id]}))
        .await
        .assert_invalid(&["participant_ids"]);
    let pdf = "%PDF-1.7\nConfidential editorial notes\n%%EOF";
    let invited_id = invited.id.to_string();
    app.post(&editor_path)
        .acting_as(&creator)
        .form([
            ("stage", "review"),
            ("audience", "editorial"),
            ("subject", "Private planning"),
            ("body", "Editorial notes"),
            ("participant_ids[]", invited_id.as_str()),
        ])
        .attach("attachments[]", Attachment::from_data(pdf, "Editorial notes.pdf"))
        .await
        .assert_redirect();
    let thread: i64 = db::table("manuscript_discussions").value("id").await?.unwrap();
    let file: i64 = db::table("manuscript_discussion_attachments")
        .value("id")
        .await?
        .unwrap();
    let thread_path = format!("{editor_path}/{thread}");
    let download = format!("{thread_path}/attachments/{file}");
    app.get(&thread_path)
        .acting_as(&invited)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("attachments.0.name", "Editorial notes.pdf")
        .missing("attachments.0.path");
    let notice: String = db::table("notifications")
        .filter(col("notifiable_id").eq(invited.id))
        .value("id")
        .await?
        .unwrap();
    app.post(format!("/notifications/{notice}/open"))
        .acting_as(&invited)
        .await
        .assert_redirect_to(&thread_path);
    app.get(&editor_path)
        .acting_as(&replacement)
        .await
        .assert_inertia()
        .missing("discussions.0");
    app.get(&download).acting_as(&replacement).await.assert_status(404);
    app.get(format!("{author_path}/{thread}/attachments/{file}"))
        .acting_as(&author)
        .await
        .assert_status(404);
    app.get(&download)
        .acting_as(&manager)
        .with_session(json!({"selected_journal_id": other_journal}))
        .await
        .assert_status(404);
    let in_scope = app.get(&download).acting_as(&invited).await;
    in_scope
        .assert_ok()
        .assert_header("content-disposition", "attachment; filename=\"Editorial notes.pdf\"");
    in_scope.assert_header("cache-control", "private, no-store");
    assert_eq!(in_scope.text(), pdf);

    let roster = format!("{thread_path}/participants");
    app.put(&roster)
        .acting_as(&invited)
        .json(json!({"participant_ids":[replacement.id]}))
        .await
        .assert_status(403);
    app.put(&roster)
        .acting_as(&manager)
        .json(json!({"participant_ids":[replacement.id]}))
        .await
        .assert_redirect_to(&thread_path);
    app.get(&download).acting_as(&invited).await.assert_status(404);
    app.post(format!("{thread_path}/replies"))
        .acting_as(&invited)
        .form([("body", "Removed participant")])
        .await
        .assert_status(404);
    assert_eq!(app.get(&download).acting_as(&replacement).await.assert_ok().text(), pdf);
    app.get(&download).acting_as(&creator).await.assert_ok();

    app.post(&author_path)
        .acting_as(&author)
        .form([
            ("stage", "review"),
            ("audience", "shared"),
            ("subject", "Author data"),
            ("body", "Can I update the appendix?"),
        ])
        .await
        .assert_redirect();
    let shared: i64 = db::table("manuscript_discussions")
        .filter(col("audience").eq("shared"))
        .value("id")
        .await?
        .unwrap();
    let public_to_author = "%PDF-1.7\nUpdated author appendix\n%%EOF";
    app.post(format!("{author_path}/{shared}/replies"))
        .acting_as(&author)
        .form([("body", "Here is the updated appendix.")])
        .attach("attachments[]", Attachment::from_data("plain text", "Mistyped.pdf"))
        .await
        .assert_invalid(&["attachments"]);
    app.post(format!("{author_path}/{shared}/replies"))
        .acting_as(&author)
        .form([("body", "Here is the updated appendix.")])
        .attach(
            "attachments[]",
            Attachment::from_data(public_to_author, "Author appendix.pdf"),
        )
        .await
        .assert_redirect();
    let shared_file: i64 = db::table("manuscript_discussion_attachments")
        .filter(col("id").ne(file))
        .value("id")
        .await?
        .unwrap();
    app.get(format!("{editor_path}/{shared}/attachments/{file}"))
        .acting_as(&manager)
        .await
        .assert_status(404);
    assert_eq!(
        app.get(format!("{author_path}/{shared}/attachments/{shared_file}"))
            .acting_as(&author)
            .await
            .assert_ok()
            .text(),
        public_to_author
    );
    Ok(())
}

#[laravel::test]
async fn open_reviews_disclose_completed_reviewers_to_the_author_at_round_close(
    app: Application,
) -> laravel::Result<()> {
    let journal = journal("open-review").await?;
    let editor = cms_editor(journal).await?;
    let author = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    db::table("journal_user")
        .insert(values! { journal_id: journal, user_id: reviewer.id, role: "reviewer" })
        .await?;
    app.put(format!("/admin/journals/{journal}"))
        .acting_as(&editor)
        .form([("name", "Open review journal"), ("review_mode", "open")])
        .await
        .assert_redirect();
    let manuscript = db::table("manuscripts").insert_get_id(values! {
        journal_id: journal, user_id: author.id, title: "Privately reviewed study", abstract: "Study abstract",
        keywords: "research", authors: "A. Santos", status: "under_review", manuscript_path: "manuscripts/study.pdf",
    }, "id").await?;
    let workspace = format!("/editor/manuscripts/{manuscript}");
    app.post(format!("{workspace}/review-rounds"))
        .acting_as(&editor)
        .form([("review_round", "1")])
        .await
        .assert_redirect();
    let review = db::table("reviews")
        .insert_get_id(
            values! {
                manuscript_id: manuscript, review_round: 1, reviewer_id: reviewer.id, status: "completed",
                review_submitted_at: laravel::now().timestamp(), confidential_comments: "Editor-only note",
            },
            "id",
        )
        .await?;
    app.get(format!("/reviewer/reviews/{review}"))
        .acting_as(&reviewer)
        .await
        .assert_inertia()
        .equals("review.authors", "A. Santos")
        .equals("review.review_mode", "open");
    let submission = format!("/author/manuscripts/{manuscript}");
    app.get(&submission)
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("openReviewers", json!([]));
    app.post(format!("{workspace}/decision"))
        .acting_as(&editor)
        .form([
            ("decision", "accept"),
            ("comments", "We accept your manuscript after review."),
        ])
        .await
        .assert_redirect();
    app.get(&submission)
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_dont_see("Editor-only note")
        .assert_inertia()
        .equals("openReviewers.0.name", &reviewer.name)
        .equals("openReviewers.0.review_round", 1);
    Ok(())
}

#[laravel::test]
async fn accepted_manuscripts_need_the_authors_proof_approval_before_publication(
    app: Application,
) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let journal = journal("primary").await?;
    let author = User::factory().create().await?;
    let another = User::factory().create().await?;
    let editor = User::factory().create().await?;
    let copyeditor = User::factory().create().await?;
    db::table("journal_user")
        .insert(values! {
            journal_id: journal, user_id: editor.id, role: "managing_editor",
        })
        .await?;
    db::table("journal_user")
        .insert(values! {
            journal_id: journal, user_id: copyeditor.id, role: "language_editor",
        })
        .await?;
    let id = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: author.id, title: "Research article", slug: "research-article",
                abstract: "Study abstract", authors: "A. Santos", keywords: "research", status: "in_review",
            },
            "id",
        )
        .await?;

    let edit = format!("/editor/manuscripts/{id}");
    let author_url = format!("/author/manuscripts/{id}");
    let publication = [
        ("doi", "10.1234/research-article"),
        ("volume", "1"),
        ("issue", "1"),
        ("page_range", "1–10"),
        ("publication_date", "2026-12-09"),
    ];
    app.post(format!("{edit}/decision"))
        .acting_as(&editor)
        .form([
            ("decision", "accept"),
            ("comments", "The manuscript is accepted for publication."),
        ])
        .await
        .assert_redirect_to(format!("{edit}/decisions"));
    app.get(&author_url)
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("decision.decision_type", "accept");
    app.post(format!("{edit}/copyediting/assignee"))
        .acting_as(&editor)
        .json(json!({"copyeditor_id": copyeditor.id}))
        .await
        .assert_redirect_to(format!("{edit}/copyediting"));
    app.get(format!("{edit}/copyediting"))
        .acting_as(&copyeditor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Copyediting")
        .equals("assignee.id", copyeditor.id);
    let stage = format!("{edit}/copyediting");
    let author_discussions = format!("{author_url}/discussions");
    app.post(&author_discussions)
        .acting_as(&author)
        .form([
            ("stage", "copyediting"),
            ("audience", "shared"),
            ("subject", "Author query"),
            ("body", "Please verify the terminology."),
        ])
        .await
        .assert_redirect();
    let query: i64 = db::table("manuscript_discussions").value("id").await?.unwrap();
    app.post(format!("{edit}/discussions/{query}/replies"))
        .acting_as(&copyeditor)
        .form([("body", "The terminology has been checked.")])
        .await
        .assert_redirect();
    app.get(format!("{author_discussions}/{query}"))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("messages.1.body", "The terminology has been checked.");
    let copyedited = "%PDF-1.4\nCopyedited manuscript\n%%EOF";
    app.post(format!("{stage}/files"))
        .acting_as(&copyeditor)
        .form([("is_final", "0")])
        .attach("file", Attachment::from_data(copyedited, "draft.pdf"))
        .await
        .assert_redirect();
    let draft: i64 = db::table("copyediting_files").value("id").await?.unwrap();
    app.post(format!("{stage}/handoff"))
        .acting_as(&copyeditor)
        .json(json!({"file_id":draft}))
        .await
        .assert_invalid(&["file_id"]);
    app.post(format!("{edit}/upload-finalized"))
        .acting_as(&editor)
        .attach("manuscript_file", Attachment::from_data("%PDF-1.4\n%%EOF", "proof.pdf"))
        .await
        .assert_status(409);
    app.post(format!("{stage}/files"))
        .acting_as(&copyeditor)
        .form([("is_final", "1")])
        .attach("file", Attachment::from_data(copyedited, "final.pdf"))
        .await
        .assert_redirect();
    let final_file: i64 = db::table("copyediting_files")
        .filter(db::col("is_final").eq(true))
        .value("id")
        .await?
        .unwrap();
    app.post(format!("{stage}/handoff"))
        .acting_as(&copyeditor)
        .json(json!({"file_id":final_file}))
        .await
        .assert_redirect_to(format!("{edit}/prepare-publication"));
    app.get(format!("{edit}/prepare-publication"))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("finalCopyedited.id", final_file);
    assert_eq!(
        app.get(format!("{stage}/files/{final_file}"))
            .acting_as(&editor)
            .await
            .assert_ok()
            .text(),
        copyedited
    );
    app.post(format!("{edit}/upload-finalized"))
        .acting_as(&editor)
        .attach(
            "manuscript_file",
            Attachment::from_data(b"%PDF-1.4\n%%EOF".to_vec(), "proof.pdf"),
        )
        .await
        .assert_redirect_to(format!("{edit}/prepare-publication"));
    app.get(format!("{author_url}/proof"))
        .acting_as(&another)
        .await
        .assert_status(404);
    app.get(format!("{author_url}/proof"))
        .acting_as(&author)
        .await
        .assert_ok();
    app.get("/manuscripts/research-article/pdf").await.assert_status(404);
    app.post(format!("{edit}/prepare-publication"))
        .acting_as(&editor)
        .form(publication)
        .await
        .assert_status(409);
    app.post(format!("{author_url}/proof-corrections"))
        .acting_as(&author)
        .json(json!({"proof_version":1,"comments":"Correct the caption on the first page."}))
        .await
        .assert_redirect();
    app.post(format!("{edit}/prepare-publication"))
        .acting_as(&editor)
        .form(publication)
        .await
        .assert_status(409);
    app.get(format!("{edit}/prepare-publication"))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("corrections.0.comments", "Correct the caption on the first page.");
    let revised = "%PDF-1.4\nCorrected caption\n%%EOF";
    app.post(format!("{edit}/upload-finalized"))
        .acting_as(&editor)
        .attach("manuscript_file", Attachment::from_data(revised, "revised.pdf"))
        .await
        .assert_redirect();
    app.post(format!("{author_url}/approve"))
        .acting_as(&author)
        .json(json!({"proof_version":1}))
        .await
        .assert_invalid(&["proof_version"]);
    assert_eq!(
        app.get(format!("{author_url}/proof"))
            .acting_as(&author)
            .await
            .assert_ok()
            .text(),
        revised
    );
    app.post(format!("{author_url}/approve"))
        .acting_as(&author)
        .json(json!({"proof_version":2}))
        .await
        .assert_redirect_to(&author_url);
    let versions = format!("{edit}/versions");
    app.get(&versions)
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("firstRelease", true);
    app.post(format!("{versions}/initial"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.post(format!("{versions}/initial"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.assert_database_count("publications", 1).await;
    let mut invalid_doi = publication;
    invalid_doi[0] = ("doi", "invalid-doi");
    app.post(format!("{edit}/prepare-publication"))
        .acting_as(&editor)
        .form(invalid_doi)
        .await
        .assert_invalid(&["doi"]);
    app.post(format!("{edit}/prepare-publication"))
        .acting_as(&editor)
        .form(publication)
        .await
        .assert_redirect_to(format!("{edit}/prepare-publication"));
    app.get("/manuscripts/research-article")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Article")
        .equals("article.has_pdf", true)
        .equals("version", "1.0");
    app.get("/manuscripts/research-article/pdf")
        .await
        .assert_ok()
        .assert_header("content-type", "application/pdf");

    let correction = [
        ("title", "Corrected article"),
        ("summary", "Corrected abstract"),
        ("keywords", "research"),
    ];
    app.post(&versions)
        .acting_as(&another)
        .form(correction)
        .await
        .assert_status(403);
    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    app.get(&versions)
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PublicationVersions")
        .equals("versions.0.status", "draft")
        .equals("versions.1.title", "Research article");
    app.get("/manuscripts/research-article")
        .await
        .assert_inertia()
        .equals("article.title", "Research article")
        .equals("version", "1.0");
    let draft_id: i64 = db::table("publications")
        .filter(db::col("manuscript_id").eq(id) & db::col("status").eq("draft"))
        .value("id")
        .await?
        .unwrap();
    db::table("publications")
        .filter(db::col("id").eq(draft_id))
        .update(values! { access_status: "embargo", embargo_date: "2099-01-01" })
        .await?;
    app.post(format!("{versions}/{draft_id}/publish"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.put(format!("{versions}/{draft_id}"))
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_status(409);
    app.get("/manuscripts/research-article")
        .await
        .assert_inertia()
        .equals("article.title", "Corrected article")
        .equals("article.has_pdf", false)
        .equals("version", "1.1");
    app.get("/manuscripts/research-article/pdf").await.assert_status(404);
    app.assert_database_has(
        "publications",
        json!({ "manuscript_id": id, "version_minor": 0, "title": "Research article" }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn pdf_galleys_follow_the_approved_current_version_and_its_access_rules(app: Application) -> laravel::Result<()> {
    use laravel::db::col;
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let journal = journal("primary").await?;
    let editor = cms_editor(journal).await?;
    let author = User::factory().create().await?;
    let original = "%PDF-1.4\nOriginal proof\n%%EOF";
    let updated = "%PDF-1.4\nCorrected galley\n%%EOF";
    storage::disk("local")?.put("manuscripts/proof.pdf", original).await?;
    let manuscript = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: author.id, title: "Research article", slug: "research",
                abstract: "Study abstract", authors: "A. Santos", keywords: "research", status: "published",
                final_pdf_path: "manuscripts/proof.pdf",
            },
            "id",
        )
        .await?;
    let versions = format!("/editor/manuscripts/{manuscript}/versions");
    let correction = [
        ("title", "Corrected article"),
        ("summary", "Abstract"),
        ("keywords", "research"),
    ];
    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    let draft = db::table("publications").filter(col("manuscript_id").eq(manuscript) & col("status").eq("draft"));
    let version: i64 = draft.value("id").await?.unwrap();
    let upload = format!("{versions}/{version}/galleys");
    app.post(&upload)
        .acting_as(&editor)
        .form([("label", "PDF")])
        .attach("file", Attachment::from_data(b"Not a PDF".to_vec(), "fake.pdf"))
        .await
        .assert_invalid(&["file"]);
    app.post(&upload)
        .acting_as(&editor)
        .form([("label", "Corrected PDF")])
        .attach(
            "file",
            Attachment::from_data(updated.as_bytes().to_vec(), "corrected.pdf"),
        )
        .await
        .assert_redirect_to(&versions);

    let galley = db::table("galleys").filter(col("publication_id").eq(version));
    let (file, path): (i64, String) = galley.clone().select(["id", "file_path"]).first().await?.unwrap();
    let preview = format!("{upload}/{file}");
    let article = "/manuscripts/research";
    let canonical = format!("{article}/pdf");
    let public = format!("{article}/galleys/{file}");
    let linked_pdf = format!("/galleys/{file}/download");
    let publish = format!("{versions}/{version}/publish");
    app.get(&versions)
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("galleys.0.label", "Corrected PDF")
        .equals("galleys.0.is_approved", false);
    app.get(&preview).acting_as(&author).await.assert_status(403);
    assert_eq!(app.get(&preview).acting_as(&editor).await.assert_ok().text(), updated);
    app.get(&public).await.assert_status(404);
    app.get(&linked_pdf).await.assert_status(404);
    app.post(&publish).acting_as(&editor).await.assert_invalid(&["galleys"]);
    app.post(format!("{preview}/approve"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.get(&public).await.assert_status(404);
    assert_eq!(app.get(&canonical).await.assert_ok().text(), original);

    app.post(&publish)
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.delete(&preview).acting_as(&editor).await.assert_status(404);
    app.get(article)
        .await
        .assert_inertia()
        .equals("article.has_pdf", true)
        .equals("version", "1.1")
        .equals("galleys.0.label", "Corrected PDF");
    assert_eq!(app.get(&canonical).await.assert_ok().text(), updated);
    let download = app.get(&public).await;
    download
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header("cache-control", "private, no-store");
    assert_eq!(download.text(), updated);
    assert_eq!(app.get(&linked_pdf).await.assert_ok().text(), updated);

    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    let inherited_version: i64 = draft.value("id").await?.unwrap();
    let (inherited, inherited_path, approved): (i64, String, bool) = db::table("galleys")
        .filter(col("publication_id").eq(inherited_version))
        .select(["id", "file_path", "is_approved"])
        .first()
        .await?
        .unwrap();
    assert!(approved);
    assert_eq!(inherited_path, path);
    app.delete(format!("{versions}/{inherited_version}/galleys/{inherited}"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    assert_eq!(app.get(&public).await.assert_ok().text(), updated);

    db::table("publications")
        .filter(col("id").eq(version))
        .update(values! { access_status: "embargo", embargo_date: "2099-01-01" })
        .await?;
    app.get(article)
        .await
        .assert_inertia()
        .equals("article.has_pdf", false)
        .equals("galleys", json!([]));
    app.get(&canonical).await.assert_status(404);
    app.get(&public).await.assert_status(404);
    app.get(&linked_pdf).await.assert_status(404);
    db::table("publications")
        .filter(col("id").eq(version))
        .update(values! { embargo_date: "2000-01-01" })
        .await?;
    assert_eq!(app.get(&public).await.assert_ok().text(), updated);
    Ok(())
}

#[laravel::test]
async fn first_release_can_use_an_imported_draft_without_opening_restricted_access(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db::col;
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let journal = journal("primary").await?;
    let editor = cms_editor(journal).await?;
    let author = User::factory().create().await?;
    let manuscript = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: author.id, title: "Approved article", slug: "approved-article",
                abstract: "Approved abstract", authors: "A. Santos", keywords: "research",
                final_pdf_path: "manuscripts/proof.pdf", status: "ready_for_publication",
            },
            "id",
        )
        .await?;
    let version = db::table("publications")
        .insert_get_id(
            values! {
                manuscript_id: manuscript, title: "Earlier draft title", access_status: "restricted", status: "queued",
            },
            "id",
        )
        .await?;
    db::table("manuscripts")
        .filter(db::col("id").eq(manuscript))
        .update(values! { current_publication_id: version })
        .await?;
    let editor_url = format!("/editor/manuscripts/{manuscript}");
    let versions = format!("{editor_url}/versions");
    let galleys = format!("{versions}/{version}/galleys");
    app.post(&galleys)
        .acting_as(&editor)
        .form([("label", "PDF")])
        .attach(
            "file",
            Attachment::from_data(b"%PDF-1.4\n%%EOF".to_vec(), "article.pdf"),
        )
        .await
        .assert_redirect_to(&versions);
    let galley: i64 = db::table("galleys")
        .filter(col("publication_id").eq(version))
        .value("id")
        .await?
        .unwrap();
    let public = format!("/manuscripts/approved-article/galleys/{galley}");
    let path = format!("{editor_url}/prepare-publication");
    let metadata = [
        ("doi", "10.1234/approved-article"),
        ("volume", "1"),
        ("issue", "1"),
        ("page_range", "1–5"),
        ("publication_date", "2026-12-12"),
    ];
    app.post(&path)
        .acting_as(&editor)
        .form(metadata)
        .await
        .assert_invalid(&["galleys"]);
    app.post(format!("{galleys}/{galley}/approve"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.get(&public).await.assert_status(404);
    app.post(&path)
        .acting_as(&editor)
        .form(metadata)
        .await
        .assert_redirect_to(&path);
    app.assert_database_count("publications", 1).await;
    app.assert_database_has(
        "publications",
        json!({
            "id": version, "status": "published", "access_status": "restricted", "title": "Approved article",
        }),
    )
    .await;
    app.get("/manuscripts/approved-article")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("article.has_pdf", false);
    app.get("/manuscripts/approved-article/pdf").await.assert_status(404);
    app.get(&public).await.assert_status(404);
    Ok(())
}

#[laravel::test]
async fn a_submission_reaches_its_issue_and_indexes_on_the_scheduled_release_date(
    app: Application,
) -> laravel::Result<()> {
    use app::http::handlers::publication_versions::lifecycle::release_due;
    use laravel::db::col;
    use laravel::http::client::Attachment;
    use laravel::storage;
    use laravel::time::Timestamp;

    let _disk = storage::fake("local")?;
    app.travel_to("2026-12-12T12:00:00Z".parse::<Timestamp>()?);
    let journal = journal("coastal-research").await?;
    let editor = cms_editor(journal).await?;
    let author = User::factory().create().await?;
    let reviewer = User::factory().create().await?;
    let copyeditor = User::factory().create().await?;
    db::table("journal_user")
        .insert([
            values! { journal_id: journal, user_id: reviewer.id, role: "reviewer" },
            values! { journal_id: journal, user_id: copyeditor.id, role: "language_editor" },
        ])
        .await?;

    let title = "Coastal resilience across island communities";
    let summary = "The study compares how island communities use tide gauges and local observations to plan evacuation routes and improve flood preparedness.";
    app.post("/author/manuscripts")
        .acting_as(&author)
        .form([
            ("title", title),
            ("authors", "Ana Santos"),
            ("abstract_text", summary),
            ("keywords", "coastal resilience"),
        ])
        .attach("manuscript", Attachment::from_path("tests/fixtures/manuscript.docx"))
        .await
        .assert_redirect();
    let (manuscript, slug): (i64, String) = db::table("manuscripts")
        .filter(col("user_id").eq(author.id))
        .select(["id", "slug"])
        .first()
        .await?
        .unwrap();
    let workspace = format!("/editor/manuscripts/{manuscript}");
    app.post(format!("{workspace}/initial-screening"))
        .acting_as(&editor)
        .form([
            ("plagiarism_score", "9"),
            ("grammar_score", "93"),
            ("scope_assessment", "The article fits the journal scope."),
            ("initial_screening_notes", "The submission is ready for peer review."),
        ])
        .await
        .assert_redirect_to(&workspace);
    app.post(format!("{workspace}/review-rounds"))
        .acting_as(&editor)
        .form([("review_round", "1")])
        .await
        .assert_redirect();
    app.post(format!("{workspace}/assign-reviewers"))
        .acting_as(&editor)
        .json(json!({"reviewer_ids": [reviewer.id], "review_round": 1, "due_date": "2026-12-18"}))
        .await
        .assert_redirect();
    let review: i64 = db::table("reviews")
        .filter(col("manuscript_id").eq(manuscript))
        .value("id")
        .await?
        .unwrap();
    let reviewer_url = format!("/reviewer/reviews/{review}");
    app.post(format!("{reviewer_url}/accept"))
        .acting_as(&reviewer)
        .await
        .assert_redirect();
    app.get(format!("{reviewer_url}/download"))
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_download("manuscript.docx");
    app.post(format!("{reviewer_url}/submit")).acting_as(&reviewer).json(json!({
        "recommendation": "accept",
        "author_comments": "The study explains how the data were collected and analyzed. The results and limitations are described clearly and support publication.",
        "quality_rating": 8, "originality_rating": 8, "methodology_rating": 9, "significance_rating": 8,
    })).await.assert_redirect_to("/reviewer/reviews/history");
    app.post(format!("{workspace}/decision"))
        .acting_as(&editor)
        .form([("decision", "accept"), ("comments", "Accepted after peer review.")])
        .await
        .assert_redirect();

    let copyediting = format!("{workspace}/copyediting");
    let production = format!("{workspace}/prepare-publication");
    app.post(format!("{copyediting}/assignee"))
        .acting_as(&editor)
        .json(json!({"copyeditor_id": copyeditor.id}))
        .await
        .assert_redirect_to(&copyediting);
    let copyedited_pdf = "%PDF-1.7
Copyedited text
%%EOF";
    app.post(format!("{copyediting}/files"))
        .acting_as(&copyeditor)
        .form([("is_final", "1")])
        .attach("file", Attachment::from_data(copyedited_pdf, "Copyedited.pdf"))
        .await
        .assert_redirect();
    let file: i64 = db::table("copyediting_files")
        .filter(col("manuscript_id").eq(manuscript))
        .value("id")
        .await?
        .unwrap();
    app.post(format!("{copyediting}/handoff"))
        .acting_as(&copyeditor)
        .json(json!({"file_id": file}))
        .await
        .assert_redirect_to(&production);
    let approved_pdf = "%PDF-1.7
Approved reader proof
%%EOF";
    app.post(format!("{workspace}/upload-finalized"))
        .acting_as(&editor)
        .attach(
            "manuscript_file",
            Attachment::from_data(approved_pdf, "Publication proof.pdf"),
        )
        .await
        .assert_redirect();
    app.post(format!("/author/manuscripts/{manuscript}/approve"))
        .acting_as(&author)
        .json(json!({"proof_version": 1}))
        .await
        .assert_redirect();

    let issue_title = "Island Research Issue";
    let release_date = "2026-12-13";
    app.post("/editor/issues")
        .acting_as(&editor)
        .form([
            ("volume_number", "4"),
            ("issue_number", "2"),
            ("issue_title", issue_title),
            ("status", "published"),
            ("publication_date", release_date),
        ])
        .await
        .assert_redirect();
    let (issue, issue_slug): (i64, String) = db::table("issues")
        .filter(col("journal_id").eq(journal))
        .select(["id", "slug"])
        .first()
        .await?
        .unwrap();
    app.post(format!("/editor/issues/{issue}/assign-manuscripts"))
        .acting_as(&editor)
        .json(json!({"manuscript_ids": [manuscript]}))
        .await
        .assert_redirect();
    let versions = format!("{workspace}/versions");
    app.post(format!("{versions}/initial"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    let publication: i64 = db::table("publications")
        .filter(col("manuscript_id").eq(manuscript))
        .value("id")
        .await?
        .unwrap();
    let galleys = format!("{versions}/{publication}/galleys");
    app.post(&galleys)
        .acting_as(&editor)
        .form([("label", "Reader PDF")])
        .attach("file", Attachment::from_data(approved_pdf, "Reader PDF.pdf"))
        .await
        .assert_redirect_to(&versions);
    let galley: i64 = db::table("galleys")
        .filter(col("publication_id").eq(publication))
        .value("id")
        .await?
        .unwrap();
    app.post(format!("{galleys}/{galley}/approve"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    let doi = "10.1234/coastal-resilience";
    app.post(&production)
        .acting_as(&editor)
        .form([
            ("doi", doi),
            ("volume", "4"),
            ("issue", "2"),
            ("page_range", "11–19"),
            ("publication_date", release_date),
        ])
        .await
        .assert_redirect_to(&production);
    app.get(&production)
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("scheduled", release_date);
    let article = format!("/manuscripts/{slug}");
    let pdf = format!("{article}/pdf");
    let public_galley = format!("{article}/galleys/{galley}");
    let issue_url = format!("/issues/{issue_slug}");
    let search = "/search?q=Coastal+resilience";
    let harvest = "/api/oai?verb=ListRecords&metadataPrefix=oai_dc";
    let jats = format!("/api/jats/publications/{publication}");
    let jats_issue = format!("/api/jats/issue/{issue}");

    app.travel_to("2026-12-12T23:59:59Z".parse::<Timestamp>()?);
    release_due().await?;
    app.get(&article).await.assert_status(404);
    app.get(&pdf).await.assert_status(404);
    app.get(&public_galley).await.assert_status(404);
    app.get(&jats).await.assert_status(404);
    app.get(&jats_issue).await.assert_status(404);
    app.get(&issue_url).await.assert_status(404);
    app.get("/current").await.assert_inertia().equals("issue", json!(null));
    app.get("/archives").await.assert_inertia().equals("issues", json!([]));
    app.get(search).await.assert_inertia().equals("articles", json!([]));
    app.get(harvest).await.assert_ok().assert_dont_see(doi);
    app.get("/sitemap.xml")
        .await
        .assert_ok()
        .assert_dont_see(&issue_url)
        .assert_dont_see(&article);

    app.travel_to("2026-12-13T00:00:00Z".parse::<Timestamp>()?);
    release_due().await?;
    release_due().await?;
    app.get("/current")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("issue.issue_title", issue_title);
    app.get(&issue_url)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("articles.0.slug", &slug);
    app.get("/archives")
        .await
        .assert_inertia()
        .equals("issues.0.slug", &issue_slug);
    app.get(search).await.assert_inertia().equals("articles.0.slug", &slug);
    let article_page = app.get(&article).await;
    article_page
        .assert_ok()
        .assert_inertia()
        .equals("article.has_pdf", true)
        .equals("version", "1.0");
    article_page
        .assert_head()
        .meta("citation_doi", doi)
        .meta("citation_author", "Ana Santos")
        .meta("citation_publication_date", "2026/12/13")
        .schema("ScholarlyArticle");
    assert_eq!(app.get(&pdf).await.assert_ok().text(), approved_pdf);
    assert_eq!(app.get(&public_galley).await.assert_ok().text(), approved_pdf);
    app.get("/sitemap.xml")
        .await
        .assert_ok()
        .assert_see(&issue_url)
        .assert_see(&article);
    app.get(harvest)
        .await
        .assert_ok()
        .assert_see_html(&format!("<dc:title>{title}</dc:title>"))
        .assert_see(doi);
    app.get(&jats)
        .await
        .assert_ok()
        .assert_see_html(&format!("<article-id pub-id-type=\"doi\">{doi}</article-id>"))
        .assert_see_html("<volume>4</volume>")
        .assert_see_html("<issue>2</issue>");
    app.get(&jats_issue).await.assert_ok().assert_json_path("count", 1);
    app.assert_database_count("publications", 1).await;
    app.assert_database_has(
        "manuscripts",
        json!({"id": manuscript, "status": "published", "issue_id": issue}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn a_first_release_can_be_canceled_and_released_when_due(app: Application) -> laravel::Result<()> {
    use app::http::handlers::publication_versions::lifecycle::release_due;
    use laravel::db::col;
    use laravel::storage;
    use laravel::time::Timestamp;

    app.travel_to("2026-12-12T23:59:00Z".parse::<Timestamp>()?);
    let _disk = storage::fake("local")?;
    storage::disk("local")?
        .put("manuscripts/approved.pdf", "%PDF-1.4\n%%EOF")
        .await?;
    let journal = journal("primary").await?;
    let editor = cms_editor(journal).await?;
    let author = User::factory().create().await?;
    let id = db::table("manuscripts")
        .insert_get_id(values! {
            journal_id: journal, user_id: author.id, title: "Scheduled research", slug: "scheduled-research",
            abstract: "Scheduled abstract", authors: "A. Santos", keywords: "research", status: "ready_for_publication",
            final_pdf_path: "manuscripts/approved.pdf",
        }, "id").await?;
    let production = format!("/editor/manuscripts/{id}/prepare-publication");
    let versions = format!("/editor/manuscripts/{id}/versions");
    let article = "/manuscripts/scheduled-research";
    let metadata = [
        ("doi", "10.1234/scheduled-research"),
        ("volume", "1"),
        ("issue", "1"),
        ("page_range", "1–5"),
        ("publication_date", "2026-12-13"),
    ];
    app.post(&production)
        .acting_as(&editor)
        .form(metadata)
        .await
        .assert_redirect_to(&production);
    app.get(&production)
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("scheduled", "2026-12-13");
    let version: i64 = db::table("publications")
        .filter(col("manuscript_id").eq(id))
        .value("id")
        .await?
        .unwrap();
    let schedule = format!("{versions}/{version}/schedule");
    app.delete(&schedule).acting_as(&author).await.assert_status(403);
    app.delete(&schedule)
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.get(&production)
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("scheduled", json!(null));
    app.post(&production)
        .acting_as(&editor)
        .form(metadata)
        .await
        .assert_redirect_to(&production);
    app.post(&production)
        .acting_as(&editor)
        .form(metadata)
        .await
        .assert_invalid(&["publication_date"]);
    release_due().await?;
    app.get(article).await.assert_status(404);
    app.get(format!("{article}/pdf")).await.assert_status(404);

    app.travel_to("2026-12-14T00:01:00Z".parse::<Timestamp>()?);
    release_due().await?;
    release_due().await?;
    app.get(article)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("version", "1.0")
        .equals("article.publication_date", "2026-12-13")
        .equals("article.has_pdf", true);
    app.get(format!("{article}/pdf")).await.assert_ok();
    app.assert_database_count("publications", 1).await;
    app.assert_database_count("notifications", 1).await;
    Ok(())
}

#[laravel::test]
async fn queued_corrections_preserve_the_live_release_and_retractions_close_public_downloads(
    app: Application,
) -> laravel::Result<()> {
    use app::http::handlers::publication_versions::lifecycle::release_due;
    use laravel::db::col;
    use laravel::storage;
    use laravel::time::Timestamp;

    app.travel_to("2026-12-12T12:00:00Z".parse::<Timestamp>()?);
    let _disk = storage::fake("local")?;
    let path = "galleys/original.pdf";
    storage::disk("local")?.put(path, "%PDF-1.4\n%%EOF").await?;
    let journal = journal("primary").await?;
    let editor = cms_editor(journal).await?;
    let author = User::factory().create().await?;
    let id = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: author.id, title: "Original article", slug: "retraction-example",
                abstract: "Original abstract", authors: "A. Santos", keywords: "research", status: "published",
            },
            "id",
        )
        .await?;
    let active = db::table("publications")
        .insert_get_id(
            values! {
                manuscript_id: id, title: "Original article", status: "published", version_stage: "published",
            },
            "id",
        )
        .await?;
    db::table("manuscripts")
        .filter(col("id").eq(id))
        .update(values! { current_publication_id: active })
        .await?;
    db::table("galleys").insert(values! {
        publication_id: active, label: "Article PDF", file_path: path, mime_type: "application/pdf", is_approved: true,
    }).await?;
    let versions = format!("/editor/manuscripts/{id}/versions");
    let correction = [
        ("title", "Corrected article"),
        ("summary", "Corrected abstract"),
        ("keywords", "research"),
    ];
    let draft = db::table("publications").filter(col("manuscript_id").eq(id) & col("status").eq("draft"));
    let article = "/manuscripts/retraction-example";
    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    let first: i64 = draft.value("id").await?.unwrap();
    let schedule = format!("{versions}/{first}/schedule");
    app.post(&schedule)
        .acting_as(&editor)
        .form([("date_published", "2026-12-12")])
        .await
        .assert_invalid(&["date_published"]);
    app.post(&schedule)
        .acting_as(&editor)
        .form([("date_published", "2026-12-13")])
        .await
        .assert_redirect_to(&versions);
    app.post(format!("{versions}/{first}/publish"))
        .acting_as(&editor)
        .await
        .assert_status(409);
    release_due().await?;
    app.get(article)
        .await
        .assert_inertia()
        .equals("version", "1.0")
        .equals("article.title", "Original article");

    app.travel_to("2026-12-13T00:01:00Z".parse::<Timestamp>()?);
    release_due().await?;
    let file: i64 = db::table("galleys")
        .filter(col("publication_id").eq(first))
        .value("id")
        .await?
        .unwrap();
    let canonical = format!("{article}/pdf");
    let direct = format!("{article}/galleys/{file}");
    let legacy = format!("/galleys/{file}/download");
    app.get(article)
        .await
        .assert_inertia()
        .equals("version", "1.1")
        .equals("article.title", "Corrected article");
    app.get(&direct).await.assert_ok();
    app.post(format!("{versions}/{active}/retract"))
        .acting_as(&editor)
        .form([("reason", "The first version used incorrect data.")])
        .await
        .assert_redirect_to(&versions);
    app.get(&canonical).await.assert_ok();
    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    let later: i64 = draft.value("id").await?.unwrap();
    app.post(format!("{versions}/{later}/schedule"))
        .acting_as(&editor)
        .form([("date_published", "2026-12-14")])
        .await
        .assert_redirect_to(&versions);

    let retract = format!("{versions}/{first}/retract");
    let reason = "The results could not be reproduced.";
    app.post(&retract)
        .acting_as(&author)
        .form([("reason", reason)])
        .await
        .assert_status(403);
    app.post(&retract)
        .acting_as(&editor)
        .form([("reason", "")])
        .await
        .assert_invalid(&["reason"]);
    app.post(&retract)
        .acting_as(&editor)
        .form([("reason", reason)])
        .await
        .assert_redirect_to(&versions);
    app.post(&retract)
        .acting_as(&editor)
        .form([("reason", "Different explanation")])
        .await
        .assert_status(409);
    app.assert_database_has(
        "publications",
        json!({ "id": later, "status": "draft", "date_published": null }),
    )
    .await;
    app.travel_to("2026-12-14T00:01:00Z".parse::<Timestamp>()?);
    release_due().await?;
    app.get(article)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("version", "1.1")
        .equals("article.title", "Corrected article")
        .equals("article.abstract", "")
        .equals("retraction.reason", reason)
        .equals("retraction.date", "2026-12-13")
        .equals("article.has_pdf", false);
    app.get(&canonical).await.assert_status(404);
    app.get(&direct).await.assert_status(404);
    app.get(&legacy).await.assert_status(404);
    app.get("/search?q=research")
        .await
        .assert_inertia()
        .equals("articles", json!([]));
    app.get("/sitemap.xml").await.assert_dont_see(article);
    app.get(format!("{versions}/{first}/galleys/{file}"))
        .acting_as(&editor)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn a_revision_preserves_history_and_returns_the_manuscript_to_review(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("local")?;
    let journal = journal("primary").await?;
    let author = User::factory().create().await?;
    let id = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: author.id, title: "Article requiring revision",
                authors: "A. Santos", abstract: "Research abstract", keywords: "research",
                manuscript_path: "manuscripts/previous.docx", status: "major_revision_required",
            },
            "id",
        )
        .await?;

    app.post(format!("/author/manuscripts/{id}/revision"))
        .acting_as(&author)
        .form([(
            "revision_comments",
            "I addressed the comments and revised the methods section.",
        )])
        .attach(
            "revised_manuscript",
            Attachment::from_data(b"%PDF-1.4\n%%EOF".to_vec(), "revision.pdf"),
        )
        .await
        .assert_redirect_to(format!("/author/manuscripts/{id}"));
    app.assert_database_has("manuscripts", json!({ "id": id, "status": "revision_submitted" }))
        .await;
    app.assert_database_has(
        "manuscript_revisions",
        json!({
            "manuscript_id": id, "version": 1, "manuscript_path": "manuscripts/previous.docx",
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn issues_are_journal_scoped_and_article_assignment_is_atomic(app: Application) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let editor = User::factory().create().await?;
    db::table("journal_user")
        .insert([
            values! { journal_id: primary, user_id: editor.id, role: "managing_editor" },
            values! { journal_id: secondary, user_id: editor.id, role: "managing_editor" },
        ])
        .await?;
    let issue = [
        ("volume_number", "1"),
        ("issue_number", "1"),
        ("issue_title", "Issue one"),
        ("status", "published"),
    ];

    let primary_session = json!({ "selected_journal_id": primary });
    app.post("/editor/issues")
        .acting_as(&editor)
        .with_session(primary_session.clone())
        .form(issue)
        .await
        .assert_redirect();
    app.post("/editor/issues")
        .acting_as(&editor)
        .with_session(json!({ "selected_journal_id": secondary }))
        .form(issue)
        .await
        .assert_redirect();
    app.assert_database_count("issues", 2).await;

    let issue_id: i64 = db::table("issues")
        .filter(db::col("journal_id").eq(primary))
        .value("id")
        .await?
        .unwrap();
    let mut manuscripts = Vec::new();
    for journal in [primary, secondary] {
        let id = db::table("manuscripts")
            .insert_get_id(
                values! {
                    journal_id: journal, user_id: editor.id, title: "Accepted paper", status: "accepted",
                    authors: "A. Santos", abstract: "Study abstract", keywords: "research",
                },
                "id",
            )
            .await?;
        manuscripts.push(id);
    }
    let assign = format!("/editor/issues/{issue_id}/assign-manuscripts");
    app.post(&assign)
        .acting_as(&editor)
        .with_session(primary_session.clone())
        .json(json!({ "manuscript_ids": manuscripts }))
        .await
        .assert_status(422);
    app.assert_database_has("manuscripts", json!({ "id": manuscripts[0], "issue_id": null }))
        .await;
    app.post(&assign)
        .acting_as(&editor)
        .with_session(primary_session.clone())
        .json(json!({ "manuscript_ids": [manuscripts[0]] }))
        .await
        .assert_redirect_to(format!("/editor/issues/{issue_id}"));
    app.assert_database_has("manuscripts", json!({ "id": manuscripts[0], "issue_id": issue_id }))
        .await;
    app.get("/archives")
        .with_session(primary_session)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Archive")
        .equals("issues.0.issue_title", "Issue one")
        .missing("issues.1");
    Ok(())
}

#[laravel::test]
async fn password_reset_links_are_single_use(app: Application) -> laravel::Result<()> {
    use laravel::{auth::ResetPasswordEmail, mail};

    let mail = mail::fake();
    let user = User::factory().create().await?;
    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect_to("/forgot-password");
    let messages = mail.queued::<ResetPasswordEmail>();
    assert_eq!(messages.len(), 1);
    let message = messages[0].mailable();
    app.get(format!("/reset-password/invalid?email={}", user.email))
        .await
        .assert_redirect_to("/forgot-password");
    app.get(&message.url)
        .await
        .assert_ok()
        .assert_header("cache-control", "private, no-store")
        .assert_inertia()
        .component("ResetPassword");
    let reset = [
        ("email", user.email.as_str()),
        ("token", message.token.as_str()),
        ("password", "a-new-test-password"),
        ("password_confirmation", "a-new-test-password"),
    ];
    app.post("/reset-password")
        .form(reset)
        .await
        .assert_redirect_to("/login");
    app.get(&message.url).await.assert_redirect_to("/forgot-password");
    app.post("/reset-password").form(reset).await.assert_invalid(&["email"]);
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "a-new-test-password")])
        .await
        .assert_authenticated_as(&user);
    Ok(())
}

#[laravel::test]
async fn announcement_admin_can_publish_and_schedule_only_in_manageable_journals(
    app: Application,
) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let editor = cms_editor(primary).await?;
    let author = User::factory().create().await?;
    let current = json!({ "selected_journal_id": primary });
    let path = "/admin/announcements";
    let form = [
        ("title", "Call for research papers"),
        ("kind", "call_for_papers"),
        ("content", "We are accepting manuscripts."),
        ("is_published", "1"),
        ("published_at", "2099-01-01T12:00"),
        ("expires_at", "2099-01-15T12:00"),
    ];
    app.post(path)
        .acting_as(&author)
        .with_session(current.clone())
        .form(form)
        .await
        .assert_status(404);
    app.post(path)
        .acting_as(&editor)
        .with_session(json!({ "selected_journal_id": secondary }))
        .form(form)
        .await
        .assert_status(404);
    app.post(path)
        .acting_as(&editor)
        .with_session(current.clone())
        .form(form)
        .await
        .assert_redirect_to(path);
    let row: (i64, String) = db::table("announcements")
        .select(["id", "slug"])
        .first()
        .await?
        .unwrap();
    let public_url = format!("/announcements/{}", row.1);
    app.get(&public_url)
        .with_session(current.clone())
        .await
        .assert_status(404);

    let published = [
        ("title", "Call for research papers"),
        ("kind", "call_for_papers"),
        ("content", "We are accepting manuscripts."),
        ("is_published", "1"),
        ("published_at", "2001-01-01T12:00"),
    ];
    app.put(format!("{path}/{}", row.0))
        .acting_as(&editor)
        .with_session(current.clone())
        .form(published)
        .await
        .assert_redirect_to(path);
    app.get(&public_url)
        .with_session(current.clone())
        .await
        .assert_ok()
        .assert_inertia()
        .equals("announcement.title", "Call for research papers");
    app.delete(format!("{path}/{}", row.0))
        .acting_as(&editor)
        .with_session(current.clone())
        .await
        .assert_redirect_to(path);
    app.get(&public_url).with_session(current).await.assert_status(404);
    Ok(())
}

#[laravel::test]
async fn cms_pages_can_be_edited_and_sections_remain_scoped_to_their_page(app: Application) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let editor = cms_editor(primary).await?;
    let other = cms_editor(secondary).await?;
    let base = format!("/admin/journals/{primary}/cms/pages");
    let form = [
        ("title", "About the journal"),
        ("slug", "about"),
        ("kind", "about"),
        ("is_published", "1"),
        ("show_in_menu", "1"),
    ];
    app.post(&base).acting_as(&other).form(form).await.assert_status(404);
    app.post(&base).acting_as(&editor).form(form).await.assert_redirect();
    let page: i64 = db::table("journal_pages")
        .filter(db::col("journal_id").eq(primary))
        .value("id")
        .await?
        .unwrap();
    let other_page = db::table("journal_pages")
        .insert_get_id(
            values! {
                journal_id: secondary, title: "Private page", slug: "private",
            },
            "id",
        )
        .await?;
    let foreign_section = db::table("journal_page_sections")
        .insert_get_id(
            values! {
                journal_page_id: other_page, name: "Private section", type: "text",
            },
            "id",
        )
        .await?;
    let sections = format!("{base}/{page}/sections");
    app.post(&sections)
        .acting_as(&editor)
        .form([
            ("name", "Invalid"),
            ("kind", "text"),
            ("content", "[1]"),
            ("is_visible", "1"),
        ])
        .await
        .assert_invalid(&["content"]);
    app.post(&sections)
        .acting_as(&editor)
        .form([
            ("name", "Introduction"),
            ("kind", "text"),
            ("content", r#"{"body":"Visible journal introduction"}"#),
            ("is_visible", "1"),
        ])
        .await
        .assert_redirect_to(format!("{base}/{page}"));
    app.delete(format!("{sections}/{foreign_section}"))
        .acting_as(&editor)
        .await
        .assert_status(404);
    app.get("/page/about")
        .with_session(json!({ "selected_journal_id": primary }))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sections.0.content.body", "Visible journal introduction");

    let section: i64 = db::table("journal_page_sections")
        .filter(db::col("journal_page_id").eq(page))
        .value("id")
        .await?
        .unwrap();
    app.put(format!("{sections}/{section}"))
        .acting_as(&editor)
        .form([
            ("name", "Introduction"),
            ("kind", "text"),
            ("content", r#"{"body":"Visible journal introduction"}"#),
            ("is_visible", "0"),
        ])
        .await
        .assert_redirect_to(format!("{base}/{page}"));
    app.get("/page/about")
        .with_session(json!({ "selected_journal_id": primary }))
        .await
        .assert_ok()
        .assert_inertia()
        .missing("sections.0");
    Ok(())
}

#[laravel::test]
async fn journal_membership_grants_and_revokes_editorial_access_in_one_journal(
    app: Application,
) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let admin = cms_editor(primary).await?;
    let account = User::factory().create().await?;
    let current = json!({ "selected_journal_id": primary });
    app.get("/editor")
        .acting_as(&account)
        .with_session(current.clone())
        .await
        .assert_status(403);

    let base = "/admin/journal-users";
    app.post(base)
        .acting_as(&admin)
        .with_session(current.clone())
        .form([("email", account.email.as_str()), ("role", "associate_editor")])
        .await
        .assert_redirect_to(base);
    app.get("/editor")
        .acting_as(&account)
        .with_session(current.clone())
        .await
        .assert_ok();
    app.get("/editor")
        .acting_as(&account)
        .with_session(json!({ "selected_journal_id": secondary }))
        .await
        .assert_status(403);

    let member: i64 = db::table("journal_user")
        .filter(db::col("user_id").eq(account.id))
        .value("id")
        .await?
        .unwrap();
    app.put(format!("{base}/{member}"))
        .acting_as(&admin)
        .with_session(current.clone())
        .form([("role", "associate_editor"), ("is_active", "0")])
        .await
        .assert_redirect_to(base);
    app.get("/editor")
        .acting_as(&account)
        .with_session(current)
        .await
        .assert_status(403);
    Ok(())
}

async fn cms_editor(journal: i64) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    db::table("journal_user")
        .insert(values! {
            journal_id: journal, user_id: user.id, role: "managing_editor",
        })
        .await?;
    Ok(user)
}

#[laravel::test]
async fn public_navigation_is_ordered_and_omits_hidden_links(app: Application) -> laravel::Result<()> {
    let journal = journal("primary").await?;
    let editor = cms_editor(journal).await?;
    let public_page = db::table("journal_pages")
        .insert_get_id(
            values! {
                journal_id: journal, title: "About the journal", slug: "about", is_published: true,
            },
            "id",
        )
        .await?;
    let draft_page = db::table("journal_pages")
        .insert_get_id(
            values! {
                journal_id: journal, title: "Private editorial work", slug: "private", is_published: false,
            },
            "id",
        )
        .await?;
    let base = format!("/admin/journals/{journal}/cms/menus");
    app.post(&base)
        .acting_as(&editor)
        .json(json!({
            "label": "About", "journal_page_id": public_page, "location": "both", "position": 2,
        }))
        .await
        .assert_redirect_to(&base);
    let parent: i64 = db::table("journal_menus")
        .filter(db::col("label").eq("About"))
        .value("id")
        .await?
        .unwrap();
    app.post(&base)
        .acting_as(&editor)
        .json(json!({
            "label": "Archives", "url": "/archives", "location": "header", "position": 0,
        }))
        .await
        .assert_redirect_to(&base);
    app.post(&base)
        .acting_as(&editor)
        .json(json!({
            "label": "Contact", "url": "/contact", "location": "header", "parent_id": parent,
        }))
        .await
        .assert_redirect_to(&base);
    app.post(&base)
        .acting_as(&editor)
        .json(json!({
            "label": "A draft", "journal_page_id": draft_page, "location": "header",
        }))
        .await
        .assert_redirect_to(&base);
    app.post(&base)
        .acting_as(&editor)
        .json(json!({
            "label": "A hidden link", "url": "/search", "location": "footer", "is_active": false,
        }))
        .await
        .assert_redirect_to(&base);

    app.get("/")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("journalAppearance.navigation.header.0.label", "Archives")
        .equals("journalAppearance.navigation.header.1.url", "/page/about")
        .equals("journalAppearance.navigation.header.1.children.0.url", "/contact")
        .missing("journalAppearance.navigation.header.2")
        .equals("journalAppearance.navigation.footer.0.label", "About")
        .missing("journalAppearance.navigation.footer.1");

    let child: i64 = db::table("journal_menus")
        .filter(db::col("label").eq("Contact"))
        .value("id")
        .await?
        .unwrap();
    app.post(format!("{base}/reorder"))
        .acting_as(&editor)
        .json(json!({
            "items": [{"id": parent, "parent_id": child, "order": 0}]
        }))
        .await
        .assert_status(422);
    app.post(format!("{base}/reorder"))
        .acting_as(&editor)
        .json(json!({
            "items": [{"id": child, "parent_id": null, "order": 0}, {"id": parent, "parent_id": child, "order": 0}]
        }))
        .await
        .assert_redirect_to(&base);
    app.assert_database_has("journal_menus", json!({ "id": parent, "parent_id": child }))
        .await;
    Ok(())
}

#[laravel::test]
async fn menu_admin_rejects_cross_journal_references_and_unsafe_destinations(app: Application) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let editor = cms_editor(primary).await?;
    let foreign_page = db::table("journal_pages")
        .insert_get_id(
            values! {
                journal_id: secondary, title: "Other page", slug: "other",
            },
            "id",
        )
        .await?;
    let foreign_parent = db::table("journal_menus")
        .insert_get_id(
            values! {
                journal_id: secondary, label: "Other item", url: "/archives",
            },
            "id",
        )
        .await?;
    let base = format!("/admin/journals/{primary}/cms/menus");
    app.post(&base)
        .acting_as(&editor)
        .json(json!({
            "label": "Rejected", "journal_page_id": foreign_page, "location": "header",
        }))
        .await
        .assert_status(422);
    app.post(&base)
        .acting_as(&editor)
        .json(json!({
            "label": "Rejected", "url": "/archives", "parent_id": foreign_parent, "location": "header",
        }))
        .await
        .assert_status(422);
    for url in ["javascript:alert(1)", "//example.test", "/\\example.test"] {
        app.post(&base)
            .acting_as(&editor)
            .json(json!({
                "label": "Rejected", "url": url, "location": "header",
            }))
            .await
            .assert_status(422);
    }
    app.delete(format!("{base}/{foreign_parent}"))
        .acting_as(&editor)
        .await
        .assert_status(404);
    app.assert_database_count("journal_menus", 1).await;

    // Legacy data can contain a page reference from another journal.
    db::table("journal_menus")
        .insert(values! {
            journal_id: primary, label: "Wrong journal page", journal_page_id: foreign_page,
        })
        .await?;
    app.get("/api/menu")
        .with_session(json!({ "selected_journal_id": primary }))
        .await
        .assert_ok()
        .assert_json(json!({ "menu": [] }));
    Ok(())
}

#[laravel::test]
async fn theme_settings_are_scoped_validated_merged_and_reset(app: Application) -> laravel::Result<()> {
    let primary = journal("primary").await?;
    let secondary = journal("secondary").await?;
    let editor = cms_editor(primary).await?;
    let base = format!("/admin/journals/{primary}/cms/theme");
    let other = format!("/admin/journals/{secondary}/cms/theme");
    app.put(&other)
        .acting_as(&editor)
        .json(json!({ "colors": {"primary": "#766622"} }))
        .await
        .assert_status(404);
    app.put(&base)
        .acting_as(&editor)
        .json(json!({ "colors": {"primary": "red; }"} }))
        .await
        .assert_status(422);
    app.put(&base)
        .acting_as(&editor)
        .json(json!({ "layout": {"max_width": "100px;"} }))
        .await
        .assert_status(422);
    app.put(&base)
        .acting_as(&editor)
        .json(json!({
            "colors": {"primary": "#135724"},
            "typography": {"heading_font": "Georgia"},
            "layout": {"header_style": "centered", "max_width": "960px"},
            "branding": {"show_journal_name": false}
        }))
        .await
        .assert_redirect_to(&base);
    app.put(&base)
        .acting_as(&editor)
        .json(json!({ "colors": {"secondary": "#336699"} }))
        .await
        .assert_redirect_to(&base);

    app.get("/")
        .with_session(json!({ "selected_journal_id": primary }))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("journalAppearance.theme.colors.primary", "#135724")
        .equals("journalAppearance.theme.colors.secondary", "#336699")
        .equals("journalAppearance.theme.typography.heading_font", "Georgia")
        .equals("journalAppearance.theme.branding.show_journal_name", false);
    app.get("/")
        .with_session(json!({ "selected_journal_id": secondary }))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("journalAppearance.theme.colors.primary", "#2563eb");
    app.get(format!("{base}/preview.css"))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_header("content-type", "text/css; charset=utf-8")
        .assert_see("--primary: #135724");
    app.post(format!("{base}/reset"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&base);
    app.get("/")
        .with_session(json!({ "selected_journal_id": primary }))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("journalAppearance.theme.colors.primary", "#2563eb");
    Ok(())
}

#[laravel::test]
async fn institutions_and_journals_can_be_configured_without_cross_journal_writes(
    app: Application,
) -> laravel::Result<()> {
    use laravel::model::create;

    let admin = create!(User {
        name: "Platform Administrator",
        email: "platform@example.test",
        password: "administrator-test-password",
        role: "super_admin",
        email_verified_at: laravel::now(),
    })
    .await?;
    app.get("/admin/institutions/create")
        .acting_as(&admin)
        .await
        .assert_ok();
    app.post("/admin/institutions")
        .acting_as(&admin)
        .form([
            ("name", "Research University"),
            ("domain", "Research.example.test"),
            ("website", "https://research.example.test"),
            ("is_active", "1"),
        ])
        .await
        .assert_redirect();
    let institution: i64 = db::table("institutions")
        .filter(db::col("domain").eq("research.example.test"))
        .value("id")
        .await?
        .unwrap();
    app.get("/admin/journals/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("institutions.0.name", "Research University");
    app.post("/admin/journals")
        .acting_as(&admin)
        .json(json!({
            "name": "Oceanographic Studies", "institution_id": institution, "issn": "1234-5678", "is_active": true,
        }))
        .await
        .assert_redirect();
    let journal: i64 = db::table("journals")
        .filter(db::col("institution_id").eq(institution))
        .value("id")
        .await?
        .unwrap();

    let managing_editor = cms_editor(journal).await?;
    let unrelated = User::factory().create().await?;
    app.post("/admin/institutions")
        .acting_as(&managing_editor)
        .json(json!({}))
        .await
        .assert_status(403);
    app.get("/admin/journals/create")
        .acting_as(&managing_editor)
        .await
        .assert_status(403);
    let update = json!({ "name": "Coastal Research", "issn": "1234-5678", "is_active": true });
    app.put(format!("/admin/journals/{journal}"))
        .acting_as(&unrelated)
        .json(update.clone())
        .await
        .assert_status(404);
    app.put(format!("/admin/journals/{journal}"))
        .acting_as(&managing_editor)
        .json(update)
        .await
        .assert_redirect();
    app.get("/api/journals")
        .await
        .assert_ok()
        .assert_json(json!({ "journals": [{ "name": "Coastal Research", "slug": "oceanographic-studies" }] }));
    app.delete(format!("/admin/institutions/{institution}"))
        .acting_as(&admin)
        .await
        .assert_status(409);

    app.post(format!("/admin/journals/{journal}/toggle-status"))
        .acting_as(&managing_editor)
        .await
        .assert_redirect();
    app.get("/api/journals")
        .await
        .assert_ok()
        .assert_json(json!({ "journals": [] }));
    Ok(())
}

#[laravel::test]
async fn journal_images_and_favicon_are_served_for_active_journals(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    use laravel::storage;

    let _disk = storage::fake("public")?;
    let journal = journal("primary").await?;
    let editor = cms_editor(journal).await?;
    let outsider = User::factory().create().await?;
    let admin = format!("/admin/journals/{journal}");
    let public = format!("/journals/{journal}");
    app.post(format!("{admin}/logo"))
        .acting_as(&outsider)
        .attach("image", Attachment::fake_image("logo.png", 40, 30))
        .await
        .assert_status(404);
    app.post(format!("{admin}/logo"))
        .acting_as(&editor)
        .attach("image", Attachment::fake_image("logo.png", 40, 30))
        .await
        .assert_redirect();
    app.post(format!("{admin}/cover"))
        .acting_as(&editor)
        .attach("image", Attachment::fake_image("cover.png", 100, 50))
        .await
        .assert_redirect();
    app.post(format!("{admin}/cms/theme/favicon"))
        .acting_as(&editor)
        .attach("favicon", Attachment::fake_image("icon.png", 24, 24))
        .await
        .assert_redirect();
    app.get(format!("{public}/assets/journal-logo"))
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");
    app.get(format!("{public}/assets/cover"))
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");
    app.get(format!("{public}/favicon"))
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");

    app.post(format!("{admin}/toggle-status"))
        .acting_as(&editor)
        .await
        .assert_redirect();
    app.get(format!("{public}/favicon")).await.assert_status(404);
    app.get(format!("{public}/assets/cover")).await.assert_status(404);
    Ok(())
}

#[laravel::test]
async fn workflow_notifications_are_private_and_can_be_read_once(app: Application) -> laravel::Result<()> {
    let _other_journal = journal("other").await?;
    let journal = journal("primary").await?;
    let editor = cms_editor(journal).await?;
    let author = User::factory().create().await?;
    let unrelated = User::factory().create().await?;
    let manuscript = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: author.id, title: "Research paper",
                abstract: "Study abstract", authors: "A. Santos", keywords: "research",
                status: "in_review",
            },
            "id",
        )
        .await?;
    let url = format!("/editor/manuscripts/{manuscript}/decision");
    app.post(&url)
        .acting_as(&editor)
        .with_session(json!({"selected_journal_id": journal}))
        .form([("decision", "accept"), ("comments", "The manuscript is accepted.")])
        .await
        .assert_redirect();
    let id: String = db::table("notifications")
        .filter(db::col("notifiable_id").eq(author.id))
        .value("id")
        .await?
        .unwrap();

    app.get("/notifications").await.assert_redirect_to("/login");
    app.get("/api/notifications")
        .acting_as(&unrelated)
        .await
        .assert_ok()
        .assert_json(json!({
            "unreadCount": 0, "notifications": [],
        }));
    app.get("/notifications")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unreadCount", 1)
        .equals("notifications.0.title", "Editorial decision");
    app.post(format!("/api/notifications/{id}/read"))
        .acting_as(&unrelated)
        .await
        .assert_status(404);
    app.post(format!("/notifications/{id}/open"))
        .acting_as(&unrelated)
        .await
        .assert_status(404);

    app.post(format!("/notifications/{id}/open"))
        .acting_as(&author)
        .await
        .assert_redirect_to(format!("/author/manuscripts/{manuscript}"))
        .assert_session_has("selected_journal_id", journal);
    app.get("/api/notifications")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_json(json!({
            "unreadCount": 0, "notifications": [{"read": true}]
        }));
    let read_at = db::table("notifications")
        .filter(db::col("id").eq(&id))
        .value::<laravel::time::Timestamp>("read_at")
        .await?
        .unwrap();
    app.post(format!("/api/notifications/{id}/read"))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_json(json!({"success": true}));
    app.post("/api/notifications/read-all")
        .acting_as(&author)
        .await
        .assert_ok();
    let read_at_after = db::table("notifications")
        .filter(db::col("id").eq(&id))
        .value::<laravel::time::Timestamp>("read_at")
        .await?
        .unwrap();
    assert_eq!(read_at, read_at_after);
    Ok(())
}

#[laravel::test]
async fn profile_updates_persist_expertise_and_require_reverification_after_email_changes(
    app: Application,
) -> laravel::Result<()> {
    use laravel::{auth::VerificationEmail, mail};

    let mail = mail::fake();
    let user = User::factory().create().await?;
    let expertise = db::table("expertises")
        .filter(db::col("slug").eq("marine-biology"))
        .value::<i64>("id")
        .await?
        .unwrap();

    app.get("/profile").await.assert_redirect_to("/login");
    app.get("/profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Profile")
        .missing("account.password")
        .missing("account.remember_token");

    let change = json!({
        "firstname": "Ana", "lastname": "Rivera", "email": "ana-new@example.test",
        "notifications": false, "expertises": [expertise],
    });
    app.patch("/profile")
        .acting_as(&user)
        .json(change.clone())
        .await
        .assert_status(422);
    app.assert_database_has("users", json!({ "id": user.id, "email": user.email }))
        .await;

    let mut authorized = change;
    authorized["current_password"] = json!("password");
    app.patch("/profile")
        .acting_as(&user)
        .json(authorized)
        .await
        .assert_redirect_to("/profile");
    app.assert_database_has(
        "users",
        json!({
            "id": user.id, "name": "Ana Rivera", "email": "ana-new@example.test",
            "email_verified_at": null, "notifications": false,
        }),
    )
    .await;
    app.assert_database_has(
        "expertise_user",
        json!({ "user_id": user.id, "expertise_id": expertise }),
    )
    .await;
    let emails = mail.queued::<VerificationEmail>();
    assert_eq!(emails.len(), 1);
    assert!(!emails[0].mailable().url.is_empty());

    let login = app
        .post("/login")
        .form([("email", "ana-new@example.test"), ("password", "password")])
        .await;
    login.assert_authenticated();
    app.get("/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/verify-email");

    app.patch("/profile")
        .with_cookies_from(&login)
        .json(json!({
            "firstname": "Ana", "lastname": "Rivera", "email": "ana-new@example.test", "expertises": [],
        }))
        .await
        .assert_redirect_to("/profile");
    app.assert_database_missing("expertise_user", json!({ "user_id": user.id }))
        .await;
    Ok(())
}

#[laravel::test]
async fn users_can_change_a_password_but_cannot_cascade_delete_journal_records(
    app: Application,
) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let secondary = User::factory().create().await?;
    let journal = journal("primary").await?;
    db::table("manuscripts")
        .insert(values! {
            journal_id: journal, user_id: author.id, title: "Retain this record",
            abstract: "Summary", authors: "A. Santos", keywords: "research",
        })
        .await?;

    app.put("/user/password")
        .acting_as(&author)
        .form([
            ("current_password", "invalid"),
            ("password", "new-test-password"),
            ("password_confirmation", "new-test-password"),
        ])
        .await
        .assert_invalid(&["current_password"]);
    app.put("/user/password")
        .acting_as(&author)
        .form([
            ("current_password", "password"),
            ("password", "new-test-password"),
            ("password_confirmation", "new-test-password"),
        ])
        .await
        .assert_redirect_to("/profile");
    let login = app
        .post("/login")
        .form([("email", author.email.as_str()), ("password", "new-test-password")])
        .await;
    login.assert_authenticated();
    app.delete("/profile")
        .with_cookies_from(&login)
        .form([("password", "new-test-password")])
        .await
        .assert_invalid(&["password"]);
    app.assert_database_has("manuscripts", json!({ "user_id": author.id }))
        .await;

    app.delete("/profile")
        .acting_as(&secondary)
        .form([("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_guest();
    app.assert_database_missing("users", json!({ "id": secondary.id }))
        .await;
    Ok(())
}

#[laravel::test]
async fn profile_images_remain_private_to_the_signed_in_account(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    use laravel::storage;
    let _disk = storage::fake("local")?;
    let author = User::factory().create().await?;
    let other = User::factory().create().await?;

    let login = app
        .post("/login")
        .form([("email", author.email.as_str()), ("password", "password")])
        .await;
    login.assert_authenticated();

    app.post("/profile/avatar")
        .with_cookies_from(&login)
        .attach("avatar", Attachment::fake_image("profile.png", 160, 160))
        .await
        .assert_redirect_to("/profile");
    app.get("/profile/avatar")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");
    app.get("/profile/avatar").acting_as(&other).await.assert_status(404);
    let guest = app.get("/profile/avatar").await;
    guest.assert_status(404);
    app.post("/login")
        .with_cookies_from(&guest)
        .form([("email", author.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&author);
    let path = db::table("users")
        .filter(db::col("id").eq(author.id))
        .value::<String>("avatar")
        .await?
        .unwrap();
    app.get(format!("/storage/{path}")).await.assert_status(404);
    Ok(())
}

#[laravel::test]
async fn subscriptions_grant_pdf_access_only_in_their_journal(app: Application) -> laravel::Result<()> {
    use laravel::{db::col, storage, time::Timestamp};

    app.travel_to("2026-12-13T12:00:00Z".parse::<Timestamp>()?);
    let _disk = storage::fake("local")?;
    let primary = journal("primary").await?;
    let other = journal("secondary").await?;
    let editor = cms_editor(primary).await?;
    let subscriber = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;
    let site = format!("/admin/journals/{primary}");
    let admin = format!("{site}/subscriptions");
    let plans = format!("{site}/subscription-plans");
    let institution: i64 = db::table("journals")
        .filter(col("id").eq(other))
        .value("institution_id")
        .await?
        .unwrap();

    app.get(&admin).await.assert_redirect_to("/login");
    app.get(&admin).acting_as(&subscriber).await.assert_status(404);
    app.get(format!("/admin/journals/{other}/subscriptions"))
        .acting_as(&editor)
        .await
        .assert_status(404);

    for (kind, name) in [("individual", "Reader plan"), ("institutional", "Library plan")] {
        app.post(&plans)
            .acting_as(&editor)
            .form([
                ("name", name),
                ("subscription_type", kind),
                ("price", "99.95"),
                ("currency", "php"),
                ("duration_months", "12"),
                ("is_active", "1"),
                ("format_online", "1"),
            ])
            .await
            .assert_redirect_to(&admin);
    }
    let individual: i64 = db::table("subscription_types")
        .filter(col("name").eq("Reader plan"))
        .value("id")
        .await?
        .unwrap();
    let library: i64 = db::table("subscription_types")
        .filter(col("name").eq("Library plan"))
        .value("id")
        .await?
        .unwrap();
    app.assert_database_has(
        "subscription_types",
        json!({ "id": individual, "currency": "PHP", "cost_minor": 9995 }),
    )
    .await;
    app.get(&admin)
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("AdminSubscriptions")
        .equals("plans.0.id", individual);
    app.post(&admin)
        .acting_as(&editor)
        .json(json!({
            "plan_id": library, "institution_id": institution, "date_start": "2026-12-13", "networks": "203.0.113.0/72"
        }))
        .await
        .assert_invalid(&["networks"]);
    app.post(&admin)
        .acting_as(&editor)
        .json(json!({
            "plan_id": individual, "email": &subscriber.email, "date_start": "2026-12-13", "date_end": "2026-12-12"
        }))
        .await
        .assert_invalid(&["date_end"]);
    for reader in [&subscriber, &unverified] {
        app.post(&admin)
            .acting_as(&editor)
            .form([
                ("plan_id", individual.to_string()),
                ("email", reader.email.clone()),
                ("date_start", "2026-12-13".to_owned()),
            ])
            .await
            .assert_redirect_to(&admin);
    }
    app.assert_database_has(
        "subscriptions",
        json!({
            "subscription_type_id": individual, "user_id": subscriber.id, "date_end": "2027-12-12",
        }),
    )
    .await;
    app.post(&admin)
        .acting_as(&editor)
        .form([
            ("plan_id", library.to_string()),
            ("institution_id", institution.to_string()),
            ("date_start", "2026-12-13".to_owned()),
            ("date_end", "2026-12-13".to_owned()),
            (
                "networks",
                "203.0.113.0/24\n2001:db8:1::/48\n198.51.100.7-198.51.100.9".to_owned(),
            ),
        ])
        .await
        .assert_redirect_to(&admin);

    let (article, _) = subscriber_article(primary, "subscriber-paper", &editor).await?;
    let (foreign_article, _) = subscriber_article(other, "another-paper", &editor).await?;
    let versions = format!("/editor/manuscripts/{article}/versions");
    app.post(&versions)
        .acting_as(&editor)
        .form([
            ("title", "Subscriber article"),
            ("summary", "Public abstract"),
            ("keywords", "research"),
        ])
        .await
        .assert_redirect_to(&versions);
    let draft: i64 = db::table("publications")
        .filter(col("manuscript_id").eq(article) & col("status").eq("draft"))
        .value("id")
        .await?
        .unwrap();
    let access = format!("{versions}/{draft}/access");
    app.put(&access)
        .acting_as(&editor)
        .json(json!({ "access_status": "embargo" }))
        .await
        .assert_invalid(&["embargo_date"]);
    app.put(&access)
        .acting_as(&editor)
        .form([("access_status", "subscription"), ("embargo_date", "")])
        .await
        .assert_redirect_to(&versions);
    app.post(format!("{versions}/{draft}/publish"))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.put(&access)
        .acting_as(&editor)
        .form([("access_status", "open")])
        .await
        .assert_status(404);
    let galley: i64 = db::table("galleys")
        .filter(col("publication_id").eq(draft))
        .value("id")
        .await?
        .unwrap();
    let site_session = json!({ "selected_journal_id": primary });
    app.get(format!("/publications/{article}"))
        .await
        .assert_header("cache-control", "private, no-store")
        .assert_inertia()
        .equals("article.abstract", "Public abstract")
        .equals("requiresSubscription", true)
        .equals("article.has_pdf", false);
    app.get(format!("/publications/{article}"))
        .acting_as(&subscriber)
        .await
        .assert_header("cache-control", "private, no-store")
        .assert_inertia()
        .equals("requiresSubscription", false)
        .equals("galleys.0.id", galley);
    for url in [
        format!("/publications/{article}/pdf"),
        format!("/publications/{article}/galleys/{galley}"),
        "/manuscripts/subscriber-paper/pdf".to_owned(),
        format!("/manuscripts/subscriber-paper/galleys/{galley}"),
        format!("/galleys/{galley}/view"),
        format!("/galleys/{galley}/download"),
    ] {
        app.get(&url)
            .with_session(site_session.clone())
            .await
            .assert_status(404);
        app.get(&url)
            .with_session(site_session.clone())
            .acting_as(&subscriber)
            .await
            .assert_ok()
            .assert_header("cache-control", "private, no-store");
    }
    let pdf = format!("/publications/{article}/pdf");
    app.get(&pdf).acting_as(&unverified).await.assert_status(404);
    app.get(&pdf)
        .with_ip([198, 51, 100, 4])
        .header("X-Forwarded-For", "203.0.113.8")
        .await
        .assert_status(404);
    for ip in ["203.0.113.8", "2001:db8:1::f", "198.51.100.8"] {
        app.get(&pdf).with_ip(ip.parse::<std::net::IpAddr>()?).await.assert_ok();
    }
    app.get(format!("/publications/{foreign_article}/pdf"))
        .acting_as(&subscriber)
        .with_ip([203, 0, 113, 8])
        .await
        .assert_status(404);
    let grant: i64 = db::table("subscriptions")
        .filter(col("user_id").eq(subscriber.id))
        .value("id")
        .await?
        .unwrap();
    let update = json!({ "status": "suspended", "date_end": "2027-12-12" });
    app.put(format!("/admin/journals/{other}/subscriptions/{grant}"))
        .acting_as(&editor)
        .json(update.clone())
        .await
        .assert_status(404);
    app.put(format!("{admin}/{grant}"))
        .acting_as(&editor)
        .json(update)
        .await
        .assert_redirect_to(&admin);
    app.get(&pdf).acting_as(&subscriber).await.assert_status(404);
    app.travel_to("2026-12-14T00:00:00Z".parse::<Timestamp>()?);
    app.get(&pdf).with_ip([203, 0, 113, 8]).await.assert_status(404);

    let legacy = db::table("subscription_types").insert_get_id(values! {
        name: "Legacy plan", cost_minor: 0, currency: "PHP", duration_months: 12, subscription_type: "individual",
    }, "id").await?;
    db::table("subscriptions")
        .insert(values! {
            subscription_type_id: legacy, user_id: subscriber.id, date_start: "2026-12-13",
            date_end: "2027-12-12", status: "active",
        })
        .await?;
    app.get(&pdf).acting_as(&subscriber).await.assert_status(404);
    let claim = format!("{site}/legacy-subscription-plans/{legacy}");
    app.patch(&claim).acting_as(&editor).await.assert_status(403);
    let administrator = User::factory()
        .state(|user, _| user.role("super_admin"))
        .create()
        .await?;
    app.get(&admin)
        .acting_as(&administrator)
        .await
        .assert_inertia()
        .equals("unscoped.0.id", legacy);
    app.patch(&claim)
        .acting_as(&administrator)
        .await
        .assert_redirect_to(&admin);
    app.get(&pdf).acting_as(&subscriber).await.assert_ok();
    app.patch(format!("/admin/journals/{other}/legacy-subscription-plans/{legacy}"))
        .acting_as(&administrator)
        .await
        .assert_status(404);

    db::table("publications")
        .filter(col("manuscript_id").eq(article))
        .update(values! { access_status: "restricted" })
        .await?;
    app.get(&pdf).acting_as(&subscriber).await.assert_status(404);
    Ok(())
}

async fn subscriber_article(journal: i64, slug: &str, author: &User) -> laravel::Result<(i64, i64)> {
    use laravel::{db::col, storage};

    let path = format!("galleys/{slug}.pdf");
    storage::disk("local")?
        .put(&path, "%PDF-1.4\nSubscriber PDF\n%%EOF")
        .await?;
    let article = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: author.id, title: "Subscriber article", slug: slug,
                abstract: "Public abstract", authors: "A. Santos", keywords: "research", status: "published",
            },
            "id",
        )
        .await?;
    let publication = db::table("publications")
        .insert_get_id(
            values! {
                manuscript_id: article, status: "published", version_stage: "published", access_status: "subscription",
            },
            "id",
        )
        .await?;
    db::table("manuscripts")
        .filter(col("id").eq(article))
        .update(values! { current_publication_id: publication })
        .await?;
    let galley = db::table("galleys")
        .insert_get_id(
            values! {
                publication_id: publication, label: "Subscriber PDF", file_path: &path,
                mime_type: "application/pdf", is_approved: true,
            },
            "id",
        )
        .await?;
    Ok((article, galley))
}

#[laravel::test]
async fn alternate_galleys_follow_version_approval_and_full_text_access(app: Application) -> laravel::Result<()> {
    use laravel::{db::col, http::client::Attachment, storage};

    let _disk = storage::fake("local")?;
    let journal = journal("multi-format").await?;
    let editor = cms_editor(journal).await?;
    let reader = User::factory().create().await?;
    let manuscript = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: editor.id, title: "Field research", slug: "field-research",
                authors: "A. Santos", abstract: "Public abstract", keywords: "research", status: "published",
            },
            "id",
        )
        .await?;
    let versions = format!("/editor/manuscripts/{manuscript}/versions");
    let correction = [
        ("title", "Field research revised"),
        ("summary", "Public abstract"),
        ("keywords", "research"),
    ];
    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    let draft = db::table("publications").filter(col("manuscript_id").eq(manuscript) & col("status").eq("draft"));
    let version: i64 = draft.clone().value("id").await?.unwrap();
    let upload = format!("{versions}/{version}/galleys");
    app.post(&upload)
        .acting_as(&editor)
        .form([("label", "Malformed XML")])
        .attach(
            "file",
            Attachment::from_data(b"<article><body></article>".to_vec(), "malformed.xml"),
        )
        .await
        .assert_invalid(&["file"]);

    let html = b"<!doctype html><html lang=\"en\"><title>Field research</title><p>HTML galley</p></html>".to_vec();
    let xhtml =
        b"<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><p>XHTML galley</p></html>".to_vec();
    let xml = br#"<?xml version="1.0"?>
<?xml-stylesheet href="https://example.invalid/transform.xsl"?>
<!DOCTYPE article SYSTEM "https://example.invalid/JATS.dtd" [
    <!ENTITY external SYSTEM "file:///unavailable">
]>
<article xmlns:xlink="http://www.w3.org/1999/xlink">
  <front><article-meta>
    <title-group><article-title>Field &amp; coastal research</article-title></title-group>
    <abstract><p>Results from <italic>field sites</italic>.</p></abstract>
  </article-meta></front>
  <body><sec><title>Findings</title>
    <p>XML galley &#x2014; &external; <![CDATA[<img src="ignored">]]></p>
    <p><ext-link xlink:href="javascript:alert(1)">Source link</ext-link></p>
    <script>discard script text</script>
    <list list-type="order"><list-item><p>First sample</p></list-item></list>
    <table-wrap><caption><p>Sampling sites</p></caption><table><tbody>
      <tr><th colspan="2" onclick="alert(1)">Region</th></tr><tr><td>A</td><td>B</td></tr>
    </tbody></table></table-wrap>
  </sec></body>
  <back><ref-list><title>References</title><ref><mixed-citation>Research archive.</mixed-citation></ref></ref-list></back>
</article>"#
        .to_vec();
    let other_xml = b"<records><record>Data export</record></records>".to_vec();
    let mut epub = vec![0; 30];
    epub[..4].copy_from_slice(b"PK\x03\x04");
    epub.extend_from_slice(b"mimetypeapplication/epub+zip");
    let mut mobi = vec![0; 69];
    mobi[60..68].copy_from_slice(b"BOOKMOBI");
    app.post(&upload)
        .acting_as(&editor)
        .form([("label", "Invalid EPUB")])
        .attach("file", Attachment::from_data(b"Plain text".to_vec(), "invalid.epub"))
        .await
        .assert_invalid(&["file"]);

    let formats = [
        ("HTML", "article.html", html, "text/html; charset=utf-8"),
        ("XHTML", "article.xhtml", xhtml, "text/html; charset=utf-8"),
        ("XML", "article.xml", xml, "text/html; charset=utf-8"),
        ("EPUB", "article.epub", epub, "application/epub+zip"),
        ("MOBI", "article.mobi", mobi, "application/x-mobipocket-ebook"),
        ("Metadata XML", "article.xml", other_xml, "application/xml"),
    ];
    let publish = format!("{versions}/{version}/publish");
    let mut files = Vec::new();
    for (label, filename, bytes, mime) in formats {
        app.post(&upload)
            .acting_as(&editor)
            .form([("label", label)])
            .attach("file", Attachment::from_data(bytes.clone(), filename))
            .await
            .assert_redirect_to(&versions);
        let file: i64 = db::table("galleys")
            .filter(col("publication_id").eq(version) & col("label").eq(label))
            .value("id")
            .await?
            .unwrap();
        let link = format!("/publications/{manuscript}/galleys/{file}");
        app.get(&link).await.assert_status(404);
        files.push((file, label, filename, bytes, mime, link));
    }
    app.post(&publish).acting_as(&editor).await.assert_invalid(&["galleys"]);
    let preview = format!("{upload}/{}", files[0].0);
    app.get(&preview).acting_as(&reader).await.assert_status(403);
    app.get(&preview)
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("referrer-policy", "no-referrer");
    let (xml_id, _, _, xml_source, _, xml_link) = &files[2];
    let xml_preview = format!("{upload}/{xml_id}");
    app.get(&xml_preview).acting_as(&reader).await.assert_status(403);
    app.get(&xml_preview)
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_see_html("<h1>Field &amp; coastal research</h1>");
    let source = app.get(format!("{xml_preview}?download=true")).acting_as(&editor).await;
    source
        .assert_ok()
        .assert_header("content-type", "application/xml")
        .assert_header("content-disposition", "attachment; filename=\"article.xml\"");
    assert_eq!(source.text().as_bytes(), xml_source);
    app.get(format!("{xml_link}?download=true")).await.assert_status(404);

    for (file, ..) in &files {
        app.post(format!("{upload}/{file}/approve"))
            .acting_as(&editor)
            .await
            .assert_redirect_to(&versions);
    }
    app.post(&publish)
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.get(format!("/publications/{manuscript}"))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("article.has_pdf", false)
        .equals("galleys.0.mime_type", "text/html")
        .equals("galleys.4.mime_type", "application/x-mobipocket-ebook");
    app.get(format!("/publications/{manuscript}/pdf"))
        .await
        .assert_status(404);

    for (file, label, filename, bytes, mime, link) in &files {
        let response = app.get(link).await;
        response
            .assert_ok()
            .assert_header("content-type", mime)
            .assert_header("cache-control", "private, no-store");
        if *label == "XML" {
            response
                .assert_header("content-disposition", "inline; filename=\"article.html\"")
                .assert_see_html("<h1>Field &amp; coastal research</h1>")
                .assert_see_html("<em>field sites</em>")
                .assert_see_html("<h2>Findings</h2>")
                .assert_see_html("XML galley — &amp;external; &lt;img src=&quot;ignored&quot;&gt;")
                .assert_see_html("<ol><li><p>First sample</p></li></ol>")
                .assert_see_html("<th colspan=\"2\">Region</th>")
                .assert_see_html("<h2>References</h2><div>Research archive.</div>")
                .assert_dont_see("https://example.invalid")
                .assert_dont_see("javascript:")
                .assert_dont_see("discard script text");
        } else {
            assert_eq!(response.text().as_bytes(), bytes);
        }
        if matches!(*label, "HTML" | "XHTML" | "XML") {
            response.assert_header("content-security-policy",
                "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
        } else {
            response.assert_header("content-disposition", &format!("attachment; filename=\"{filename}\""));
        }
        app.assert_database_has("galleys", json!({ "id": file, "download_count": 1 }))
            .await;
    }
    app.get(format!("/galleys/{}/download", files[0].0))
        .await
        .assert_header("content-disposition", "attachment; filename=\"article.html\"");
    for link in [
        format!("{xml_link}?download=true"),
        format!("/galleys/{xml_id}/download"),
    ] {
        let source = app.get(link).await;
        source
            .assert_ok()
            .assert_header("content-type", "application/xml")
            .assert_header("content-disposition", "attachment; filename=\"article.xml\"");
        assert_eq!(source.text().as_bytes(), xml_source);
    }

    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    let next: i64 = draft.value("id").await?.unwrap();
    assert_eq!(
        db::table("galleys")
            .filter(col("publication_id").eq(next))
            .count()
            .await?,
        6
    );

    db::table("publications")
        .filter(col("id").eq(version))
        .update(values! { access_status: "subscription" })
        .await?;
    app.get(&files[0].5).acting_as(&reader).await.assert_status(404);
    app.get(xml_link).acting_as(&reader).await.assert_status(404);
    app.get(format!("{xml_link}?download=true"))
        .acting_as(&reader)
        .await
        .assert_status(404);
    let plan = db::table("subscription_types")
        .insert_get_id(
            values! {
                journal_id: journal, name: "Individual", cost_minor: 0, currency: "USD",
                duration_months: 12_i64, subscription_type: "individual",
            },
            "id",
        )
        .await?;
    db::table("subscriptions")
        .insert(values! {
            subscription_type_id: plan, user_id: reader.id,
            date_start: "2000-01-01", date_end: "2099-12-31", status: "active",
        })
        .await?;
    app.get(&files[0].5).acting_as(&reader).await.assert_ok();
    db::table("galleys")
        .filter(col("id").eq(*xml_id))
        .update(values! { mime_type: "text/xml" })
        .await?;
    app.get(xml_link)
        .acting_as(&reader)
        .await
        .assert_ok()
        .assert_see_html("<h2>Findings</h2>");
    app.post(format!("{versions}/{version}/retract"))
        .acting_as(&editor)
        .form([("reason", "Withdrawn following a correction review.")])
        .await
        .assert_redirect_to(&versions);
    app.get(&files[0].5).acting_as(&reader).await.assert_status(404);
    app.get(xml_link).acting_as(&reader).await.assert_status(404);
    Ok(())
}

#[laravel::test]
async fn external_galleys_only_redirect_from_approved_public_versions(app: Application) -> laravel::Result<()> {
    use laravel::{db::col, time::Timestamp};

    app.travel_to("2026-12-13T12:00:00Z".parse::<Timestamp>()?);
    let primary = journal("external-galleys").await?;
    let other = journal("other-publisher").await?;
    let editor = cms_editor(primary).await?;
    let reader = User::factory().create().await?;
    let manuscript = db::table("manuscripts")
        .insert_get_id(
            values! {
                journal_id: primary, user_id: editor.id, title: "Linked research", slug: "linked-research",
                authors: "A. Santos", abstract: "Public abstract", keywords: "research", status: "published",
            },
            "id",
        )
        .await?;
    let versions = format!("/editor/manuscripts/{manuscript}/versions");
    let correction = [
        ("title", "Linked research revised"),
        ("summary", "Public abstract"),
        ("keywords", "research"),
    ];
    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    let versions_query = db::table("publications").filter(col("manuscript_id").eq(manuscript));
    let version: i64 = versions_query
        .clone()
        .filter(col("status").eq("draft"))
        .value("id")
        .await?
        .unwrap();
    let original: i64 = versions_query
        .clone()
        .filter(col("status").eq("published"))
        .value("id")
        .await?
        .unwrap();
    let imported = db::table("galleys")
        .insert_get_id(
            values! {
                publication_id: original, label: "Imported external PDF", locale: "en", mime_type: "application/pdf",
                remote_url: "https://archives.example.test/legacy.pdf", is_approved: true,
            },
            "id",
        )
        .await?;
    let article = format!("/publications/{manuscript}");
    let imported_link = format!("{article}/galleys/{imported}");
    app.get(&imported_link)
        .await
        .assert_redirect_to("https://archives.example.test/legacy.pdf");

    let create = format!("{versions}/{version}/external-galleys");
    let approval = |galley| format!("{versions}/{version}/galleys/{galley}/approve");
    let unsecure = [
        ("label", "External PDF"),
        ("remote_url", "http://archive.example.test/paper.pdf"),
        ("mime_type", "application/pdf"),
    ];
    app.post(&create)
        .acting_as(&editor)
        .form(unsecure)
        .await
        .assert_invalid(&["remote_url"]);
    let with_credentials = [
        ("label", "External PDF"),
        ("remote_url", "https://reader@archive.example.test/paper.pdf"),
        ("mime_type", "application/pdf"),
    ];
    app.post(&create)
        .acting_as(&editor)
        .form(with_credentials)
        .await
        .assert_invalid(&["remote_url"]);
    let target = format!(
        "https://archive.example.test/{}/paper.pdf",
        "journal-article".repeat(20)
    );
    let form = [
        ("label", "External PDF"),
        ("remote_url", target.as_str()),
        ("mime_type", "application/pdf"),
    ];
    app.post(&create).acting_as(&reader).form(form).await.assert_status(403);
    app.post(&create)
        .acting_as(&editor)
        .form(form)
        .await
        .assert_redirect_to(&versions);
    let query = db::table("galleys").filter(col("publication_id").eq(version));
    let id: i64 = query.clone().value("id").await?.unwrap();
    let link = format!("{article}/galleys/{id}");
    let preview = format!("{versions}/{version}/galleys/{id}");
    app.get(&link).await.assert_status(404);
    app.get(&preview).acting_as(&reader).await.assert_status(403);
    app.get(&preview).acting_as(&editor).await.assert_redirect_to(&target);
    app.post(approval(id))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    assert!(query.clone().value::<bool>("is_approved").await?.unwrap());

    let replacement = "https://publisher.example.test/revised.pdf";
    app.put(format!("{create}/{id}"))
        .acting_as(&editor)
        .form([
            ("label", "Final external PDF"),
            ("remote_url", replacement),
            ("mime_type", "application/pdf"),
        ])
        .await
        .assert_redirect_to(&versions);
    assert!(!query.clone().value::<bool>("is_approved").await?.unwrap());
    let publish = format!("{versions}/{version}/publish");
    app.post(&publish).acting_as(&editor).await.assert_invalid(&["galleys"]);
    app.post(approval(id))
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.post(&publish)
        .acting_as(&editor)
        .await
        .assert_redirect_to(&versions);
    app.get(&imported_link).await.assert_status(404);

    app.get(&article)
        .await
        .assert_inertia()
        .equals("article.has_pdf", false)
        .equals("galleys.0.external_host", "publisher.example.test")
        .missing("galleys.0.remote_url");
    app.get(format!("{article}/pdf")).await.assert_status(404);
    app.get(&link)
        .await
        .assert_redirect_to(replacement)
        .assert_header("cache-control", "private, no-store")
        .assert_header("referrer-policy", "no-referrer");
    app.get(format!("/galleys/{id}/download"))
        .await
        .assert_redirect_to(replacement);
    app.get(format!("/galleys/{id}/view"))
        .with_session(json!({ "selected_journal_id": other }))
        .await
        .assert_status(404);
    app.assert_database_has("galleys", json!({ "id": id, "download_count": 0 }))
        .await;

    app.post(&versions)
        .acting_as(&editor)
        .form(correction)
        .await
        .assert_redirect_to(&versions);
    let next: i64 = versions_query
        .clone()
        .filter(col("status").eq("draft"))
        .value("id")
        .await?
        .unwrap();
    app.assert_database_has(
        "galleys",
        json!({ "publication_id": next, "remote_url": replacement, "is_approved": true }),
    )
    .await;

    let current = versions_query.filter(col("id").eq(version));
    current
        .clone()
        .update(values! { access_status: "subscription" })
        .await?;
    let plan = db::table("subscription_types")
        .insert_get_id(
            values! {
                journal_id: primary, name: "Reader subscription", cost_minor: 0, currency: "USD",
                duration_months: 12_i64, subscription_type: "individual",
            },
            "id",
        )
        .await?;
    db::table("subscriptions")
        .insert(values! {
            subscription_type_id: plan, user_id: reader.id, status: "active",
            date_start: "2026-12-01", date_end: "2026-12-31",
        })
        .await?;
    app.get(&link).acting_as(&reader).await.assert_status(404);
    app.get(&article)
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("galleys", json!([]));

    current
        .update(values! { access_status: "embargo", embargo_date: "2026-12-14" })
        .await?;
    app.get(&link).await.assert_status(404);
    app.travel_to("2026-12-14T00:00:00Z".parse::<Timestamp>()?);
    app.get(&link).await.assert_redirect_to(replacement);
    app.post(format!("{versions}/{version}/retract"))
        .acting_as(&editor)
        .form([("reason", "Withdrawn at the authors' request.")])
        .await
        .assert_redirect_to(&versions);
    app.get(&link).await.assert_status(404);
    Ok(())
}
