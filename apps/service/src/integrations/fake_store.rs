use laravel::config::Section;
use laravel::container::singleton;
use laravel::http::client::{self, Backoff, Error as ClientError};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::config::FakeStoreConfig;

pub const MAX_RETRY_ATTEMPTS: u32 = 5; // 1 initial attempt + 4 retries (matching commonRetryConfig.ts)
pub const BASE_RETRY_DELAY_MS: u64 = 200;

/// Exponential backoff delay for retry attempt `n` (1-indexed): 200ms, 400ms, 800ms, 1600ms.
#[must_use]
pub const fn retry_delay_ms(attempt: u32) -> u64 {
    let shift = attempt.saturating_sub(1);
    match 1_u64.checked_shl(shift) {
        Some(factor) => BASE_RETRY_DELAY_MS.saturating_mul(factor),
        None => u64::MAX,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Product {
    pub id: i64,
    pub name: String,
}

/// Outgoing HTTP client for the `FakeStore` API using `laravel::http::client` (built on reqwest).
/// Automatically propagates W3C `traceparent` headers and supports `laravel::http::client::fake()` in tests.
pub struct FakeStoreApiClient {
    base_url: String,
}

#[singleton]
async fn fake_store_api_client(
    config: Section<FakeStoreConfig>,
) -> laravel::Result<FakeStoreApiClient> {
    Ok(FakeStoreApiClient::new(&config.base_url))
}

impl FakeStoreApiClient {
    /// Creates a new client rooted at `base_url` (any trailing slashes are stripped).
    #[must_use]
    pub fn new(base_url: &str) -> Self {
        Self { base_url: base_url.trim_end_matches('/').to_owned() }
    }

    /// Fetches a single product by identifier with exponential retry on transient failures.
    ///
    /// # Errors
    ///
    /// Returns an error if the HTTP request fails after retries, returns a non-success status,
    /// or yields a response body that cannot be deserialized into [`Product`].
    pub async fn get_product(&self, product_id: i64) -> laravel::Result<Product> {
        let base_delay_ms = i64::try_from(BASE_RETRY_DELAY_MS).unwrap_or(200);
        let response = client::base_url(&self.base_url)
            .accept_json()
            .get("/products/{product_id}")
            .url_parameters([("product_id", product_id)])
            .retry(MAX_RETRY_ATTEMPTS, Backoff::exponential(base_delay_ms.milliseconds()))
            .retry_when(|error, _attempt| match error {
                // Match node-service-template's `retryOnTimeout: false`: do not retry timed-out requests.
                ClientError::Connection(conn) => !conn.is_timeout(),
                ClientError::Status(res) => res.server_error() || res.status() == 429,
                _ => false,
            })
            .ensure_successful()
            .await?;

        let product: Product = response.json()?;
        Ok(product)
    }
}
