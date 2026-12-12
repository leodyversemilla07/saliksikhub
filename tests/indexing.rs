use app::models::User;
use laravel::db::{self, col, values};
use laravel::http::client;
use laravel::testing::prelude::*;

const READER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36";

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
async fn harvesting_and_xml_exports_show_current_articles_and_handle_retractions(
    app: Application,
) -> laravel::Result<()> {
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
        .assert_see("oai_dc")
        .assert_see_html("<metadataPrefix>jats</metadataPrefix>")
        .assert_see("https://journals.example.test/api/oai/jats.xsd");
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

    let jats = format!("/api/jats/publications/{}", article.publication);
    app.get(&jats)
        .await
        .assert_ok()
        .assert_see_html(&format!(
            "<journal-id journal-id-type=\"publisher-id\">{}</journal-id>",
            article.journal
        ))
        .assert_see_html("<article-title>Research &amp; development</article-title>")
        .assert_see_html("<article-id pub-id-type=\"doi\">10.1234/indexed</article-id>")
        .assert_see_html("<abstract><p>A &lt; B</p></abstract>");
    app.get(format!("/api/jats/issue/{}", article.issue))
        .await
        .assert_ok()
        .assert_json_path("count", 1);
    app.post("/api/jats/batch")
        .json(json!({"publication_ids": [article.publication]}))
        .await
        .assert_ok()
        .assert_see_html("<surname>Santos</surname>");
    app.get(format!(
        "/api/oai?verb=GetRecord&metadataPrefix=jats&identifier={identifier}"
    ))
    .await
    .assert_ok()
    .assert_see_html("xmlns:jats=\"https://jats.nlm.nih.gov/ns/publishing/1.3/\"")
    .assert_see_html("<article-title>Research &amp; development</article-title>")
    .assert_dont_see_html("<!DOCTYPE article");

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
    app.get(&jats).await.assert_status(404);
    app.get(format!(
        "/api/oai?verb=GetRecord&metadataPrefix=jats&identifier={identifier}"
    ))
    .await
    .assert_ok()
    .assert_see_html("<header status=\"deleted\">")
    .assert_dont_see_html("<metadata>");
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
    let token = token.replace("ListIdentifiers|oai_dc|", "ListRecords|jats|");
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("verb", "ListRecords")
        .append_pair("resumptionToken", &token)
        .finish();
    let xml = app.get(format!("/api/oai?{query}")).await.assert_ok().text();
    assert_eq!(xml.matches("<article-title>").count(), 2);
    assert!(!xml.contains("<dc:title>"));
    Ok(())
}

#[laravel::test(app = indexing_app)]
async fn usage_reports_count_successful_public_requests_and_scope_exports(app: Application) -> laravel::Result<()> {
    use laravel::http::Method;
    use laravel::storage;
    use laravel::time::Timestamp;

    app.travel_to("2026-12-12T18:00:00Z".parse::<Timestamp>()?);
    let _disk = storage::fake("local")?;
    let indexed = record("counted", None).await?;
    let other = record("other", None).await?;
    let outside = User::factory().create().await?;
    let editor = User::factory().create().await?;
    db::table("journal_user")
        .insert(values! { journal_id: indexed.journal, user_id: editor.id, role: "managing_editor" })
        .await?;
    let path = "galleys/counted.pdf";
    storage::disk("local")?.put(path, "%PDF-1.4\n%%EOF\n").await?;
    let galley = db::table("galleys")
        .insert_get_id(
            values! {
                publication_id: indexed.publication, label: "PDF", mime_type: "application/pdf", file_path: path,
                is_approved: true, download_count: 10_i64,
            },
            "id",
        )
        .await?;
    let permanent = format!("/publications/{}", indexed.manuscript);
    let pdf = format!("{permanent}/pdf");
    app.get("/manuscripts/counted").await.assert_ok();
    app.get(&permanent).await.assert_ok();
    app.get(&permanent).header("sec-purpose", "prefetch").await.assert_ok();
    app.get(&permanent)
        .header("user-agent", "TestCrawler/1.0")
        .await
        .assert_ok();
    app.get(format!("/publications/{}", other.manuscript)).await.assert_ok();
    app.request(Method::HEAD, &pdf).await.assert_ok();
    app.get(&pdf).header("range", "bytes=4-8").await.assert_status(206);
    app.get(&pdf).header("range", "bytes=0-8").await.assert_status(206);
    app.get(format!("/galleys/{galley}/download")).await.assert_ok();
    app.get(&pdf).header("range", "bytes=99999-").await.assert_status(416);
    let direct = format!("{permanent}/galleys/{galley}");
    db::table("galleys")
        .filter(col("id").eq(galley))
        .update(values! { file_path: "galleys/missing.pdf" })
        .await?;
    app.get(&direct).await.assert_status(404);
    db::table("galleys")
        .filter(col("id").eq(galley))
        .update(values! { file_path: path })
        .await?;
    let private = format!(
        "/editor/manuscripts/{}/versions/{}/galleys/{galley}",
        indexed.manuscript, indexed.publication
    );
    app.get(&private).acting_as(&editor).await.assert_ok();
    db::table("publications")
        .filter(col("id").eq(indexed.publication))
        .update(values! { version_stage: "retracted", status: "declined" })
        .await?;
    app.get(&permanent).await.assert_ok();
    app.get(&direct).await.assert_status(404);

    app.get("/statistics").acting_as(&outside).await.assert_status(403);
    let range = "start_date=2026-12-12&end_date=2026-12-12";
    app.get(format!("/statistics?{range}"))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("UsageReport")
        .equals("totals.article_views", 2)
        .equals("totals.full_text_requests", 2)
        .equals("monthly.2026-12.article_views", 2)
        .equals("articles.0.id", indexed.manuscript)
        .missing("articles.1");
    app.get(format!("/statistics/manuscripts/{}/export?{range}", other.manuscript))
        .acting_as(&editor)
        .await
        .assert_status(404);
    app.get("/statistics?start_date=2026-12-13&end_date=2026-12-12")
        .acting_as(&editor)
        .await
        .assert_status(422);
    db::table("manuscripts")
        .filter(col("id").eq(indexed.manuscript))
        .update(values! { title: "=Research" })
        .await?;
    app.get(format!("/statistics/export?{range}"))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_header("content-type", "text/csv; charset=utf-8")
        .assert_header("cache-control", "private, no-store")
        .assert_see_html("\"'=Research\",2,2");
    app.assert_database_has("galleys", json!({"id": galley, "download_count": 12}))
        .await;
    Ok(())
}

