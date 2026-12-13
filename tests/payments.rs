use app::models::User;
use hmac::{Hmac, KeyInit, Mac};
use laravel::db::{self, col, values};
use laravel::http::{Method, client};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use sha2::Sha256;

const API: &str = "https://api.stripe.com/v1/checkout/sessions";
const WEBHOOK: &str = "/api/webhooks/stripe";
const SECRET: &str = "whsec_checkout_fixture";
const CHECKOUT: &str = "https://checkout.stripe.com/c/pay/cs_test_payment";

fn billing_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("APP_URL", "https://journals.example.test"),
            ("STRIPE_SECRET", "sk_test_fixture"),
            ("STRIPE_WEBHOOK_SECRET", SECRET),
            ("SUBMISSION_FEE_MINOR", "1250"),
            ("PUBLICATION_FEE_MINOR", "4000"),
            ("MANUSCRIPT_FEE_CURRENCY", "USD"),
        ])
        .create()
}

#[laravel::test(app = billing_app)]
async fn an_author_pays_only_their_own_manuscript_and_retries_the_same_checkout(
    app: Application,
) -> laravel::Result<()> {
    let author = User::factory().state(|user, _| user.role("author")).create().await?;
    let other = User::factory().state(|user, _| user.role("author")).create().await?;
    let journal = journal("maritime").await?;
    let manuscript = manuscript(journal, &author).await?;
    let state = json!({ "selected_journal_id": journal });
    let path = format!("/author/manuscripts/{manuscript}");
    let action = format!("{path}/payments/submission_fee");
    let confirmation = [("amount_minor", "1250"), ("currency", "USD")];

    let http = client::fake()
        .with(
            API,
            client::sequence()
                .push(client::failed_connection())
                .push(|request: &client::Request| {
                    let reference = request.header("Idempotency-Key").unwrap();
                    json!({
                        "id": "cs_test_payment", "mode": "payment", "client_reference_id": reference,
                        "amount_total": 1250, "currency": "usd", "status": "open",
                        "payment_status": "unpaid", "payment_intent": null, "url": CHECKOUT,
                    })
                }),
        )
        .prevent_stray_requests();

    app.get(&path)
        .acting_as(&author)
        .with_session(state.clone())
        .await
        .assert_inertia()
        .equals("fees.0.amount_minor", 1250)
        .missing("fees.1");
    app.post(&action).form(confirmation).await.assert_redirect_to("/login");
    app.post(&action)
        .acting_as(&other)
        .with_session(state.clone())
        .form(confirmation)
        .await
        .assert_status(404);
    app.post(format!("{path}/payments/publication_charge"))
        .acting_as(&author)
        .with_session(state.clone())
        .form([("amount_minor", "4000"), ("currency", "USD")])
        .await
        .assert_status(404);
    app.post(&action)
        .acting_as(&author)
        .with_session(state.clone())
        .json(json!({"amount_minor": 1251, "currency": "USD"}))
        .await
        .assert_invalid(&["amount_minor"]);
    http.assert_nothing_sent();

    app.post(&action)
        .acting_as(&author)
        .with_session(state.clone())
        .form(confirmation)
        .await
        .assert_status(502);
    let payment = db::table("payments").filter(col("manuscript_id").eq(manuscript));
    let (id, reference): (i64, String) = payment.clone().select(["id", "transaction_id"]).first().await?.unwrap();
    app.post(&action)
        .acting_as(&author)
        .with_session(state.clone())
        .header("X-Inertia", "true")
        .form(confirmation)
        .await
        .assert_status(409)
        .assert_header("X-Inertia-Location", CHECKOUT);
    http.assert_sent_count(2);
    for (request, _) in http.recorded() {
        assert_eq!(request.method(), Method::POST);
        assert!(request.has_header("Idempotency-Key", &reference));
        assert!(request.has_header("Authorization", "Bearer sk_test_fixture"));
        let data: std::collections::HashMap<_, _> = url::form_urlencoded::parse(request.body()).collect();
        assert_eq!(data["client_reference_id"], reference);
        assert_eq!(data["line_items[0][price_data][unit_amount]"], "1250");
    }
    app.assert_database_count("payments", 1).await;
    app.get("/payments?checkout=returned")
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("entries.0.status", "pending");
    app.get("/payments")
        .acting_as(&other)
        .await
        .assert_inertia()
        .missing("entries.0");
    app.get(format!("/admin/journals/{journal}/payments"))
        .acting_as(&author)
        .await
        .assert_status(404);
    let editor = User::factory().create().await?;
    db::table("journal_user")
        .insert(values! {
            journal_id: journal, user_id: editor.id, role: "managing_editor", is_active: true,
        })
        .await?;
    let unrelated = self::journal("terrestrial").await?;
    app.get(format!("/admin/journals/{journal}/payments"))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("entries.0.id", id);
    app.get(format!("/admin/journals/{unrelated}/payments"))
        .acting_as(&editor)
        .await
        .assert_status(404);

    let now = laravel::now().timestamp().as_second();
    let paid = event(&reference, "cs_test_payment", "complete", "paid", 1250);
    app.post(WEBHOOK).json(paid.clone()).await.assert_status(400);
    let payload = paid.to_string();
    post_event(&app, &payload, now - 301).await.assert_status(400);
    let mismatched = event(&reference, "cs_test_payment", "complete", "paid", 1249).to_string();
    post_event(&app, &mismatched, now).await.assert_no_content();
    let wrong_session = event(&reference, "cs_test_other", "complete", "paid", 1250).to_string();
    post_event(&app, &wrong_session, now).await.assert_no_content();
    app.assert_database_has("payments", json!({"id": id, "status": "pending"}))
        .await;

    post_event(&app, &payload, now).await.assert_no_content();
    post_event(&app, &payload, now).await.assert_no_content();
    app.assert_database_has("payments", json!({
        "id": id, "status": "completed", "gateway_transaction_id": "pi_test_payment", "stripe_session_id": "cs_test_payment"
    })).await;
    app.post(&action)
        .acting_as(&author)
        .with_session(state)
        .form(confirmation)
        .await
        .assert_redirect_to("/payments");
    http.assert_sent_count(2);
    app.get("/payments")
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("entries.0.status", "completed");
    Ok(())
}

