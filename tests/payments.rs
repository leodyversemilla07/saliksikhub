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

fn automatic_billing_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("APP_URL", "https://journals.example.test"),
            ("STRIPE_SECRET", "sk_test_fixture"),
            ("STRIPE_WEBHOOK_SECRET", SECRET),
            ("STRIPE_SUBSCRIPTION_AUTO_RENEW", "true"),
        ])
        .create()
}

#[laravel::test(app = automatic_billing_app)]
async fn opted_in_subscription_renews_once_after_stripe_confirms_payment(app: Application) -> laravel::Result<()> {
    use app::subscriptions::charge_due;

    app.travel_to("2026-12-13T14:00:00Z".parse::<Timestamp>()?);
    let reader = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let journal = journal("automatic-billing").await?;
    let plan = db::table("subscription_types")
        .insert_get_id(
            values! {
                journal_id: journal, name: "Reader access", currency: "USD", cost_minor: 1250,
                duration_months: 1_i64, subscription_type: "individual", self_service: true,
            },
            "id",
        )
        .await?;
    let view = format!("/journals/{journal}/subscriptions");
    let checkout = format!("{view}/{plan}/checkout");
    let stop = format!("/my/subscriptions/{journal}/auto-renewal");
    let purchase = [
        ("amount_minor", "1250"),
        ("currency", "USD"),
        ("duration_months", "1"),
        ("gateway", "stripe"),
        ("save_card", "true"),
    ];

    let intents = "https://api.stripe.com/v1/payment_intents";
    let stripe_intent = |id: &str, status: &str, received: i64| {
        json!({
            "id": id, "amount": 1250, "amount_received": received, "currency": "usd",
            "customer": "cus_reader", "payment_method": "pm_reader", "status": status,
            "setup_future_usage": "off_session",
        })
    };
    let http = client::fake()
        .with(API, |request: &client::Request| {
            let fields: std::collections::HashMap<_, _> = url::form_urlencoded::parse(request.body()).collect();
            assert_eq!(fields["customer_creation"], "always");
            assert_eq!(fields["payment_intent_data[setup_future_usage]"], "off_session");
            json!({
                "id": "cs_test_enrollment", "mode": "payment", "client_reference_id": fields["client_reference_id"],
                "amount_total": 1250, "currency": "usd", "status": "open", "payment_status": "unpaid", "url": CHECKOUT,
            })
        })
        .with(
            &format!("{intents}/pi_test_enrollment"),
            stripe_intent("pi_test_enrollment", "succeeded", 1250),
        )
        .with(intents, stripe_intent("pi_test_renewal", "requires_confirmation", 0))
        .with(
            &format!("{intents}/pi_test_renewal/confirm"),
            client::failed_connection(),
        )
        .with(
            &format!("{intents}/pi_test_renewal"),
            stripe_intent("pi_test_renewal", "succeeded", 1250),
        )
        .prevent_stray_requests();

    app.get(&view)
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("automaticBilling", true);
    app.post(&checkout)
        .acting_as(&reader)
        .header("X-Inertia", "true")
        .form(purchase)
        .await
        .assert_status(409)
        .assert_header("X-Inertia-Location", CHECKOUT);
    app.get(&view)
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("pending.save_card", true);
    let reference: String = db::table("payments").value("transaction_id").await?.unwrap();
    let mut paid = event(&reference, "cs_test_enrollment", "complete", "paid", 1250);
    paid["data"]["object"]["customer"] = json!("cus_reader");
    let now = laravel::now().timestamp().as_second();
    post_event(&app, &paid.to_string(), now).await.assert_no_content();
    post_event(&app, &paid.to_string(), now).await.assert_no_content();
    app.get("/my/subscriptions")
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("terms.0.renewal_journal_id", journal);
    app.delete(&stop).await.assert_redirect_to("/login");
    app.delete(&stop)
        .acting_as(&stranger)
        .await
        .assert_redirect_to("/my/subscriptions");
    app.assert_database_count("subscription_renewal_cards", 1).await;
    db::table("subscriptions")
        .insert(values! {
            subscription_type_id: plan, user_id: stranger.id, status: "active", auto_renew: true,
            date_start: "2026-12-13", date_end: "2027-01-12",
        })
        .await?;
    charge_due().await?;
    http.assert_sent_count(2);

    app.travel_to("2027-01-12T00:00:00Z".parse::<Timestamp>()?);
    let offer = db::table("subscription_types").filter(col("id").eq(plan));
    offer.update(values! { cost_minor: 1300_i64 }).await?;
    charge_due().await?;
    http.assert_sent_count(2);
    offer.update(values! { cost_minor: 1250_i64 }).await?;
    charge_due().await?;
    app.assert_database_count("subscriptions", 2).await;
    app.assert_database_has(
        "payments",
        json!({ "stripe_intent_id": "pi_test_renewal", "status": "pending" }),
    )
    .await;
    app.post(&checkout)
        .acting_as(&reader)
        .form(purchase)
        .await
        .assert_invalid(&["amount_minor"]);
    let renewal = db::table("payments").filter(col("stripe_intent_id").eq("pi_test_renewal"));
    let renewal_key: String = renewal.clone().value("transaction_id").await?.unwrap();
    http.assert_sent(|request| {
        request.url() == intents
            && request.has_header("Idempotency-Key", &format!("{renewal_key}-create"))
            && url::form_urlencoded::parse(request.body()).any(|(key, value)| key == "confirm" && value == "false")
    });
    http.assert_sent(|request| {
        request.url().ends_with("/pi_test_renewal/confirm")
            && request.has_header("Idempotency-Key", &format!("{renewal_key}-confirm"))
            && url::form_urlencoded::parse(request.body()).any(|(key, value)| key == "off_session" && value == "true")
    });

    charge_due().await?;
    charge_due().await?;
    http.assert_sent_count(5);
    let payment: i64 = renewal.value("id").await?.unwrap();
    app.assert_database_has(
        "subscriptions",
        json!({
            "payment_id": payment, "user_id": reader.id, "auto_renew": true,
            "date_start": "2027-01-13", "date_end": "2027-02-12",
        }),
    )
    .await;
    app.assert_database_count("subscriptions", 3).await;
    app.get("/payments")
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("entries.0.status", "completed")
        .equals("entries.0.refund_history", true);
    app.delete(&stop)
        .acting_as(&reader)
        .await
        .assert_redirect_to("/my/subscriptions");
    app.assert_database_has("subscriptions", json!({ "payment_id": payment, "auto_renew": false }))
        .await;
    app.travel_to("2027-02-12T00:00:00Z".parse::<Timestamp>()?);
    charge_due().await?;
    http.assert_sent_count(5);
    Ok(())
}

