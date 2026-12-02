use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use laravel::Application;
use serde_json::json;

pub(crate) const TEST_PRIVATE_KEY: &str = include_str!("../keys/jwtRS256-testing.key");
pub(crate) const TEST_PUBLIC_KEY: &str = include_str!("../keys/jwtRS256-testing.key.pub");

#[expect(
    clippy::expect_used,
    reason = "test fixture helper panics fast on broken checked-in RSA keys"
)]
pub(crate) fn sign_test_jwt(sub: &str) -> String {
    let key = EncodingKey::from_rsa_pem(TEST_PRIVATE_KEY.as_bytes()).expect("valid test RSA key");
    let claims = json!({
        "sub": sub,
        "claim": "value",
        "iat": 1_700_000_000_i64,
    });

    encode(&Header::new(Algorithm::RS256), &claims, &key).expect("sign test JWT")
}

pub(crate) fn app_with_jwt() -> Application {
    let flattened = TEST_PUBLIC_KEY.trim().replace('\n', "||");
    app::testing::configure().with_env("JWT_PUBLIC_KEY", flattened).create()
}
