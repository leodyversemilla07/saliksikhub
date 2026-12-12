use app::models::User;
use laravel::db::{self, col, values};
use laravel::http::client;
use laravel::testing::prelude::*;

fn indexing_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("APP_URL", "https://journals.example.test"),
            ("OAI_REPOSITORY_IDENTIFIER", "index.example.test"),
            ("OAI_ADMIN_EMAIL", "index@example.test"),
            ("CROSSREF_USERNAME", "test-crossref"),
            ("CROSSREF_PASSWORD", "test-password"),
            ("CROSSREF_DOI_PREFIX", "10.1234"),
            ("DATACITE_USERNAME", "test-datacite"),
            ("DATACITE_PASSWORD", "test-password"),
            ("DATACITE_DOI_PREFIX", "10.1234"),
        ])
        .create()
}

struct Record {
    manuscript: i64,
    publication: i64,
    journal: i64,
    issue: i64,
    author: u64,
}

async fn record(slug: &str, doi: Option<&str>) -> laravel::Result<Record> {
    let author = User::factory().create().await?.id;
    let institution = db::table("institutions")
        .insert_get_id(values! { name: "Research & Education", slug: slug }, "id")
        .await?;
    let journal = db::table("journals")
        .insert_get_id(
            values! {
                name: "Journal of Research", slug: slug, institution_id: institution, issn: "1234-5679",
            },
            "id",
        )
        .await?;
    let issue = db::table("issues").insert_get_id(values! {
        journal_id: journal, user_id: author, issue_title: "December issue", volume_number: 1_i64, issue_number: 2_i64,
        description: "Research issue", status: "published", publication_date: "2026-12-01",
    }, "id").await?;
    let manuscript = db::table("manuscripts").insert_get_id(values! {
        journal_id: journal, issue_id: issue, user_id: author, title: "Research & development", slug: slug,
        authors: r#"["Ana Santos", "Reyes, Leo"]"#, abstract: "A < B", keywords: "research, development", doi: doi,
        status: "published", publication_date: "2026-12-05", volume: "1", issue: "2", page_range: "13–15",
        updated_at: "2026-12-05T00:00:00+00:00",
    }, "id").await?;
    let publication = db::table("publications").insert_get_id(values! {
        manuscript_id: manuscript, title: "Research & development", status: "published", version_stage: "published",
        updated_at: "2026-12-05T00:00:00+00:00",
    }, "id").await?;
    db::table("manuscripts")
        .filter(col("id").eq(manuscript))
        .update(values! { current_publication_id: publication })
        .await?;
    Ok(Record {
        manuscript,
        publication,
        journal,
        issue,
        author,
    })
}

#[laravel::test(app = indexing_app)]
async fn harvesting_and_pubmed_export_current_articles_and_handle_retractions(app: Application) -> laravel::Result<()> {
    let article = record("indexed", Some("10.1234/indexed")).await?;
    let identifier = format!("oai:index.example.test:manuscript:{}", article.manuscript);
    let legacy_id = format!("oai:index.example.test:publication:{}", article.publication);
    let url = format!("/publications/{}", article.manuscript);
    app.get(&url)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("pdfBase", &url)
        .equals("article.doi", "10.1234/indexed");
    app.get("/api/oai?verb=Identify")
        .await
        .assert_ok()
        .assert_see_html("<protocolVersion>2.0</protocolVersion>");
    app.get("/api/oai?verb=Identify&verb=ListRecords")
        .await
        .assert_ok()
        .assert_see_html("code=\"badVerb\"");
    app.get("/api/oai?verb=ListMetadataFormats")
        .await
        .assert_ok()
        .assert_see("oai_dc");
    app.get("/api/oai?verb=ListRecords&metadataPrefix=oai_dc&from=2026-12-06")
        .await
        .assert_see_html("code=\"noRecordsMatch\"");
    app.get("/api/oai?verb=ListRecords&metadataPrefix=oai_dc&from=2026-12-05&until=2026-12-05")
        .await
        .assert_ok()
        .assert_see_html("<dc:title>Research &amp; development</dc:title>")
        .assert_see_html("<dc:description>A &lt; B</dc:description>")
        .assert_see(&identifier);
    app.get(format!(
        "/api/oai?verb=GetRecord&metadataPrefix=oai_dc&identifier={legacy_id}"
    ))
    .await
    .assert_see_html("<dc:creator>Ana Santos</dc:creator>");
    let export = format!("/api/pubmed/publications/{}", article.publication);
    app.get(&export)
        .await
        .assert_ok()
        .assert_see_html("<LastName>Reyes</LastName>")
        .assert_see_html("<ArticleId IdType=\"doi\">10.1234/indexed</ArticleId>")
        .assert_see_html("<FirstPage>13</FirstPage><LastPage>15</LastPage>");
    app.get(format!("/api/pubmed/issue/{}", article.issue))
        .await
        .assert_ok()
        .assert_see_html("<ArticleSet>");
    app.post("/api/pubmed/batch")
        .json(json!({"publication_ids": [article.publication, article.publication]}))
        .await
        .assert_ok();
    app.post("/api/pubmed/batch")
        .json(json!({"publication_ids": [article.publication, 99999]}))
        .await
        .assert_status(404);

    db::table("publications")
        .filter(col("id").eq(article.publication))
        .update(values! {
            status: "declined", version_stage: "retracted", updated_at: "2026-12-06T00:00:00+00:00",
        })
        .await?;
    app.get(format!(
        "/api/oai?verb=GetRecord&metadataPrefix=oai_dc&identifier={identifier}"
    ))
    .await
    .assert_ok()
    .assert_see_html("<header status=\"deleted\">")
    .assert_see_html("<datestamp>2026-12-06</datestamp>")
    .assert_dont_see_html("<metadata>");
    app.get(&export).await.assert_status(404);
    app.get(&url)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("article.has_pdf", false);
    Ok(())
}

