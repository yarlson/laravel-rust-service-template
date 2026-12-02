use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use laravel::config::Section;
use laravel::container::{Inject, singleton};
use laravel::context;
use laravel::http::{Next, Request, Response, middleware};
use serde_json::Value;

use crate::config::JwtConfig;
use crate::infrastructure::UnauthorizedError;

/// RS256 Bearer JWT verifier configured from `JWT_PUBLIC_KEY` (mirrors `jwtTokenPlugin.ts`).
pub struct JwtVerifier {
    decoding_key: Option<DecodingKey>,
    validation: Validation,
}

#[singleton]
async fn jwt_verifier(config: Section<JwtConfig>) -> laravel::Result<JwtVerifier> {
    Ok(JwtVerifier::from_pem(&config.public_key_pem()))
}

impl JwtVerifier {
    #[must_use]
    pub fn from_pem(pem: &str) -> Self {
        let trimmed = pem.trim();
        let decoding_key = if trimmed.is_empty() {
            None
        } else {
            DecodingKey::from_rsa_pem(trimmed.as_bytes()).ok()
        };

        let mut validation = Validation::new(Algorithm::RS256);
        validation.validate_aud = false;
        validation.required_spec_claims.clear();

        Self { decoding_key, validation }
    }

    /// Validates an RS256 JWT and returns its decoded JSON claims.
    ///
    /// # Errors
    ///
    /// Returns [`UnauthorizedError`] if no RSA public key is configured or if the token
    /// signature or format is invalid.
    pub fn verify(&self, token: &str) -> Result<Value, UnauthorizedError> {
        let Some(ref key) = self.decoding_key else {
            return Err(UnauthorizedError::new("JWT public key is not configured"));
        };

        decode::<Value>(token, key, &self.validation)
            .map(|data| data.claims)
            .map_err(|err| UnauthorizedError::new(format!("Invalid authorization token: {err}")))
    }
}

/// Verifies `Authorization: Bearer <token>` on protected API routes.
///
/// # Errors
///
/// Returns [`UnauthorizedError`] if the `Authorization` header is missing, does not use the
/// `Bearer` scheme, or contains an invalid JWT.
#[middleware]
pub async fn verify_jwt(
    verifier: Inject<JwtVerifier>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(header) = request.header("authorization") else {
        return Err(UnauthorizedError::new("Authorization header is missing").into());
    };

    let Some(token) = header.strip_prefix("Bearer ").or_else(|| header.strip_prefix("bearer "))
    else {
        return Err(UnauthorizedError::new("Authorization header must use Bearer scheme").into());
    };

    let claims = verifier.verify(token.trim())?;
    if let Some(sub) = claims.get("sub").and_then(Value::as_str) {
        context::add("jwt_subject", sub.to_owned());
    }
    context::add_hidden("jwt_claims", claims);

    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::JwtVerifier;

    #[test]
    fn empty_pem_rejects_tokens_with_unconfigured_error() {
        let verifier = JwtVerifier::from_pem("   ");
        let err = verifier.verify("any.jwt.token").unwrap_err();
        assert_eq!(err.message, "JWT public key is not configured");
    }
}