#[laravel::test(app = billing_app)]
async fn stripe_expiry_releases_the_fee_for_a_replacement_payment(app: Application) -> laravel::Result<()> {
    let author = User::factory().state(|user, _| user.role("author")).create().await?;
    let journal = journal("expiry").await?;
    let manuscript = manuscript(journal, &author).await?;
    let now = laravel::now().timestamp();
    let payment = db::table("payments").insert_get_id(values! {
        journal_id: journal, user_id: author.id, manuscript_id: manuscript, payment_type: "submission_fee",
        status: "pending", payment_gateway: "stripe", transaction_id: "SH-expiring", amount_minor: 1250, currency: "USD",
        checkout_key: format!("manuscript:{manuscript}:submission_fee"), stripe_session_id: "cs_test_expiring",
        expires_at: now, description: "Submission fee",
    }, "id").await?;
    let expired = event("SH-expiring", "cs_test_expiring", "expired", "unpaid", 1250).to_string();
    post_event(&app, &expired, now.as_second()).await.assert_no_content();
    post_event(&app, &expired, now.as_second()).await.assert_no_content();
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "cancelled", "checkout_key": null }),
    )
    .await;

    let http = client::fake()
        .with(API, |request: &client::Request| {
            let reference = request.header("Idempotency-Key").unwrap();
            assert_ne!(reference, "SH-expiring");
            json!({
                "id": "cs_test_replacement", "mode": "payment", "client_reference_id": reference,
                "amount_total": 1250, "currency": "usd", "status": "open", "payment_status": "unpaid", "url": CHECKOUT,
            })
        })
        .prevent_stray_requests();
    app.post(format!("/author/manuscripts/{manuscript}/payments/submission_fee"))
        .acting_as(&author)
        .with_session(json!({ "selected_journal_id": journal }))
        .header("X-Inertia", "true")
        .form([("amount_minor", "1250"), ("currency", "USD")])
        .await
        .assert_status(409)
        .assert_header("X-Inertia-Location", CHECKOUT);
    http.assert_sent_count(1);
    app.assert_database_count("payments", 2).await;
    drop(http);

    let (replacement, reference): (i64, String) = db::table("payments")
        .filter(col("stripe_session_id").eq("cs_test_replacement"))
        .select(["id", "transaction_id"])
        .first()
        .await?
        .unwrap();
    let status_url = format!("{API}/cs_test_replacement");
    let http = client::fake()
        .with(
            &status_url,
            json!({
                "id": "cs_test_replacement", "mode": "payment", "client_reference_id": reference,
                "amount_total": 1250, "currency": "usd", "status": "complete", "payment_status": "paid",
                "payment_intent": "pi_test_replacement",
            }),
        )
        .prevent_stray_requests();
    let return_path = format!("/payments?checkout=returned&payment={replacement}");
    let stranger = User::factory().create().await?;
    app.get(&return_path)
        .acting_as(&stranger)
        .await
        .assert_inertia()
        .missing("entries.0");
    http.assert_nothing_sent();
    app.get(&return_path)
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("entries.0.status", "completed");
    http.assert_sent(|request| request.method() == Method::GET && request.url() == status_url);
    Ok(())
}

fn event(reference: &str, session: &str, status: &str, payment_status: &str, amount: i64) -> serde_json::Value {
    json!({
        "type": if status == "expired" { "checkout.session.expired" } else { "checkout.session.completed" },
        "data": { "object": {
            "id": session, "mode": "payment", "client_reference_id": reference, "amount_total": amount,
            "currency": "usd", "status": status, "payment_status": payment_status, "payment_intent": "pi_test_payment",
        } }
    })
}

async fn post_event(app: &Application, payload: &str, timestamp: i64) -> laravel::testing::TestResponse {
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(format!("{timestamp}.{payload}").as_bytes());
    let digest = hex::encode(mac.finalize().into_bytes());
    app.post(WEBHOOK)
        .header("Content-Type", "application/json")
        .header("Stripe-Signature", format!("t={timestamp},v1={digest}"))
        .body(payload.to_owned())
        .await
}

async fn journal(slug: &str) -> laravel::Result<i64> {
    let institution = db::table("institutions")
        .insert_get_id(values! { name: slug, slug: slug }, "id")
        .await?;
    db::table("journals")
        .insert_get_id(values! { name: slug, slug: slug, institution_id: institution }, "id")
        .await
}

async fn manuscript(journal: i64, author: &User) -> laravel::Result<i64> {
    db::table("manuscripts").insert_get_id(values! {
        journal_id: journal, user_id: author.id, title: "Research article", slug: "research", status: "submitted",
        authors: "Example Author", abstract: "An abstract", keywords: "research", submission_date: Timestamp::UNIX_EPOCH,
    }, "id").await
}
