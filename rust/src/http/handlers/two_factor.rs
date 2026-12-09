use hmac::{Hmac, KeyInit, Mac};
use laravel::auth::Auth;
use laravel::crypt;
use laravel::db::{self, col, values};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use subtle::ConstantTimeEq;

use super::session;
use crate::models::User;

const SETTINGS: &str = "/user/two-factor-authentication";
const CHALLENGE: &str = "/two-factor-challenge";
const PENDING_LOGIN: &str = "two_factor_login";
const PENDING_SETUP: &str = "two_factor_setup";
const NEW_RECOVERY_CODES: &str = "two_factor_new_recovery_codes";
const BASE32: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

#[derive(Serialize, Deserialize)]
struct Pending {
    user_id: u64,
    password_fingerprint: [u8; 20],
    expires_at: i64,
}

impl Pending {
    fn new(user: &User) -> Self {
        Self {
            user_id: user.id,
            password_fingerprint: fingerprint(user),
            expires_at: now_seconds() + 300,
        }
    }

    fn matches(&self, user: &User) -> bool {
        self.user_id == user.id && self.expires_at > now_seconds() && self.password_fingerprint == fingerprint(user)
    }
}

#[derive(Serialize, Deserialize)]
struct PendingLogin {
    account: Pending,
    remember: bool,
}

#[derive(Serialize, Deserialize)]
struct PendingSetup {
    account: Pending,
    secret: String,
}

#[derive(db::FromRow)]
struct Factor {
    secret: String,
    recovery_codes: String,
    last_used_step: i64,
}

#[laravel::input]
#[validate(anyone)]
pub struct Challenge {
    #[validate(required, max_length(64))]
    code: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Start {
    #[validate(required, current_password)]
    current_password: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Change {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, max_length(64))]
    code: String,
}

pub(super) async fn begin_login(user: &User, session: &Session, remember: bool) -> laravel::Result<Option<Redirect>> {
    if !factor_row(user.id).exists().await? {
        return Ok(None);
    }
    session.regenerate()?;
    session.put(
        PENDING_LOGIN,
        PendingLogin {
            account: Pending::new(user),
            remember,
        },
    );
    Ok(Some(Redirect::to(CHALLENGE)))
}

pub async fn challenge(session: Session) -> laravel::Result<Response> {
    if pending_login(&session).is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(private(inertia::render("TwoFactorChallenge", props! {})))
}

pub async fn verify(auth: Auth<User>, session: Session, Valid(input): Valid<Challenge>) -> laravel::Result<Redirect> {
    let Some(pending) = pending_login(&session) else {
        return Ok(Redirect::to("/login"));
    };
    let Some(user) = User::query().find(pending.account.user_id).await? else {
        session.forget(PENDING_LOGIN);
        return Ok(Redirect::to("/login"));
    };
    if !pending.account.matches(&user) {
        session.forget(PENDING_LOGIN);
        return Ok(Redirect::to("/login"));
    }
    limit_codes(user.id).await?;
    if !consume_code(user.id, input.code.trim()).await? {
        laravel::validation::invalid!(code => "Enter a valid unused authenticator or recovery code.");
    }
    session.forget(PENDING_LOGIN);
    auth.login(&user).remember(pending.remember).await?;
    Ok(Redirect::intended(session::dashboard, ()))
}

pub(super) fn forget_login(session: &Session) {
    session.forget(PENDING_LOGIN);
}

pub async fn settings(user: Authenticated<User>, session: Session) -> laravel::Result<Response> {
    let enabled = factor_row(user.id).exists().await?;
    let setup = if enabled {
        None
    } else {
        read_setup(&session, &user)?.map(|setup| setup.secret)
    };
    let recovery_codes = session
        .pull::<String>(NEW_RECOVERY_CODES)
        .map(|encrypted| crypt::decrypt::<Vec<String>>(&encrypted))
        .transpose()?;
    Ok(private(inertia::render(
        "TwoFactorSettings",
        props! { enabled => enabled, secret => setup, recoveryCodes => recovery_codes },
    )))
}