#[laravel::test(app = automatic_billing_app)]
async fn declined_automatic_renewal_releases_checkout_and_notifies_its_reader(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-01-12T14:00:00Z".parse::<Timestamp>()?);
    let reader = User::factory().create().await?;
    let journal = journal("declined-renewal").await?;
    let plan = db::table("subscription_types")
        .insert_get_id(
            values! {
                journal_id: journal, name: "Reader access", currency: "USD", cost_minor: 1250,
                duration_months: 1_i64, subscription_type: "individual", self_service: true,
            },
            "id",
        )
        .await?;
    let payment = db::table("payments")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: reader.id, payment_type: "subscription_fee", status: "completed",
                stripe_session_id: "cs_test_initial", payment_gateway: "stripe", currency: "USD", amount_minor: 1250,
            },
            "id",
        )
        .await?;
    db::table("subscription_checkouts")
        .insert(values! {
            payment_id: payment, subscription_type_id: plan, duration_months: 1_i64, save_card: true,
        })
        .await?;
    let term = db::table("subscriptions")
        .insert_get_id(
            values! {
                subscription_type_id: plan, user_id: reader.id, payment_id: payment, status: "active", auto_renew: true,
                date_start: "2026-12-13", date_end: "2027-01-12",
            },
            "id",
        )
        .await?;
    db::table("subscription_renewal_cards")
        .insert(values! {
            subscription_id: term, stripe_customer_id: "cus_reader", stripe_payment_method_id: "pm_reader",
        })
        .await?;
    let created = json!({
        "id": "pi_test_declined", "amount": 1250, "amount_received": 0, "currency": "usd", "customer": "cus_reader",
        "payment_method": "pm_reader", "status": "requires_confirmation",
    });
    let mut declined = created.clone();
    declined["status"] = json!("requires_payment_method");
    declined["payment_method"] = json!(null);
    let http = client::fake()
        .with("https://api.stripe.com/v1/payment_intents", created)
        .with(
            "https://api.stripe.com/v1/payment_intents/pi_test_declined/confirm",
            client::response()
                .status(402)
                .json(json!({"error": {"code": "card_declined", "payment_intent": declined}})),
        )
        .prevent_stray_requests();
    app::subscriptions::charge_due().await?;
    app::subscriptions::charge_due().await?;
    http.assert_sent_count(2);
    app.assert_database_has("subscriptions", json!({ "id": term, "auto_renew": false }))
        .await;
    app.assert_database_count("subscriptions", 1).await;
    app.assert_database_has(
        "payments",
        json!({
            "stripe_intent_id": "pi_test_declined", "status": "failed", "checkout_key": null,
        }),
    )
    .await;
    app.assert_database_has(
        "notifications",
        json!({ "type": "subscription_auto_renewal_failed", "notifiable_id": reader.id }),
    )
    .await;
    app.assert_database_count("notifications", 1).await;
    Ok(())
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
            "currency": "usd", "status": status, "payment_status": payment_status,
            "payment_intent": format!("pi_{}", session.strip_prefix("cs_").unwrap()),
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
        journal_id: journal, user_id: author.id, title: "Research article", slug: format!("research-{journal}"), status: "submitted",
        authors: "Example Author", abstract: "An abstract", keywords: "research", submission_date: Timestamp::UNIX_EPOCH,
    }, "id").await
}

