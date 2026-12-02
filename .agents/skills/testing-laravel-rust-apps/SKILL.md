---
name: testing-laravel-rust-apps
description: Writes straightforward, high-signal tests for the Laravel for Rust microservice template using HTTP feature tests, container service swaps, HTTP client fakes, direct periodic job and CLI tests, and Docker integration tests. Use when adding or updating unit, feature, or integration tests.
---

# Testing Laravel for Rust Microservices

Consult `<docs>/testing.md` (via `.agents/skills/writing-laravel-rust-apps/scripts/docs-path.sh`) and the `# Testing` sections of `http-client.md`, `cache.md`, `queues.md`, and `console.md` for exact test helpers.

## Core Testing Philosophy

- **Test observable behavior, never framework internals.** Send real HTTP requests through `app.get`, `app.post`, `app.patch`, `app.delete`, verify status codes, JSON envelopes, audience filtering, and persisted database state.
- **Use descriptive test names** that read like sentences (`unauthenticated_and_invalid_jwt_requests_are_rejected`, `internal_batch_endpoint_is_hidden_from_public_callers`), organized into `mod` blocks for unit tests.
- **Test errors and edge cases.** Cover `401` unauthenticated/invalid JWT, `400` `VALIDATION_ERROR`, `404` `USER_NOT_FOUND` / hidden internal routes, and typed `thiserror` formatting.
- **Use `std::assert_matches::assert_matches` or descriptive assertion messages** so failures immediately show the actual state.

### Endpoint Coverage Checklist

For each API endpoint you add or change, cover:
- Missing or invalid RS256 Bearer JWT (`401 UNAUTHORIZED`).
- Public vs internal audience behavior (`x-api-audience: internal` vs missing/forged header -> fail-closed `404` on internal routes, stripped internal fields on public responses).
- Invalid payload (`400 VALIDATION_ERROR` with `code` and `errorCode`).
- Happy path (status code, response payload, database persistence, cache invalidation).

## 1. HTTP Feature Tests & JWT Harness

Put feature tests in `apps/service/tests/` grouped by capability (`users_api.rs`, `health_and_docs.rs`, `console_commands.rs`, `fake_store_client.rs`, `periodic_jobs.rs`, `service_mocking.rs`).

For JWT-protected endpoints, use the shared test harness in `apps/service/tests/common/mod.rs`:

```rust
mod common;

use laravel::testing::prelude::*;
use service_api_contracts::{API_AUDIENCE_HEADER, CODE_UNAUTHORIZED};

use crate::common::{app_with_jwt, sign_test_jwt};

#[laravel::test(app = app_with_jwt)]
async fn creates_user_and_strips_internal_note_for_public_callers(
    app: Application,
) -> laravel::Result<()> {
    let token = sign_test_jwt("test-user");

    let created: serde_json::Value = app
        .post("/users")
        .token(&token)
        .json(json!({
            "name": "Alice",
            "age": 31,
            "email": "alice@example.com",
            "internalNote": "vip-tier-1"
        }))
        .await
        .assert_created()
        .json();

    assert!(created["data"].get("internalNote").is_none());
    Ok(())
}
```

`apps/service/src/testing.rs` runs with `refresh_database()` on in-memory SQLite and disables external vendors/consumers (`BUGSNAG_ENABLED=false`, `AMPLITUDE_ENABLED=false`, `BULLMQ_ENABLED=false`, `AMQP_ENABLED=false`, `SNS_SQS_ENABLED=false`, `PYROSCOPE_ENABLED=false`). Never write manual DB cleanup in SQLite feature tests, and never hardcode UUIDs or IDs.

## 2. Faking Outgoing HTTP & Swapping Container Services

Always bind fakes to a named variable (`let http = client::fake();`, never `let _ = ...` which drops the guard immediately).

### Outgoing HTTP Clients (`FakeStoreApiClient`)

```rust
let http = client::fake().with(
    "https://fake-store.invalid/products/1",
    client::sequence().push(503).push(json!({ "id": 1, "name": "Rust Handbook" })),
);

let api = FakeStoreApiClient::new("https://fake-store.invalid");
let product = api.get_product(1).await?;
http.assert_sent_count(2);
```

### Swapping DI Services (`app.swap_as` / `app.swap`)

```rust
let fake = Arc::new(FakeAmplitude::default());
app.swap_as(Arc::clone(&fake) as Arc<dyn AmplitudeClient>);

let resolved = app.resolve::<dyn AmplitudeClient>().await;
```

## 3. Testing Periodic Jobs, CLI Commands & Doc-Tests

- **Periodic jobs:** Never invoke `schedule:run` in tests. Call `delete_old_users()`, `process_log_files_with(...)`, and `send_emails()` directly in `apps/service/tests/periodic_jobs.rs` and assert distributed lock semantics via `laravel::cache::lock`.
- **CLI commands:** Use `app.command_args(["openapi:generate", "--output", ...]).await.assert_successful()` (with `tempfile::tempdir()` for file outputs).
- **Unit tests & doc-tests:** Co-locate unit tests (`#[cfg(test)] mod tests`) next to error types, config parsers, and pure helpers. Keep runnable `# Examples` doc-tests on `crates/api-contracts` public APIs—`cargo test --workspace` executes them automatically.

## 4. Docker Integration Tests

End-to-end tests against real PostgreSQL, Redis, `BullMQ` (`bullmq-official`), `RabbitMQ` (`lapin`), and AWS SNS/SQS (Fauxqs) live in `apps/service/tests/docker_integrations.rs` and are marked `#[ignore = "requires docker compose stack (...)"]`.

Run them sequentially with `--test-threads=1` against `apps/service/docker-compose.yml`:

```sh
(cd apps/service && docker compose up -d --wait)
DB_CONNECTION=postgres DATABASE_URL=postgresql://serviceuser:pass@127.0.0.1:5432/service_db_test \
  REDIS_URL=redis://:sOmE_sEcUrE_pAsS@127.0.0.1:6379 CACHE_STORE=redis \
  RUN_DOCKER_INTEGRATION_TESTS=1 cargo test --workspace --test docker_integrations --locked -- --ignored --test-threads=1 --nocapture
(cd apps/service && docker compose down -v)
```

## Running Tests

```sh
cargo test --workspace --locked
cargo test --workspace --doc --locked
cargo test -p laravel-rust-service-template --test users_api --locked
```
