use std::{collections::HashSet, io};

use laravel::console::{Console, command};
use laravel::crypt::{self, Cipher, Encrypter};
use serde::{Deserialize, Serialize};

use crate::http::handlers::two_factor;

#[derive(Deserialize, Serialize)]
struct Credentials {
    user_id: u64,
    secret: String,
    recovery_codes: String,
}

/// Re-encrypt Fortify two-factor credentials from JSON on standard input.
#[command("legacy:fortify-credentials")]
async fn convert(console: &mut Console) -> laravel::Result<u8> {
    let Ok(key) = std::env::var("SALIKSIKHUB_LEGACY_APP_KEY") else {
        console.error("Set SALIKSIKHUB_LEGACY_APP_KEY to the PHP application's encryption key.");
        return Ok(1);
    };
    let cipher: Cipher = std::env::var("SALIKSIKHUB_LEGACY_CIPHER")
        .unwrap_or_else(|_| "AES-256-CBC".into())
        .parse()?;
    let legacy = Encrypter::new(key, cipher)?;
    let credentials: Vec<Credentials> = serde_json::from_reader(io::stdin().lock())?;
    let mut converted = Vec::with_capacity(credentials.len());
    for entry in credentials {
        let Some((secret, codes)) = read_credentials(&entry, &legacy) else {
            console.error(format!(
                "Could not read Fortify credentials for user {}.",
                entry.user_id
            ));
            return Ok(1);
        };
        converted.push(Credentials {
            user_id: entry.user_id,
            secret: crypt::encrypt_string(&secret)?,
            recovery_codes: crypt::encrypt(codes)?,
        });
    }
    console.line(serde_json::to_string(&converted)?);
    Ok(0)
}

fn read_credentials(entry: &Credentials, legacy: &Encrypter) -> Option<(String, Vec<String>)> {
    let secret = legacy.decrypt_string(&entry.secret).ok()?;
    let secret = php_string(&secret)?;
    if !two_factor::valid_secret(secret) {
        return None;
    }
    let codes = legacy.decrypt_string(&entry.recovery_codes).ok()?;
    let codes: Vec<String> = serde_json::from_str(php_string(&codes)?).ok()?;
    if codes.iter().any(|code| code.is_empty() || code.len() > 64)
        || codes.iter().collect::<HashSet<_>>().len() != codes.len()
    {
        return None;
    }
    Some((secret.to_owned(), codes))
}

fn php_string(serialized: &str) -> Option<&str> {
    let (length, value) = serialized.strip_prefix("s:")?.split_once(":\"")?;
    let value = value.strip_suffix("\";")?;
    (length.parse::<usize>().ok()? == value.len()).then_some(value)
}