#[laravel::test(app = billing_app)]
async fn paid_subscription_terms_are_journal_scoped_and_renew_without_repeating_a_charge(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to("2026-12-13T14:00:00Z".parse::<Timestamp>()?);
    let _disk = laravel::storage::fake("local")?;
    let reader = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;
    let editor = User::factory()
        .state(|user, _| user.role("super_admin"))
        .create()
        .await?;
    let journal = journal("subscriber-journal").await?;
    let other = self::journal("other-journal").await?;
    let store = format!("/journals/{journal}/subscriptions");
    let admin = format!("/admin/journals/{journal}/subscription-plans");
    let plan_fields = [
        ("name", "Reader access"),
        ("subscription_type", "individual"),
        ("price", "12.50"),
        ("currency", "USD"),
        ("duration_months", "1"),
        ("is_active", "1"),
        ("format_online", "1"),
        ("self_service", "1"),
    ];
    let mut library_fields = plan_fields;
    library_fields[1].1 = "institutional";
    app.post(&admin)
        .acting_as(&editor)
        .form(library_fields)
        .await
        .assert_invalid(&["self_service"]);
    app.post(&admin)
        .acting_as(&editor)
        .form(plan_fields)
        .await
        .assert_redirect_to(format!("/admin/journals/{journal}/subscriptions"));
    let plans = db::table("subscription_types").filter(col("journal_id").eq(journal));
    let plan: i64 = plans.clone().value("id").await?.unwrap();
    plans
        .clone()
        .insert(values! {
            journal_id: journal, name: "Staff plan", currency: "USD", cost_minor: 2500,
            duration_months: 3_i64, subscription_type: "individual",
        })
        .await?;
    let action = format!("{store}/{plan}/checkout");
    let approval = [
        ("amount_minor", "1250"),
        ("currency", "USD"),
        ("duration_months", "1"),
        ("access_through", ""),
    ];

    let http = client::fake()
        .with(API, |request: &client::Request| {
            let reference = request.header("Idempotency-Key").unwrap();
            let data: std::collections::HashMap<_, _> = url::form_urlencoded::parse(request.body()).collect();
            let session = format!("cs_test_{}", reference.strip_prefix("SH-").unwrap());
            json!({
                "id": session, "mode": "payment", "client_reference_id": reference,
                "amount_total": data["line_items[0][price_data][unit_amount]"].parse::<i64>().unwrap(),
                "currency": "usd", "status": "open", "payment_status": "unpaid", "url": CHECKOUT,
            })
        })
        .prevent_stray_requests();

    app.get(&store)
        .await
        .assert_inertia()
        .component("JournalSubscriptions")
        .equals("offers.0.id", plan)
        .missing("offers.1")
        .equals("accountState", "guest");
    app.get(format!("/journals/{other}/subscriptions"))
        .await
        .assert_inertia()
        .missing("offers.0");
    app.post(&action).form(approval).await.assert_redirect_to("/login");
    app.post(&action)
        .acting_as(&unverified)
        .form(approval)
        .await
        .assert_redirect_to("/verify-email");
    app.post(format!("/journals/{other}/subscriptions/{plan}/checkout"))
        .acting_as(&reader)
        .form(approval)
        .await
        .assert_status(404);
    app.post(&action)
        .acting_as(&reader)
        .json(json!({
            "amount_minor": 1250, "currency": "USD", "duration_months": 12,
        }))
        .await
        .assert_invalid(&["amount_minor"]);
    http.assert_nothing_sent();

    let pdf = reader_pdf(journal, &reader).await?;
    let foreign_pdf = reader_pdf(other, &reader).await?;
    app.get(&pdf).acting_as(&reader).await.assert_status(404);
    app.post(&action)
        .acting_as(&reader)
        .header("X-Inertia", "true")
        .form(approval)
        .await
        .assert_status(409)
        .assert_header("X-Inertia-Location", CHECKOUT);
    app.get(&store)
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("pending.amount_minor", 1250);
    app.get(&store)
        .acting_as(&stranger)
        .await
        .assert_inertia()
        .equals("pending", serde_json::Value::Null);
    app.get("/my/subscriptions")
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("pending.0.id", journal);
    app.assert_database_count("subscriptions", 0).await;

    let current = db::table("payments").filter(col("status").eq("pending"));
    let (payment, reference, session): (i64, String, String) = current
        .clone()
        .select(["id", "transaction_id", "stripe_session_id"])
        .first()
        .await?
        .unwrap();

    plans
        .clone()
        .filter(col("id").eq(plan))
        .update(values! { cost_minor: 3000_i64, duration_months: 2_i64, format_online: false, is_active: false })
        .await?;
    app.get(&store)
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("pending.duration_months", 1)
        .missing("offers.0");

    let instant = laravel::now().timestamp().as_second();
    let paid = event(&reference, &session, "complete", "paid", 1250).to_string();
    post_event(&app, &paid, instant).await.assert_no_content();
    post_event(&app, &paid, instant).await.assert_no_content();
    app.assert_database_has(
        "subscriptions",
        json!({
            "payment_id": payment, "subscription_type_id": plan, "user_id": reader.id,
            "date_start": "2026-12-13", "date_end": "2027-01-12", "status": "active",
        }),
    )
    .await;
    app.assert_database_count("subscriptions", 1).await;
    app.get(&pdf).acting_as(&reader).await.assert_ok();
    app.get(&pdf).acting_as(&stranger).await.assert_status(404);
    app.get(&foreign_pdf).acting_as(&reader).await.assert_status(404);
    app.get("/my/subscriptions")
        .acting_as(&reader)
        .await
        .assert_inertia()
        .component("ReaderSubscriptions")
        .equals("terms.0.date_end", "2027-01-12")
        .missing("pending.0");

    plans
        .filter(col("id").eq(plan))
        .update(values! { format_online: true, is_active: true })
        .await?;
    app.get(&store)
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("accessThrough", "2027-01-12")
        .equals("offers.0.cost_minor", 3000);
    let renewal = [
        ("amount_minor", "3000"),
        ("currency", "USD"),
        ("duration_months", "2"),
        ("access_through", "2027-01-12"),
    ];
    app.post(&action)
        .acting_as(&reader)
        .json(json!({
            "amount_minor": 3000, "currency": "USD", "duration_months": 2,
        }))
        .await
        .assert_invalid(&["amount_minor"]);
    app.post(&action)
        .acting_as(&reader)
        .header("X-Inertia", "true")
        .form(renewal)
        .await
        .assert_status(409)
        .assert_header("X-Inertia-Location", CHECKOUT);

    let (renewal_id, reference, session): (i64, String, String) = current
        .select(["id", "transaction_id", "stripe_session_id"])
        .first()
        .await?
        .unwrap();
    assert_ne!(renewal_id, payment);
    let paid = event(&reference, &session, "complete", "paid", 3000).to_string();
    post_event(&app, &paid, instant).await.assert_no_content();
    app.assert_database_has(
        "subscriptions",
        json!({
            "payment_id": renewal_id, "date_start": "2027-01-13", "date_end": "2027-03-12", "status": "active",
        }),
    )
    .await;
    app.post(&action)
        .acting_as(&reader)
        .form(renewal)
        .await
        .assert_invalid(&["amount_minor"]);
    http.assert_sent_count(2);

    app.travel_to("2027-01-13T00:00:00Z".parse::<Timestamp>()?);
    app.get(&pdf).acting_as(&reader).await.assert_ok();
    app.travel_to("2027-03-13T00:00:00Z".parse::<Timestamp>()?);
    app.get(&pdf).acting_as(&reader).await.assert_status(404);
    Ok(())
}

