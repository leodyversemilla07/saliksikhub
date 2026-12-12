use laravel::console::{Console, command};
use laravel::db::{self, col, values};

use crate::counter::{customer_id, key_hash, valid_requestor};

/// Issue or rotate a SUSHI credential for an institution and requestor.
#[command("sushi:issue")]
async fn issue(console: &mut Console, institution: i64, requestor: String) -> laravel::Result<()> {
    if !valid_requestor(&requestor) {
        return Err(failure(
            "Requestor IDs must contain only letters, digits, periods, hyphens or underscores.",
        ));
    }
    let key = laravel::str::random(48);
    let digest = key_hash(&key);
    let now = laravel::now().timestamp();
    db::transaction(async |_| {
        if !db::table("institutions").filter(col("id").eq(institution) & col("is_active").eq(true)).exists().await? {
            return Err(failure("Choose an active institution."));
        }
        db::table("sushi_credentials").upsert(values! {
            institution_id: institution, requestor_id: &requestor, api_key_hash: &digest, created_at: now, updated_at: now,
        }, ["institution_id", "requestor_id"], ["api_key_hash", "updated_at"]).await?;
        Ok(())
    }).await?;
    console.line(format!("Customer_ID: {}", customer_id(institution)));
    console.line(format!("Requestor_ID: {requestor}"));
    console.line(format!("API_Key: {key}"));
    Ok(())
}

/// Revoke a SUSHI requestor's access to an institution's reports.
#[command("sushi:revoke")]
async fn revoke(console: &mut Console, institution: i64, requestor: String) -> laravel::Result<()> {
    let removed = db::table("sushi_credentials")
        .filter(col("institution_id").eq(institution) & col("requestor_id").eq(&requestor))
        .delete()
        .await?;
    if removed == 0 {
        return Err(failure("No SUSHI credential matches that institution and requestor."));
    }
    console.line("Revoked SUSHI credential.");
    Ok(())
}

fn failure(message: &str) -> laravel::Error {
    std::io::Error::other(message).into()
}
