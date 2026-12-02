use std::path::PathBuf;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use laravel::console::{Console, command};
use serde_json::json;

use crate::infrastructure::middleware::JwtVerifier;

/// Errors returned by the `jwt:generate` console command.
#[derive(Debug, thiserror::Error)]
pub enum JwtGenerateError {
    #[error("invalid RSA private key: {0}")]
    InvalidPrivateKey(#[source] jsonwebtoken::errors::Error),
    #[error("failed to sign JWT: {0}")]
    SignToken(#[source] jsonwebtoken::errors::Error),
}

/// Generate and verify an RS256 development JWT from PEM key files (mirrors `scripts/generateJwt.ts`).
///
/// # Errors
///
/// Returns an error if reading the key files, parsing the RSA private key, signing the JWT,
/// or verifying it with the public key fails.
#[command("jwt:generate")]
pub async fn generate_jwt(
    /// Path to the RS256 PEM private key.
    #[arg(long, default_value = "scripts/keys/jwtRS256.key")]
    private_key: PathBuf,
    /// Path to the RS256 PEM public key.
    #[arg(long, default_value = "scripts/keys/jwtRS256.key.pub")]
    public_key: PathBuf,
    /// Subject claim for the token.
    #[arg(long, default_value = "dev-user")]
    sub: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let private_pem = tokio::fs::read(&private_key).await?;
    let public_pem = tokio::fs::read_to_string(&public_key).await?;

    let encoding_key =
        EncodingKey::from_rsa_pem(&private_pem).map_err(JwtGenerateError::InvalidPrivateKey)?;

    let claims = json!({
        "sub": sub,
        "claim": "value",
        "iat": laravel::now().timestamp().as_second(),
    });

    let token = encode(&Header::new(Algorithm::RS256), &claims, &encoding_key)
        .map_err(JwtGenerateError::SignToken)?;

    let verifier = JwtVerifier::from_pem(&public_pem);
    let decoded_claims = verifier.verify(&token)?;
    let flattened_pub = public_pem.trim().replace('\n', "||");

    console.line(format!("Public key:\n{flattened_pub}"));
    console.line(format!("JWT:\n{token}"));
    console.line(format!("Verified payload:\n{decoded_claims}"));

    Ok(())
}