async fn reader_pdf(journal: i64, reader: &User) -> laravel::Result<String> {
    let item = manuscript(journal, reader).await?;
    let version = db::table("publications")
        .insert_get_id(
            values! {
                manuscript_id: item, status: "published", version_stage: "published", access_status: "subscription",
            },
            "id",
        )
        .await?;
    let file = format!("test/{item}.pdf");
    laravel::storage::disk("local")?
        .put(&file, "%PDF-1.4\nReader fixture\n%%EOF")
        .await?;
    db::table("manuscripts")
        .filter(col("id").eq(item))
        .update(values! {
            current_publication_id: version, status: "published", final_pdf_path: &file,
        })
        .await?;
    Ok(format!("/publications/{item}/pdf"))
}

#[laravel::test(app = billing_app)]
async fn stripe_refunds_are_scoped_and_only_confirmed_full_refunds_end_paid_access(
    app: Application,
) -> laravel::Result<()> {
    const REFUNDS: &str = "https://api.stripe.com/v1/refunds";
    app.travel_to("2026-12-13T12:00:00Z".parse::<Timestamp>()?);
    let _disk = laravel::storage::fake("local")?;
    let reader = User::factory().create().await?;
    let editor = User::factory().create().await?;
    let journal = journal("refund-journal").await?;
    let other_journal = self::journal("other-refund-journal").await?;
    let other_editor = User::factory().create().await?;
    for (journal, editor) in [(journal, &editor), (other_journal, &other_editor)] {
        db::table("journal_user")
            .insert(values! {
                journal_id: journal, user_id: editor.id, role: "managing_editor", is_active: true,
            })
            .await?;
    }
    let pdf = reader_pdf(journal, &reader).await?;
    let payment = db::table("payments")
        .insert_get_id(
            values! {
                journal_id: journal, user_id: reader.id, payment_type: "subscription_fee", currency: "USD",
                amount_minor: 1250_i64, status: "completed", payment_gateway: "stripe", transaction_id: "SH-terms",
                gateway_transaction_id: "pi_test_terms", stripe_session_id: "cs_test_terms",
            },
            "id",
        )
        .await?;
    let plan = db::table("subscription_types")
        .insert_get_id(
            values! {
                journal_id: journal, name: "Purchased plan", cost_minor: 1250_i64, currency: "USD",
                duration_months: 1_i64, subscription_type: "individual",
            },
            "id",
        )
        .await?;
    db::table("subscription_checkouts")
        .insert(values! {
            payment_id: payment, subscription_type_id: plan, duration_months: 1_i64,
        })
        .await?;
    db::table("subscriptions")
        .insert(values! {
            subscription_type_id: plan, payment_id: payment, user_id: reader.id, status: "active",
            date_start: "2026-12-13", date_end: "2027-01-12",
        })
        .await?;

    let refund_state = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    let validator_key = refund_state.clone();
    let remote_key = refund_state.clone();
    let failed_key = refund_state.clone();
    let failed_request = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    let attempted_key = failed_request.clone();
    let http = client::fake()
        .with(
            &format!("{REFUNDS}/re_test_final"),
            client::sequence()
                .push(move |_request: &client::Request| {
                    refund_object(
                        "re_test_final",
                        "pi_test_terms",
                        950,
                        "succeeded",
                        remote_key.lock().unwrap().as_deref(),
                    )
                })
                .push(move |_request: &client::Request| {
                    refund_object(
                        "re_test_final",
                        "pi_test_terms",
                        950,
                        "succeeded",
                        validator_key.lock().unwrap().as_deref(),
                    )
                })
                .push(move |_request: &client::Request| {
                    refund_object(
                        "re_test_final",
                        "pi_test_terms",
                        950,
                        "failed",
                        failed_key.lock().unwrap().as_deref(),
                    )
                }),
        )
        .with(
            REFUNDS,
            client::sequence()
                .push(move |request: &client::Request| {
                    *attempted_key.lock().unwrap() = request.header("Idempotency-Key").map(str::to_owned);
                    client::failed_connection()
                })
                .push(|request: &client::Request| {
                    refund_object(
                        "re_test_partial",
                        "pi_test_terms",
                        300,
                        "succeeded",
                        request.header("Idempotency-Key"),
                    )
                })
                .push(|request: &client::Request| {
                    refund_object(
                        "re_test_final",
                        "pi_test_terms",
                        950,
                        "pending",
                        request.header("Idempotency-Key"),
                    )
                }),
        )
        .prevent_stray_requests();
    let path = format!("/admin/payments/{payment}/refunds");
    let partial = [
        ("amount", "3.00"),
        ("expected_refunded_minor", "0"),
        ("reason", "requested_by_customer"),
    ];
    app.get(&path).acting_as(&other_editor).await.assert_status(404);
    app.post(&path)
        .acting_as(&reader)
        .form(partial)
        .await
        .assert_status(404);
    app.get(format!("/admin/journals/{journal}/payments"))
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("entries.0.refund_history", true);
    app.get(&path)
        .acting_as(&editor)
        .await
        .assert_header("cache-control", "private, no-store")
        .assert_inertia()
        .component("PaymentRefunds")
        .equals("payment.refunded_minor", 0);
    app.post(&path)
        .acting_as(&editor)
        .json(json!({"amount": "12.51", "expected_refunded_minor": 0}))
        .await
        .assert_invalid(&["amount"]);
    http.assert_nothing_sent();
    app.get(&pdf).acting_as(&reader).await.assert_ok();

    app.post(&path)
        .acting_as(&editor)
        .form(partial)
        .await
        .assert_invalid(&["amount"]);
    let entry = db::table("payment_refunds").filter(col("payment_id").eq(payment));
    let (attempt, key): (i64, String) = entry.clone().select(["id", "request_key"]).first().await?.unwrap();
    assert_eq!(failed_request.lock().unwrap().as_deref(), Some(key.as_str()));
    app.post(&path)
        .acting_as(&editor)
        .form([("resume", attempt.to_string())])
        .await
        .assert_redirect_to(&path);
    for (request, _) in http.recorded() {
        assert!(request.has_header("Idempotency-Key", &key));
        let fields: std::collections::HashMap<_, _> = url::form_urlencoded::parse(request.body()).collect();
        assert_eq!(fields["amount"], "300");
        assert_eq!(fields["metadata[saliksikhub_refund]"], key);
    }
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "completed", "refunded_amount_minor": 300 }),
    )
    .await;
    app.get(&pdf).acting_as(&reader).await.assert_ok();
    app.post(&path)
        .acting_as(&editor)
        .form(partial)
        .await
        .assert_invalid(&["amount"]);

    app.post(&path)
        .acting_as(&editor)
        .form([("amount", "9.50"), ("expected_refunded_minor", "300")])
        .await
        .assert_redirect_to(&path);
    let final_key: String = entry
        .clone()
        .filter(col("stripe_refund_id").eq("re_test_final"))
        .value("request_key")
        .await?
        .unwrap();
    *refund_state.lock().unwrap() = Some(final_key.clone());
    http.assert_sent(|request| request.has_header("Idempotency-Key", &final_key));
    let partial_refund = db::table("payment_refunds").filter(col("stripe_refund_id").eq("re_test_partial"));
    assert!(partial_refund.exists().await?);
    app.get(&pdf).acting_as(&reader).await.assert_ok();
    app.get(&path)
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("refunds.0.status", "pending");
    let event = refund_event("refund.updated", "re_test_final", "pi_test_terms");
    let now = laravel::now().timestamp().as_second();
    app.post(WEBHOOK)
        .json(serde_json::from_str::<serde_json::Value>(&event)?)
        .await
        .assert_status(400);
    post_event(&app, &event, now).await.assert_no_content();
    post_event(&app, &event, now).await.assert_no_content();
    app.assert_database_count("payment_refunds", 2).await;
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "refunded", "refunded_amount_minor": 1250 }),
    )
    .await;
    app.get(&pdf).acting_as(&reader).await.assert_status(404);
    app.get("/my/subscriptions")
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("terms.0.status", "refunded");

    post_event(
        &app,
        &refund_event("refund.failed", "re_test_final", "pi_test_terms"),
        now,
    )
    .await
    .assert_no_content();
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "completed", "refunded_amount_minor": 300 }),
    )
    .await;
    app.get(&pdf).acting_as(&reader).await.assert_ok();
    Ok(())
}