#[laravel::test(app = indexing_app)]
async fn harvest_pagination_keeps_the_date_and_set_filters(app: Application) -> laravel::Result<()> {
    let article = record("pages", None).await?;
    let other = record("other-journal", None).await?;
    let mut rows = Vec::new();
    for index in 0..101 {
        rows.push(values! {
            journal_id: article.journal, user_id: article.author, title: format!("Indexed article {index}"),
            slug: format!("article-{index}"), authors: "Ana Santos", abstract: "Summary", keywords: "research",
            status: "published", publication_date: "2026-12-05", updated_at: "2026-12-05T00:00:00+00:00",
        });
    }
    db::table("manuscripts").insert(rows).await?;
    db::table("manuscripts")
        .insert(values! {
            journal_id: article.journal, user_id: article.author, title: "Draft item", slug: "draft-item",
            authors: "Ana Santos", abstract: "Private", keywords: "research", status: "submitted",
        })
        .await?;
    let set = format!("journal:{}", article.journal);
    let listing = app
        .get(format!(
            "/api/oai?verb=ListIdentifiers&metadataPrefix=oai_dc&set={set}&until=2026-12-05"
        ))
        .await;
    let xml = listing.assert_ok().text();
    assert_eq!(xml.matches("<header>").count(), 100);
    assert!(!xml.contains(&format!("manuscript:{}</identifier>", other.manuscript)));
    let token = xml
        .split_once("<resumptionToken>")
        .unwrap()
        .1
        .split_once("</resumptionToken>")
        .unwrap()
        .0;
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("verb", "ListIdentifiers")
        .append_pair("resumptionToken", token)
        .finish();
    let second = app.get(format!("/api/oai?{query}")).await;
    let xml = second.assert_ok().assert_see_html("<resumptionToken/>").text();
    assert_eq!(xml.matches("<header>").count(), 2);
    Ok(())
}

#[laravel::test(app = indexing_app)]
async fn doi_commands_preview_and_track_fake_agency_receipts(app: Application) -> laravel::Result<()> {
    let crossref = record("crossref", None).await?;
    let datacite = record("datacite", Some("10.1234/datacite")).await?;
    let http = client::fake()
        .with(
            "https://test.crossref.org/servlet/deposit",
            "SUCCESS: Your submission was received",
        )
        .with(
            "https://doi.crossref.org/servlet/deposit",
            "SUCCESS: Your submission was received",
        )
        .with("https://api.datacite.org/dois/10.1234/datacite", 404)
        .with(
            "https://api.datacite.org/dois",
            client::response().status(201).json(json!({
                "data": { "id": "10.1234/datacite", "attributes": { "state": "findable" } },
            })),
        )
        .prevent_stray_requests();
    app.command(&format!(
        "doi:assign {} https://doi.org/10.1234/Crossref",
        crossref.manuscript
    ))
    .await
    .assert_successful()
    .assert_output_contains("Assigned 10.1234/crossref.");
    let command = format!("doi:deposit {}", crossref.manuscript);
    app.command(&command)
        .await
        .assert_successful()
        .assert_output_contains("<doi>10.1234/crossref</doi>")
        .assert_output_contains(&format!(
            "https://journals.example.test/publications/{}",
            crossref.manuscript
        ));
    http.assert_nothing_sent();
    app.command(&format!("{command} --submit"))
        .await
        .assert_successful()
        .assert_output_contains("Sandbox:");
    app.assert_database_has("dois", json!({"doi": "10.1234/crossref", "status": "assigned"}))
        .await;
    app.command(&format!("{command} --submit --production"))
        .await
        .assert_successful()
        .assert_output_contains("for processing");
    app.assert_database_has(
        "dois",
        json!({"doi": "10.1234/crossref", "status": "submitted", "registered_at": null}),
    )
    .await;
    app.command(&format!("{command} --submit --production"))
        .await
        .assert_failed();
    http.assert_sent(|request| {
        request.url().starts_with("https://doi.crossref.org/")
            && request.data()["operation"] == "doMDUpload"
            && request.files().iter().any(|file| {
                file.name() == "fname" && String::from_utf8_lossy(file.contents()).contains("<journal_issue>")
            })
    });
    app.command(&format!(
        "doi:deposit {} --agency datacite --submit --production",
        datacite.manuscript
    ))
    .await
    .assert_successful()
    .assert_output_contains("is findable");
    http.assert_sent(|request| {
        request.method() == "POST"
            && request.url() == "https://api.datacite.org/dois"
            && request.has_header("content-type", "application/vnd.api+json")
            && request.data()["data"]["attributes"]["event"] == "publish"
    });
    http.assert_sent_count(4);
    app.command("doi:status 10.1234/datacite")
        .await
        .assert_successful()
        .assert_output_contains("deposited");
    Ok(())
}
