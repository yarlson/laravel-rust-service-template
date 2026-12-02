# Laravel for Rust Microservice Template

This is a production-ready, domain-modular backend microservice template built on **Laravel for Rust** (`laravel-rust`), structured as a Cargo workspace with a publishable API contracts crate (`crates/api-contracts`) and a microservice application (`apps/service`). It ships RS256 Bearer JWT authentication, fail-closed public/internal API visibility, OpenAPI 3.1 + Scalar documentation, layered caching (L1 `moka` + L2 Redis + Pub/Sub invalidation), Prometheus metrics, healthchecks, official Rust `BullMQ` (`bullmq-official`) background jobs, `RabbitMQ` (`lapin`) and locate-only AWS SNS/SQS consumers, distributed-lock periodic tasks, and external HTTP client retry/resilience patterns.

## Project Layout

- `Cargo.toml` — Workspace manifest, shared dependency versions, and strict `[workspace.lints]` (`pedantic`, `perf`, `unwrap_used`, `expect_used`, `unreachable_pub`).
- `clippy.toml` & `rustfmt.toml` — Workspace lint and formatting configuration.
- `crates/api-contracts/` (`service-api-contracts`) — Publishable DTOs, `ApiAudience`, `ApiErrorPayload`, and `OpenAPI` tag constants (`#![deny(missing_docs)]` with doc-tests).
- `apps/service/src/app.rs` — Application bootstrap (`Application::configure()`), migrations, routing, global error rendering/reporting, background healthcheck ticks, and post-boot hooks.
- `apps/service/src/config/` — Strongly typed environment configuration sections (`ServiceConfig`, `JwtConfig`, `BullmqConfig`, `AmqpConfig`, `AwsConfig`, `FakeStoreConfig`, `JobsConfig`, `BugsnagConfig`, `AmplitudeConfig`, `PyroscopeConfig`, plus `database`, `redis`, `cors`).
- `apps/service/src/infrastructure/` — Cross-cutting concerns:
  - `middleware/` — `resolve_api_audience`, `require_internal_audience`, `verify_jwt` (`JwtVerifier`), `service_csp`, `documentation_csp`.
  - `errors.rs` — Global JSON error rendering (`ApiErrorPayload`) and HTTP status errors.
  - `healthchecks.rs` — Background-refreshed Postgres/Redis `HealthcheckStore` (`/live`, `/`, `/health`).
  - `metrics.rs` — Prometheus recorder (`PrometheusMetrics`, `MessageProcessingMetrics`, `/metrics`).
  - `docs.rs` — Public & internal `OpenAPI` 3.1 specs and Scalar UI (`/documentation`, `/documentation/internal`).
  - `messaging/` — Wire-compatible `MessageEnvelope<T>` and AWS SNS/SQS client builder.
  - `vendors.rs` — `AmplitudeClient` (`HttpAmplitudeClient` / `FakeAmplitude`), `BugsnagReporter`, `PyroscopeGuard`.
- `apps/service/src/integrations/` — Outgoing external HTTP API clients (`FakeStoreApiClient` with exponential backoff retry).
- `apps/service/src/modules/` — Domain modules organized by business capability:
  - `mod.rs` — Root router wiring operational, documentation, and JWT-protected domain routes.
  - `users/` — `models.rs` (`User`, `Profile`, factories), `errors.rs`, `handlers.rs`, `routes.rs`, `service.rs`, `loader.rs` (L1+L2 layered cache), `permissions_service.rs`, `jobs/` (`BullMQ` `user_import.rs` & distributed-lock `periodic.rs`), `consumers/` (`RabbitMQ` `permissions.rs` & locate-only SNS/SQS `user_events.rs`).
  - `posts/` — `model.rs` (`Post` + `PostFactory`).
- `apps/service/src/console/` — CLI commands (`jwt:generate`, `openapi:generate`, `jobs:user-import`, `consumers:work`) and scheduled tasks (`src/console/mod.rs`).
- `apps/service/database/migrations/` — Forward-only Rust migrations (`users`/`profiles`, `posts`, cache, jobs).
- `apps/service/tests/` — Feature, CLI, mocking, and `#[ignore]` Docker integration tests (`#[laravel::test]`).

## Commands

- Format Rust: `cargo fmt --all` (check: `cargo fmt --all -- --check`)
- Lint Rust: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- Verify docs: `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`
- Unit, feature & doc tests (in-memory SQLite): `cargo test --workspace --locked` (filter e.g. `cargo test users_api`)
- Full Docker integration tests (Postgres, Redis, BullMQ, RabbitMQ, Fauxqs):
  ```sh
  (cd apps/service && docker compose up -d --wait)
  DB_CONNECTION=postgres DATABASE_URL=postgresql://serviceuser:pass@127.0.0.1:5432/service_db_test \
    REDIS_URL=redis://:sOmE_sEcUrE_pAsS@127.0.0.1:6379 CACHE_STORE=redis \
    RUN_DOCKER_INTEGRATION_TESTS=1 cargo test --workspace --test docker_integrations --locked -- --ignored --test-threads=1 --nocapture
  (cd apps/service && docker compose down -v)
  ```
- Run app commands: `cargo run --bin service -- <command>` (e.g. `route:list`, `schedule:list`, `list`, `migrate`, `consumers:work`, `openapi:generate`, `jwt:generate`)

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs bundled with the installed `laravel-rust` crate.
- Organize code by domain under `apps/service/src/modules/<domain>/`. Keep a model and its factory together in the same file, put shared HTTP contracts in `crates/api-contracts`, and place cross-cutting plumbing in `apps/service/src/infrastructure/`.
- Keep handlers lean and resource-oriented (`index`, `store`, `show`, `update`, `destroy`), delegating business logic to domain services (`UserService`) and pushing async work into `jobs/` or `consumers/`.
- Enforce fail-closed API visibility (`ApiAudience::from_header`): never expose internal routes or internal-only DTO fields (`internalNote`) unless `x-api-audience` is literally `"internal"`.
- Follow strict workspace Rust hygiene: never use `.unwrap()` or `.expect()` in production code (recover from `RwLock` poisoning with `PoisonError::into_inner`, propagate structured `thiserror::Error` types), prefer borrowing/moving (`into_dto`) over `.clone()`, document `# Errors` on public fallible APIs, and keep `service-api-contracts` 100% documented with runnable doc-tests.
- Write expressive, direct, idiomatic Rust without speculative abstractions. Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests focused on observable behavior: HTTP feature tests (`app.get`, `app.post`, etc.) with `client::fake()`, `app.swap_as(...)`, direct periodic job tests, and Docker integration tests for real infrastructure boundaries.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, domain-modular application structure, resource handlers, models, validation, strict Rust lints, and framework idioms.
- `testing-laravel-rust-apps` — Writing HTTP feature tests, faking HTTP clients and container services, testing periodic jobs and CLI commands, and running Docker integration tests.
- `service-architecture-and-messaging` — Working with `crates/api-contracts`, public/internal API visibility, `OpenAPI`/Scalar docs, layered caching (`UserLoader`), `BullMQ` jobs, `RabbitMQ` consumers, and locate-only AWS SNS/SQS messaging.