#[laravel::test(app = billing_app)]
async fn stripe_dashboard_refunds_reconcile_manuscript_payments(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let journal = journal("dashboard-refund").await?;
    let manuscript = manuscript(journal, &author).await?;
    let key = format!("manuscript:{manuscript}:submission_fee");
    let payment = db::table("payments").insert_get_id(values! {
        journal_id: journal, user_id: author.id, manuscript_id: manuscript, payment_type: "submission_fee", currency: "USD",
        amount_minor: 1250_i64, status: "completed", payment_gateway: "stripe", transaction_id: "SH-previous",
        gateway_transaction_id: "pi_test_dashboard", stripe_session_id: "cs_test_dashboard", checkout_key: key,
    }, "id").await?;
    let http = client::fake()
        .with(
            "https://api.stripe.com/v1/refunds/re_test_dashboard",
            refund_object("re_test_dashboard", "pi_test_dashboard", 1250, "succeeded", None),
        )
        .prevent_stray_requests();
    let now = laravel::now().timestamp().as_second();
    post_event(
        &app,
        &refund_event("refund.created", "re_test_dashboard", "pi_test_dashboard"),
        now,
    )
    .await
    .assert_no_content();
    http.assert_sent_count(1);
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "refunded", "checkout_key": null }),
    )
    .await;
    Ok(())
}