pub async fn start(user: Authenticated<User>, session: Session, Valid(_): Valid<Start>) -> laravel::Result<Redirect> {
    if !factor_row(user.id).exists().await? {
        let secret = std::iter::repeat_with(|| laravel::str::random(48).into_bytes())
            .flatten()
            .filter(|byte| BASE32.contains(byte))
            .take(32)
            .map(char::from)
            .collect();
        session.put(
            PENDING_SETUP,
            crypt::encrypt(PendingSetup {
                account: Pending::new(&user),
                secret,
            })?,
        );
    }
    Ok(Redirect::to(SETTINGS))
}

pub async fn confirm(
    auth: Auth<User>,
    user: Authenticated<User>,
    session: Session,
    Valid(input): Valid<Change>,
) -> laravel::Result<Redirect> {
    let Some(setup) = read_setup(&session, &user)? else {
        return Ok(Redirect::to(SETTINGS).with("status", "Start setup again to get a fresh setup key."));
    };
    limit_codes(user.id).await?;
    let Some(step) = matching_step(&setup.secret, input.code.trim(), now_seconds()) else {
        laravel::validation::invalid!(code => "Enter the six-digit code from your authenticator.");
    };
    let codes = new_recovery_codes();
    let secret = crypt::encrypt_string(&setup.secret)?;
    let recovery_codes = crypt::encrypt(&codes)?;
    let created = db::transaction(async |_| {
        let created = db::table("user_two_factor")
            .insert_or_ignore(values! {
                user_id: user.id, secret: secret, recovery_codes: &recovery_codes, last_used_step: step,
                confirmed_at: laravel::now().timestamp(),
            })
            .await?;
        if created > 0 {
            auth.update_password(&input.current_password).await?;
        }
        Ok(created > 0)
    })
    .await?;
    session.forget(PENDING_SETUP);
    if created {
        session.put(NEW_RECOVERY_CODES, recovery_codes);
    }
    Ok(Redirect::to(SETTINGS))
}

pub async fn disable(
    auth: Auth<User>,
    user: Authenticated<User>,
    session: Session,
    Valid(input): Valid<Change>,
) -> laravel::Result<Redirect> {
    limit_codes(user.id).await?;
    db::transaction(async |_| {
        if !consume_code(user.id, input.code.trim()).await? {
            laravel::validation::invalid!(code => "Enter a valid unused authenticator or recovery code.");
        }
        factor_row(user.id).delete().await?;
        auth.update_password(&input.current_password).await
    })
    .await?;
    session.forget(NEW_RECOVERY_CODES);
    Ok(Redirect::to(SETTINGS).with("status", "Two-factor authentication disabled."))
}

pub async fn regenerate(
    user: Authenticated<User>,
    session: Session,
    Valid(input): Valid<Change>,
) -> laravel::Result<Redirect> {
    limit_codes(user.id).await?;
    let recovery_codes = crypt::encrypt(new_recovery_codes())?;
    db::transaction(async |_| {
        if !consume_code(user.id, input.code.trim()).await? {
            laravel::validation::invalid!(code => "Enter a valid unused authenticator or recovery code.");
        }
        factor_row(user.id)
            .update(values! { recovery_codes: &recovery_codes })
            .await?;
        Ok(())
    })
    .await?;
    session.put(NEW_RECOVERY_CODES, recovery_codes);
    Ok(Redirect::to(SETTINGS))
}

async fn consume_code(user_id: u64, code: &str) -> laravel::Result<bool> {
    let Some(factor) = factor_row(user_id).first::<Factor>().await? else {
        return Ok(false);
    };
    let secret = crypt::decrypt_string(&factor.secret)?;
    if let Some(step) = matching_step(&secret, code, now_seconds()) {
        if step <= factor.last_used_step {
            return Ok(false);
        }
        return Ok(factor_row(user_id)
            .filter(col("secret").eq(&factor.secret) & col("last_used_step").lt(step))
            .update(values! { last_used_step: step })
            .await?
            == 1);
    }

    let mut recovery_codes: Vec<String> = crypt::decrypt(&factor.recovery_codes)?;
    let Some(index) = recovery_codes
        .iter()
        .position(|saved| bool::from(saved.as_bytes().ct_eq(code.as_bytes())))
    else {
        return Ok(false);
    };
    recovery_codes.swap_remove(index);
    let updated = crypt::encrypt(recovery_codes)?;
    Ok(factor_row(user_id)
        .filter(col("secret").eq(&factor.secret) & col("recovery_codes").eq(&factor.recovery_codes))
        .update(values! { recovery_codes: updated })
        .await?
        == 1)
}

