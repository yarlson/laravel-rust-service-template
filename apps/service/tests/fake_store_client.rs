use app::integrations::{FakeStoreApiClient, Product, retry_delay_ms};
use laravel::http::client;
use laravel::testing::prelude::*;

#[laravel::test]
fn exponential_backoff_matches_template_schedule() {
    assert_eq!(retry_delay_ms(1), 200);
    assert_eq!(retry_delay_ms(2), 400);
    assert_eq!(retry_delay_ms(3), 800);
    assert_eq!(retry_delay_ms(4), 1600);
}

#[laravel::test]
async fn fake_store_client_fetches_product_and_retries_on_5xx(
    _app: Application,
) -> laravel::Result<()> {
    let http = client::fake().with(
        "https://fake-store.invalid/products/1",
        client::sequence().push(503).push(json!({ "id": 1, "name": "Rust Handbook" })),
    );

    let api = FakeStoreApiClient::new("https://fake-store.invalid");
    let product = api.get_product(1).await?;

    assert_eq!(product, Product { id: 1, name: "Rust Handbook".to_owned() });
    http.assert_sent_count(2);

    Ok(())
}