fn refund_event(kind: &str, id: &str, intent: &str) -> String {
    json!({ "type": kind, "data": { "object": { "id": id, "payment_intent": intent } } }).to_string()
}

fn refund_object(id: &str, intent: &str, amount: i64, status: &str, key: Option<&str>) -> serde_json::Value {
    json!({
        "id": id, "payment_intent": intent, "currency": "usd", "status": status,
        "amount": amount, "reason": "requested_by_customer", "metadata": { "saliksikhub_refund": key },
    })
}

#[laravel::test(app = billing_app)]
async fn old_unconfirmed_refunds_are_checked_without_sending_a_new_refund(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-12-14T12:00:00Z".parse::<Timestamp>()?);
    let operator = User::factory()
        .state(|user, _| user.role("super_admin"))
        .create()
        .await?;
    let payment = db::table("payments")
        .insert_get_id(
            values! {
                payment_type: "submission_fee", currency: "USD", amount_minor: 1250_i64, status: "completed",
                payment_gateway: "stripe", gateway_transaction_id: "pi_test_lost", stripe_session_id: "cs_test_lost",
            },
            "id",
        )
        .await?;
    let attempt = db::table("payment_refunds")
        .insert_get_id(
            values! {
                payment_id: payment, amount_minor: 1250_i64, status: "requesting", request_key: "SH-REFUND-lost",
                created_at: "2026-12-13T11:00:00+00:00".parse::<Timestamp>()?,
            },
            "id",
        )
        .await?;
    let http = client::fake()
        .with(
            "https://api.stripe.com/v1/payment_intents/pi_test_lost",
            json!({
                "id": "pi_test_lost", "amount": 1250, "currency": "usd"
            }),
        )
        .with(
            "https://api.stripe.com/v1/refunds?payment_intent=pi_test_lost&limit=100",
            json!({
                "data": [], "has_more": false,
            }),
        )
        .prevent_stray_requests();
    let path = format!("/admin/payments/{payment}/refunds");
    app.post(&path)
        .acting_as(&operator)
        .form([("resume", attempt.to_string())])
        .await
        .assert_redirect_to(&path);
    http.assert_sent_count(2);
    http.assert_not_sent(|request| request.method() == Method::POST);
    app.assert_database_has("payment_refunds", json!({ "id": attempt, "status": "not_found" }))
        .await;
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "completed", "refunded_amount_minor": null }),
    )
    .await;
    Ok(())
}

const PAYPAL: &str = "https://api-m.sandbox.paypal.com";
const PAYPAL_APPROVAL: &str = "https://www.sandbox.paypal.com/checkoutnow?token=ORDERTEST";

fn paypal_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("APP_URL", "https://journals.example.test"),
            ("STRIPE_SECRET", "sk_test_fixture"),
            ("STRIPE_WEBHOOK_SECRET", SECRET),
            ("PAYPAL_CLIENT_ID", "paypal-client-fixture"),
            ("PAYPAL_SECRET", "paypal-secret-fixture"),
            ("PAYPAL_WEBHOOK_ID", "PAYPALFIXTUREWEBHOOK"),
            ("PAYPAL_MODE", "sandbox"),
            ("SUBMISSION_FEE_MINOR", "1250"),
        ])
        .create()
}