fn factor_row(user_id: u64) -> db::Builder {
    db::table("user_two_factor").filter(col("user_id").eq(user_id))
}

fn pending_login(session: &Session) -> Option<PendingLogin> {
    session
        .get::<PendingLogin>(PENDING_LOGIN)
        .filter(|pending| pending.account.expires_at > now_seconds())
}

fn read_setup(session: &Session, user: &User) -> laravel::Result<Option<PendingSetup>> {
    let Some(encrypted) = session.get::<String>(PENDING_SETUP) else {
        return Ok(None);
    };
    let setup: PendingSetup = crypt::decrypt(&encrypted)?;
    Ok(setup.account.matches(user).then_some(setup))
}

fn new_recovery_codes() -> Vec<String> {
    (0..8)
        .map(|_| format!("{}-{}", laravel::str::random(10), laravel::str::random(10)))
        .collect()
}

async fn limit_codes(user_id: u64) -> laravel::Result<()> {
    let key = format!("two-factor:{user_id}");
    rate_limit::attempt(&key, Limit::per_minute(5)).await??;
    Ok(())
}

fn private(page: Page) -> Response {
    page.with_header("cache-control", "private, no-store").into_response()
}

fn fingerprint(user: &User) -> [u8; 20] {
    Sha1::digest(user.password.as_str().as_bytes()).into()
}

fn now_seconds() -> i64 {
    laravel::now().timestamp().as_second()
}

fn matching_step(secret: &str, code: &str, seconds: i64) -> Option<i64> {
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let key = decode_base32(secret)?;
    let step = seconds / 30;
    [step, step - 1, step + 1]
        .into_iter()
        .filter(|candidate| *candidate >= 0)
        .find(|candidate| bool::from(hotp(&key, *candidate).as_bytes().ct_eq(code.as_bytes())))
}

pub(crate) fn valid_secret(secret: &str) -> bool {
    decode_base32(secret).is_some()
}