#[laravel::test(app = indexing_app)]
async fn sushi_reports_monthly_counter_metrics_and_isolates_institutions(app: Application) -> laravel::Result<()> {
    use laravel::storage;
    use laravel::time::Timestamp;

    let _disk = storage::fake("local")?;
    app.travel_to("2026-12-12T12:00:00Z".parse::<Timestamp>()?);
    let article = record("counter", Some("10.1234/counter")).await?;
    let other = record("other-counter", None).await?;
    let institution: i64 = db::table("journals")
        .filter(col("id").eq(article.journal))
        .value("institution_id")
        .await?
        .unwrap();
    let outside: i64 = db::table("journals")
        .filter(col("id").eq(other.journal))
        .value("institution_id")
        .await?
        .unwrap();
    db::table("counter_reporting_start")
        .insert(values! { id: 1_i64, date: "2026-11-20" })
        .await?;
    let path = "manuscripts/counter.pdf";
    storage::disk("local")?.put(path, "%PDF-1.4\n%%EOF").await?;
    db::table("manuscripts")
        .filter(col("id").eq(article.manuscript))
        .update(values! { final_pdf_path: path })
        .await?;
    let public = format!("/publications/{}", article.manuscript);
    let pdf = format!("{public}/pdf");
    let browser = app.get(&public).header("user-agent", READER_AGENT).await;
    browser.assert_ok();
    app.travel_to("2026-12-12T12:00:09Z".parse::<Timestamp>()?);
    app.get("/manuscripts/counter")
        .header("user-agent", READER_AGENT)
        .with_cookies_from(&browser)
        .await
        .assert_ok();
    app.get(&pdf)
        .header("user-agent", READER_AGENT)
        .with_cookies_from(&browser)
        .await
        .assert_ok();
    app.get(&pdf)
        .header("user-agent", READER_AGENT)
        .with_cookies_from(&browser)
        .await
        .assert_ok();
    app.travel_to("2026-12-12T12:00:45Z".parse::<Timestamp>()?);
    app.get(&pdf)
        .header("user-agent", READER_AGENT)
        .with_cookies_from(&browser)
        .await
        .assert_ok();
    app.travel_to("2026-12-13T12:00:00Z".parse::<Timestamp>()?);
    app.get(&pdf)
        .header("user-agent", READER_AGENT)
        .with_cookies_from(&browser)
        .await
        .assert_ok();
    app.get(&public).header("user-agent", READER_AGENT).await.assert_ok();
    app.get(&public).header("user-agent", "AddThis").await.assert_ok();
    app.get(&public)
        .header("user-agent", READER_AGENT)
        .header("sec-gpc", "1")
        .await
        .assert_ok();
    app.get(format!("/publications/{}", other.manuscript))
        .header("user-agent", READER_AGENT)
        .await
        .assert_ok();

    app.travel_to("2027-01-02T12:00:00Z".parse::<Timestamp>()?);
    let issued = app.command(&format!("sushi:issue {institution} library")).await;
    let key = issued
        .assert_successful()
        .output()
        .lines()
        .find_map(|line| line.strip_prefix("API_Key: "))
        .unwrap();
    assert_eq!(key.len(), 48);
    let digest: String = db::table("sushi_credentials")
        .filter(col("institution_id").eq(institution))
        .value("api_key_hash")
        .await?
        .unwrap();
    assert_eq!(digest.len(), 64);
    assert_ne!(digest, key);
    let scope = format!("customer_id=institution-{institution}&requestor_id=library");
    let listing = format!("/api/sushi/r51/reports?{scope}");
    app.get("/api/sushi/r51/status")
        .await
        .assert_ok()
        .assert_json_path("Service_Active", true);
    app.get(&listing)
        .await
        .assert_status(401)
        .assert_json_path("Code", 2020);
    app.get(&listing)
        .header("x-api-key", key)
        .await
        .assert_ok()
        .assert_json_path("0.Report_ID", "TR")
        .assert_json_path("0.First_Month_Available", "2026-12");
    app.get(format!("/api/sushi/r51/members?{scope}"))
        .header("x-api-key", key)
        .await
        .assert_ok()
        .assert_json_path("0.Customer_ID", format!("institution-{institution}"));
    app.get(format!(
        "/api/sushi/r51/reports?customer_id=institution-{outside}&requestor_id=library"
    ))
    .header("x-api-key", key)
    .await
    .assert_status(401)
    .assert_json_path("Code", 2020);

    let range = format!("{scope}&begin_date=2026-12&end_date=2026-12");
    let title = app
        .get(format!("/api/sushi/r51/reports/tr_j3?{range}"))
        .header("x-api-key", key)
        .await;
    title
        .assert_ok()
        .assert_header("cache-control", "private, no-store")
        .assert_json_path("Report_Header.Release", "5.1")
        .assert_json_path("Report_Header.Report_Filters.End_Date", "2026-12-31")
        .assert_json_path("Report_Items.0.Attribute_Performance.0.Access_Type", "Open")
        .assert_json_path(
            "Report_Items.0.Attribute_Performance.0.Performance.Total_Item_Investigations.2026-12",
            5,
        )
        .assert_json_path(
            "Report_Items.0.Attribute_Performance.0.Performance.Unique_Item_Investigations.2026-12",
            3,
        )
        .assert_json_path(
            "Report_Items.0.Attribute_Performance.0.Performance.Total_Item_Requests.2026-12",
            3,
        )
        .assert_json_path(
            "Report_Items.0.Attribute_Performance.0.Performance.Unique_Item_Requests.2026-12",
            2,
        );
    assert_eq!(title.json()["Report_Items"].as_array().unwrap().len(), 1);
    app.get(format!("/api/sushi/r51/reports/tr_j1?{range}"))
        .header("x-api-key", key)
        .await
        .assert_ok()
        .assert_json_path("Report_Items", json!([]))
        .assert_json_path("Report_Header.Exceptions.0.Code", 3030);
    app.get(format!("/api/sushi/r51/reports/ir?{range}&include_parent_details=True&yop=2025-2026&metric_type=Unique_Item_Requests&api_key={key}"))
        .await.assert_ok().assert_json_path("Report_Items.0.Items.0.Item_ID.DOI", "10.1234/counter")
        .assert_json_path("Report_Items.0.Items.0.Attribute_Performance.0.Performance", json!({"Unique_Item_Requests": {"2026-12": 2}}));

    app.get(format!(
        "/api/sushi/r51/reports/tr?{scope}&begin_date=2026-11&end_date=2027-01"
    ))
    .header("x-api-key", key)
    .await
    .assert_ok()
    .assert_json_path("Report_Header.Report_Filters.Begin_Date", "2026-12-01")
    .assert_json_path("Report_Header.Exceptions.0.Code", 3032)
    .assert_json_path("Report_Header.Exceptions.1.Code", 3031);
    app.get(format!(
        "/api/sushi/r51/reports/tr?{scope}&begin_date=2027-01&end_date=2027-01"
    ))
    .header("x-api-key", key)
    .await
    .assert_status(400)
    .assert_json_path("Code", 3020);
    db::table("counter_daily_usage")
        .insert(values! {
            manuscript_id: article.manuscript, journal_id: article.journal, institution_id: institution,
            date: "2026-12-20", access_type: "Controlled", total_investigations: 4_i64, unique_investigations: 3_i64,
            total_requests: 4_i64, unique_requests: 3_i64,
        })
        .await?;
    app.get(format!("/api/sushi/r51/reports/tr_j4?{range}"))
        .header("x-api-key", key)
        .await
        .assert_ok()
        .assert_json_path("Report_Items.0.Attribute_Performance.0.YOP", "2026")
        .assert_json_path(
            "Report_Items.0.Attribute_Performance.0.Performance.Total_Item_Requests.2026-12",
            4,
        );
    let rotated = app.command(&format!("sushi:issue {institution} library")).await;
    let new_key = rotated
        .assert_successful()
        .output()
        .lines()
        .find_map(|line| line.strip_prefix("API_Key: "))
        .unwrap();
    app.get(&listing).header("x-api-key", key).await.assert_status(401);
    app.get(&listing).header("x-api-key", new_key).await.assert_ok();
    app.command(&format!("sushi:revoke {institution} library"))
        .await
        .assert_successful();
    app.get(&listing).header("x-api-key", new_key).await.assert_status(401);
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