#[laravel::test(app = paypal_app)]
async fn paypal_capture_and_refund_require_provider_confirmation(app: Application) -> laravel::Result<()> {
    let _disk = laravel::storage::fake("local")?;
    let reader = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let editor = User::factory()
        .state(|user, _| user.role("super_admin"))
        .create()
        .await?;
    let journal = journal("paypal-reader").await?;
    let plan = db::table("subscription_types").insert_get_id(values! {
        journal_id: journal, name: "Online reader", currency: "USD", cost_minor: 1250_i64, duration_months: 1_i64,
        subscription_type: "individual", self_service: true, format_online: true, is_active: true,
    }, "id").await?;
    let pdf = reader_pdf(journal, &reader).await?;
    let store = format!("/journals/{journal}/subscriptions");
    let action = format!("{store}/{plan}/checkout");
    let review = [
        ("amount_minor", "1250"),
        ("currency", "USD"),
        ("duration_months", "1"),
        ("gateway", "paypal"),
    ];

    let reference = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let create_reference = reference.clone();
    let approval_reference = reference.clone();
    let pending_reference = reference.clone();
    let refund_reference = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let requested_refund = refund_reference.clone();
    let verified_refund = refund_reference.clone();
    let http = client::fake()
        .with(
            &format!("{PAYPAL}/v1/oauth2/token"),
            json!({ "access_token": "paypal-test-access" }),
        )
        .with(
            &format!("{PAYPAL}/v1/notifications/verify-webhook-signature"),
            client::sequence()
                .push(json!({"verification_status": "FAILURE"}))
                .push(json!({"verification_status": "SUCCESS"}))
                .push(json!({"verification_status": "SUCCESS"})),
        )
        .with(
            &format!("{PAYPAL}/v2/checkout/orders/ORDERTEST/capture"),
            json!({"id": "ORDERTEST"}),
        )
        .with(
            &format!("{PAYPAL}/v2/checkout/orders/ORDERTEST"),
            client::sequence()
                .push(move |_: &client::Request| paypal_order(&approval_reference.lock().unwrap(), "APPROVED", None))
                .push(move |_: &client::Request| {
                    paypal_order(&pending_reference.lock().unwrap(), "COMPLETED", Some("PENDING"))
                }),
        )
        .with(
            &format!("{PAYPAL}/v2/checkout/orders"),
            move |request: &client::Request| {
                let data = request.data();
                let charge = &data["purchase_units"][0];
                assert_eq!(charge["amount"]["value"], "12.50");
                assert_eq!(charge["amount"]["currency_code"], "USD");
                assert_eq!(data["intent"], "CAPTURE");
                let reference = charge["custom_id"].as_str().unwrap();
                assert!(request.has_header("PayPal-Request-Id", reference));
                *create_reference.lock().unwrap() = reference.to_owned();
                json!({ "id": "ORDERTEST", "status": "PAYER_ACTION_REQUIRED", "links": [
                { "rel": "payer-action", "href": PAYPAL_APPROVAL },
            ] })
            },
        )
        .with(
            &format!("{PAYPAL}/v2/payments/captures/CAPTURETEST/refund"),
            move |request: &client::Request| {
                let data = request.data();
                assert_eq!(data["amount"]["value"], "12.50");
                let key = data["custom_id"].as_str().unwrap();
                assert!(request.has_header("PayPal-Request-Id", key));
                *requested_refund.lock().unwrap() = key.to_owned();
                paypal_refund("PENDING", key)
            },
        )
        .with(
            &format!("{PAYPAL}/v2/payments/refunds/REFUNDTEST"),
            move |_: &client::Request| paypal_refund("COMPLETED", &verified_refund.lock().unwrap()),
        )
        .with(
            &format!("{PAYPAL}/v2/payments/captures/CAPTURETEST"),
            json!({
                "id": "CAPTURETEST", "status": "COMPLETED", "amount": {"currency_code": "USD", "value": "12.50"},
            }),
        )
        .prevent_stray_requests();

    app.get(&store)
        .await
        .assert_inertia()
        .equals("gateways", json!(["stripe", "paypal"]));
    app.post(&action)
        .acting_as(&reader)
        .header("X-Inertia", "true")
        .form(review)
        .await
        .assert_status(409)
        .assert_header("X-Inertia-Location", PAYPAL_APPROVAL);
    let mut wrong_provider = review;
    wrong_provider[3].1 = "stripe";
    app.post(&action)
        .acting_as(&reader)
        .form(wrong_provider)
        .await
        .assert_invalid(&["gateway"]);
    let payment: i64 = db::table("payments")
        .filter(col("paypal_order_id").eq("ORDERTEST"))
        .value("id")
        .await?
        .unwrap();
    let path = format!("/payments/paypal/{payment}/return?token=ORDERTEST");
    app.get(&path).acting_as(&stranger).await.assert_status(404);
    app.get(format!("/payments/paypal/{payment}/return?token=WRONGORDER"))
        .acting_as(&reader)
        .await
        .assert_status(404);
    app.get(&path)
        .acting_as(&reader)
        .await
        .assert_redirect_to(format!("/payments?checkout=returned&payment={payment}"));
    let reference = reference.lock().unwrap().clone();
    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url().ends_with("/ORDERTEST/capture")
            && request.has_header("PayPal-Request-Id", &format!("{reference}-CAP"))
    });
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "pending", "gateway_transaction_id": "CAPTURETEST" }),
    )
    .await;
    app.assert_database_count("subscriptions", 0).await;

    let completed = json!({"event_type": "PAYMENT.CAPTURE.COMPLETED", "resource": {
        "id": "CAPTURETEST", "supplementary_data": { "related_ids": { "order_id": "ORDERTEST" } }
    }});
    app.post("/api/webhooks/paypal")
        .json(completed.clone())
        .await
        .assert_status(400);
    paypal_event(&app, completed.clone()).await.assert_status(400);
    app.get(&pdf).acting_as(&reader).await.assert_status(404);
    paypal_event(&app, completed).await.assert_no_content();
    app.get(&pdf).acting_as(&reader).await.assert_ok();
    app.assert_database_count("subscriptions", 1).await;
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "completed", "payment_gateway": "paypal" }),
    )
    .await;

    let refund = format!("/admin/payments/{payment}/refunds");
    app.get(&refund)
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("payment.provider", "PayPal");
    app.post(&refund)
        .acting_as(&editor)
        .form([("amount", "12.50"), ("expected_refunded_minor", "0")])
        .await
        .assert_redirect_to(&refund);
    app.assert_database_has(
        "payment_refunds",
        json!({
            "payment_id": payment, "paypal_refund_id": "REFUNDTEST", "status": "pending",
        }),
    )
    .await;
    app.get(&pdf).acting_as(&reader).await.assert_ok();
    paypal_event(
        &app,
        json!({"event_type": "PAYMENT.CAPTURE.REFUNDED", "resource": {"id": "REFUNDTEST"}}),
    )
    .await
    .assert_no_content();
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "refunded", "refunded_amount_minor": 1250 }),
    )
    .await;
    app.get(&pdf).acting_as(&reader).await.assert_status(404);
    app.get("/my/subscriptions")
        .acting_as(&reader)
        .await
        .assert_inertia()
        .equals("terms.0.status", "refunded");
    Ok(())
}