fn decode_base32(value: &str) -> Option<Vec<u8>> {
    let value = value.trim_end_matches('=');
    if !matches!(value.len() % 8, 0 | 2 | 4 | 5 | 7) {
        return None;
    }
    let mut buffer = 0_u16;
    let mut bits = 0;
    let mut bytes = Vec::with_capacity(value.len() * 5 / 8);
    for character in value.bytes() {
        let digit = BASE32.iter().position(|&byte| byte == character.to_ascii_uppercase())?;
        buffer = (buffer << 5) | digit as u16;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    (buffer == 0 && bytes.len() >= 10).then_some(bytes)
}

fn hotp(key: &[u8], step: i64) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("HMAC accepts keys of any length");
    mac.update(&step.to_be_bytes());
    let bytes = mac.finalize().into_bytes();
    let offset = usize::from(bytes[19] & 0x0f);
    let number =
        u32::from_be_bytes(bytes[offset..offset + 4].try_into().expect("HMAC-SHA1 has 20 bytes")) & 0x7fff_ffff;
    format!("{:06}", number % 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::testing::prelude::*;
    use laravel::time::ToSpan;

    #[test]
    fn checks_rfc_6238_sha1_codes_at_the_expected_time_steps() {
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(matching_step(secret, "287082", 59), Some(1));
        assert_eq!(matching_step(secret, "081804", 1_111_111_109), Some(37_037_036));
        assert_eq!(matching_step(secret, "287082", 90), None);
        assert_eq!(matching_step("not-base32", "287082", 59), None);
    }

    #[laravel::test(app = crate::testing::create)]
    async fn pending_sign_in_expires_without_consuming_a_recovery_code(app: Application) -> laravel::Result<()> {
        let user = User::factory().create().await?;
        db::table("user_two_factor")
            .insert(values! {
                user_id: user.id, secret: crypt::encrypt_string("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")?,
                recovery_codes: crypt::encrypt(["sample-recovery-code"])?,
                last_used_step: -1_i64, confirmed_at: laravel::now().timestamp(),
            })
            .await?;
        let login = app
            .post("/login")
            .form([("email", user.email.as_str()), ("password", "password")])
            .await;
        login.assert_redirect_to(CHALLENGE).assert_guest();
        app.travel(301.seconds());
        app.post(CHALLENGE)
            .with_cookies_from(&login)
            .form([("code", "sample-recovery-code")])
            .await
            .assert_redirect_to("/login")
            .assert_guest();
        let factor: Factor = factor_row(user.id).first().await?.unwrap();
        assert_eq!(
            crypt::decrypt::<Vec<String>>(&factor.recovery_codes)?,
            ["sample-recovery-code"]
        );
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn enrollment_revokes_old_sessions_and_requires_an_unused_second_factor(
        app: Application,
    ) -> laravel::Result<()> {
        app.freeze_second();
        let user = User::factory().create().await?;
        let credentials = [("email", user.email.as_str()), ("password", "password")];
        let signed_in = app.post("/login").form(credentials).await;
        signed_in.assert_redirect_to("/dashboard").assert_authenticated();

        let setup = app
            .post(SETTINGS)
            .with_cookies_from(&signed_in)
            .form([("current_password", "password")])
            .await;
        setup.assert_redirect_to(SETTINGS);
        let page = app.get(SETTINGS).with_cookies_from(&setup).await;
        let props = page.assert_ok().assert_inertia();
        props.component("TwoFactorSettings");
        let secret = props.prop("secret").and_then(|value| value.as_str()).unwrap();
        let key = decode_base32(secret).unwrap();
        let code = hotp(&key, now_seconds() / 30);

        let enabled = app
            .post("/user/confirmed-two-factor-authentication")
            .with_cookies_from(&setup)
            .form([("current_password", "password"), ("code", code.as_str())])
            .await;
        enabled.assert_redirect_to(SETTINGS);
        let page = app.get(SETTINGS).with_cookies_from(&enabled).await;
        page.assert_header("cache-control", "private, no-store");
        let props = page.assert_inertia();
        props.equals("enabled", true).equals("secret", json!(null));
        let first_recovery = props.prop("recoveryCodes.0").and_then(|value| value.as_str()).unwrap();
        let second_recovery = props.prop("recoveryCodes.1").and_then(|value| value.as_str()).unwrap();
        let saved: Factor = factor_row(user.id).first().await?.unwrap();
        assert_ne!(saved.secret, secret);
        assert!(!saved.recovery_codes.contains(first_recovery));
        app.get(SETTINGS)
            .with_cookies_from(&enabled)
            .await
            .assert_inertia()
            .equals("recoveryCodes", json!(null));
        app.get("/dashboard")
            .with_cookies_from(&signed_in)
            .await
            .assert_redirect_to("/login");

        let pending = app.post("/login").form(credentials).await;
        pending.assert_redirect_to(CHALLENGE).assert_guest();
        app.get("/dashboard")
            .with_cookies_from(&pending)
            .await
            .assert_redirect_to("/login");
        app.post(CHALLENGE)
            .with_cookies_from(&pending)
            .form([("code", code.as_str())])
            .await
            .assert_invalid(&["code"])
            .assert_session_missing_input("code");

        app.travel(60.seconds());
        let code = hotp(&key, now_seconds() / 30);
        let authenticated = app
            .post(CHALLENGE)
            .with_cookies_from(&pending)
            .form([("code", code.as_str())])
            .await;
        authenticated.assert_redirect_to("/dashboard").assert_authenticated();
        let pending = app.post("/login").form(credentials).await;
        app.post(CHALLENGE)
            .with_cookies_from(&pending)
            .form([("code", code.as_str())])
            .await
            .assert_invalid(&["code"]);
        app.post(CHALLENGE)
            .with_cookies_from(&pending)
            .form([("code", first_recovery)])
            .await
            .assert_redirect_to("/dashboard")
            .assert_authenticated();
        let pending = app.post("/login").form(credentials).await;
        app.post(CHALLENGE)
            .with_cookies_from(&pending)
            .form([("code", first_recovery)])
            .await
            .assert_invalid(&["code"]);
        app.delete(SETTINGS)
            .with_cookies_from(&authenticated)
            .form([("current_password", "password"), ("code", second_recovery)])
            .await
            .assert_redirect_to(SETTINGS);
        app.post("/login")
            .form(credentials)
            .await
            .assert_redirect_to("/dashboard")
            .assert_authenticated();
        Ok(())
    }
}