#[laravel::test(app = paypal_app)]
async fn paypal_manuscript_checkout_can_be_cancelled_before_capture(app: Application) -> laravel::Result<()> {
    let journal = journal("paypal-author").await?;
    let author = User::factory().state(|user, _| user.role("author")).create().await?;
    let manuscript = manuscript(journal, &author).await?;
    let session = json!({ "selected_journal_id": journal });
    let path = format!("/author/manuscripts/{manuscript}/payments/submission_fee");
    let http = client::fake()
        .with(
            &format!("{PAYPAL}/v1/oauth2/token"),
            json!({"access_token": "paypal-test-access"}),
        )
        .with(
            &format!("{PAYPAL}/v2/checkout/orders"),
            json!({
                "id": "ORDERTEST", "status": "CREATED", "links": [{"rel": "approve", "href": PAYPAL_APPROVAL}]
            }),
        )
        .prevent_stray_requests();
    app.post(&path)
        .acting_as(&author)
        .with_session(session)
        .header("X-Inertia", "true")
        .form([("amount_minor", "1250"), ("currency", "USD"), ("gateway", "paypal")])
        .await
        .assert_status(409)
        .assert_header("X-Inertia-Location", PAYPAL_APPROVAL);
    let (payment, reference): (i64, String) = db::table("payments")
        .filter(col("paypal_order_id").eq("ORDERTEST"))
        .select(["id", "transaction_id"])
        .first()
        .await?
        .unwrap();
    app.get(format!("/payments/paypal/{payment}/cancel?reference=incorrect"))
        .acting_as(&author)
        .await
        .assert_status(404);
    app.get(format!("/payments/paypal/{payment}/cancel?reference={reference}"))
        .acting_as(&author)
        .await
        .assert_redirect_to("/payments?checkout=cancelled");
    app.get(format!("/payments/paypal/{payment}/return?token=ORDERTEST"))
        .acting_as(&author)
        .await
        .assert_redirect_to(format!("/payments?checkout=returned&payment={payment}"));
    app.assert_database_has(
        "payments",
        json!({ "id": payment, "status": "cancelled", "checkout_key": null }),
    )
    .await;
    http.assert_sent_count(2);
    Ok(())
}

fn paypal_order(reference: &str, status: &str, capture: Option<&str>) -> serde_json::Value {
    json!({
        "id": "ORDERTEST", "status": status,
        "purchase_units": [{
            "custom_id": reference, "amount": {"currency_code": "USD", "value": "12.50"},
            "payments": capture.map(|status| json!({"captures": [{
                "id": "CAPTURETEST", "status": status, "amount": {"currency_code": "USD", "value": "12.50"},
            }]})),
        }],
    })
}

fn paypal_refund(status: &str, key: &str) -> serde_json::Value {
    json!({
        "id": "REFUNDTEST", "status": status, "custom_id": key, "amount": {"currency_code": "USD", "value": "12.50"},
        "links": [{"rel": "up", "href": format!("{PAYPAL}/v2/payments/captures/CAPTURETEST")}],
    })
}

async fn paypal_event(app: &Application, event: serde_json::Value) -> laravel::testing::TestResponse {
    app.post("/api/webhooks/paypal")
        .header("PayPal-Auth-Algo", "SHA256withRSA")
        .header(
            "PayPal-Cert-Url",
            "https://api.sandbox.paypal.com/v1/notifications/certs/CERT-FIXTURE",
        )
        .header("PayPal-Transmission-Id", "fixture-id")
        .header("PayPal-Transmission-Sig", "fixture-signature")
        .header("PayPal-Transmission-Time", "2026-12-13T12:00:00Z")
        .json(event)
        .await
}
