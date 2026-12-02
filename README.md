# laravel-rust-service-template

A batteries-included Rust backend service template built with **[Laravel for Rust](https://laravel.com/rust)** (`laravel-rust` v0.1.4), ported from [`node-service-template`](https://github.com/lokalise/node-service-template).

Compiles to a single high-performance native binary with embedded migrations, typed models, compile-time OpenAPI 3.1 + Scalar docs, RS256 JWT authentication, multi-tier caching, official wire-compatible BullMQ queues, RabbitMQ & AWS SNS/SQS consumers, distributed scheduled jobs, Prometheus metrics, OpenTelemetry tracing, and continuous Pyroscope profiling.

---

## Ecosystem Replacement Matrix (`node-service-template` → Laravel Rust)

| Concern                     | `node-service-template` (Node.js)                    | `laravel-rust-service-template` (Rust / Dec 2026)                                                                                          |
| --------------------------- | ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Web Framework               | Fastify 5 + `opinionated-machine`                    | **`laravel-rust` 0.1.4** (built on Tokio + Axum 0.8)                                                                                       |
| DI Container                | Awilix + `awilix-manager`                            | **Laravel Rust Container** (`#[singleton]`, `Inject<T>`, `app.swap(...)`)                                                                  |
| Config & Validation         | `envase` + Zod 4                                     | **`#[derive(Section)]`** + **`#[laravel::input]`** (`Valid<T>`, `Sometimes<T>`)                                                            |
| Database & Migrations       | Drizzle ORM + PostgreSQL                             | **Laravel Rust Models (`#[model]`) + Rust Migrations (`tx.schema()`)** on SQLx (PostgreSQL + SQLite for fast tests, native UUIDv7 PKs)     |
| Shared API Contracts        | `packages/api-contracts`                             | **`crates/api-contracts`** (`service-api-contracts` workspace crate)                                                                       |
| OpenAPI + Docs UI           | `@fastify/swagger` + `@scalar/fastify-api-reference` | **`utoipa` 6** + **`utoipa-scalar` 0.4** (`/documentation` + `/documentation/internal`)                                                    |
| Audience / Visibility       | `apiVisibilityPlugin` (`x-api-audience`)             | `resolve_api_audience` + `require_internal_audience` middleware + `User::into_dto(audience)`                                               |
| Auth (RS256 JWT)            | `@fastify/jwt` + `jwtTokenPlugin`                    | **`jsonwebtoken` 12** (`rust_crypto`) + `verify_jwt` middleware                                                                            |
| Multi-tier Cache            | `layered-loader` (FIFO + Redis + Pub/Sub)            | **`UserLoader`** (`moka` L1 + `laravel::redis` L2 + Redis Pub/Sub invalidation)                                                            |
| Background Job Queue        | `bullmq` (Node.js)                                   | **`bullmq-official` 1.5** (`bullmq` crate — identical Lua scripts & Redis format, 100% cross-language wire compatible with Node.js BullMQ) |
| Scheduled Jobs + Locks      | `toad-scheduler` + `redis-semaphore`                 | **Laravel Rust `#[schedule::tasks]`** + **`laravel::cache::lock`** atomic locks                                                            |
| RabbitMQ Consumer/Pub       | `@message-queue-toolkit/amqp` (`amqplib`)            | **`lapin` 4.13** (`PermissionConsumer` + `PermissionPublisher` with `retryLater` requeue)                                                  |
| AWS SNS / SQS               | `@message-queue-toolkit/sns` + `sqs`                 | **`aws-sdk-sns` + `aws-sdk-sqs`** (locate-only topic/queue/subscription + `FilterPolicy`)                                                  |
| Outgoing HTTP Client        | `@lokalise/backend-http-client` (`undici`)           | **Laravel Rust `laravel::http::client`** (exponential backoff retries, W3C traceparent, `client::fake()`)                                  |
| Logging & Request ID        | Pino + `requestContextProviderPlugin`                | **Laravel Rust `tracing`** (JSON/text, automatic `X-Request-Id` & `laravel::context`)                                                      |
| OpenTelemetry               | `@opentelemetry/*`                                   | **Laravel Rust `opentelemetry` feature** (built-in OTLP traces for HTTP, SQL, Redis, jobs, CLI)                                            |
| Prometheus Metrics          | `fastify-metrics` + `@prometheus-io/client`          | **`metrics` 0.25** + **`metrics-exporter-prometheus` 0.19** (`/metrics`)                                                                   |
| Continuous Profiling        | `@lokalise/pyroscope-profiling`                      | **`pyroscope` 2.1** (`backend-pprof-rs`, disabled in tests)                                                                                |
| Error Reporting / Analytics | Bugsnag + Amplitude plugins                          | `BugsnagReporter` (async HTTP) + `AmplitudeClient` trait (`HttpAmplitudeClient` / `FakeAmplitude`)                                         |
| CLI Commands                | `scripts/cmd/*` + `cliCommandWrapper`                | **Laravel Rust `#[command("...")]`** (`clap`-powered, signal trapping via `console.trap_shutdown()`)                                       |
| Testing                     | Vitest + `TestContext`                               | **`#[laravel::test]`** + `refresh_database()` + `client::fake()` + `app.swap(...)`                                                         |

---

## Repository Structure

```text
AGENTS.md / CLAUDE.md               Agent conventions & workspace command guide
.agents/skills/                     Domain-adapted skills (Laravel Rust, testing, messaging)
Cargo.toml                          Cargo workspace root (edition 2024, rust-version 1.99, strict workspace lints)
clippy.toml                         Clippy config (no unwrap/expect in production; allowed in tests)
rust-toolchain.toml                 Pins Rust 1.100.1 + clippy + rustfmt
crates/api-contracts/               Publishable DTOs, error payloads, audience types, OpenAPI schemas
apps/service/
  build.rs                          Recompiles when database/migrations changes
  database/migrations/              Forward-only Rust schema migrations (users, profiles, posts, cache, jobs)
  src/
    main.rs                         Entrypoint with mimalloc allocator & optional Pyroscope profiler
    app.rs                          Application::configure() wiring (routes, errors, ticks, boot hooks)
    config/                         Typed env config sections (database, redis, cors, service/vendors)
    infrastructure/                 Shared cross-cutting infrastructure
      errors.rs                     Global error handler & ApiErrorPayload renderer ({ message, code, errorCode, details })
      healthchecks.rs               HealthcheckStore (Postgres + Redis) & /live, /, /health handlers
      metrics.rs                    PrometheusMetrics, MessageProcessingMetrics, HTTP middleware & /metrics handler
      docs.rs                       Public & Internal OpenAPI 3.1 + Scalar UI handlers
      vendors.rs                    AmplitudeClient (HTTP/Fake), BugsnagReporter, PyroscopeGuard
      messaging/                    MessageEnvelope + AWS SNS/SQS client builder
      middleware/                   JWT verification, API visibility (x-api-audience), CSP headers
    integrations/                   External HTTP API clients (FakeStoreApiClient)
    modules/                        Domain modules (mirrors node-service-template/src/modules)
      mod.rs                        Composes operational + domain module routes
      posts/
        model.rs                    Post #[model] + PostFactory
      users/
        models.rs                   User & Profile #[model] + factories
        errors.rs                   UserNotFoundError
        handlers.rs                 CRUD + internal batch handlers with #[utoipa::path]
        routes.rs                   User module route registration
        loader.rs                   UserLoader (L1 moka + L2 Redis + Pub/Sub invalidation)
        service.rs                  UserService
        permissions_service.rs      PermissionsService
        jobs/                       BullMQ UserImportQueue/Worker + 3 distributed-lock periodic jobs
        consumers/                  RabbitMQ PermissionConsumer + AWS SNS/SQS UserEventConsumer
    console/                        #[schedule::tasks] + CLI commands (jobs:user-import, openapi:generate, jwt:generate, consumers:work)
    testing.rs                      Isolated test application builder with refresh_database()
  tests/                            HTTP feature tests, mocking tests, job/CLI tests, & Docker integration tests
  docker-compose.yml                PostgreSQL 18.4, Redis 7.4, RabbitMQ 3.13, Fauxqs (local SNS/SQS)
  Dockerfile                        Multi-stage Rust release build with /live HEALTHCHECK
```

---

## Quick Start

### 1. Run Unit & Feature Tests (No Docker Needed)

```sh
cargo test --workspace
```

By default, tests load `apps/service/.env.testing` (in-memory SQLite + in-memory cache + subsystem fakes) and run in parallel with automatic transaction rollback (`refresh_database()`).

### 2. Start Local Infrastructure (Postgres, Redis, RabbitMQ, Fauxqs)

```sh
cd apps/service
docker compose up -d --wait
```

### 3. Run Migrations & Start the HTTP Server

```sh
cd apps/service
cp .env.example .env
cargo run --bin service -- migrate
cargo run --bin service
```

- **Heartbeat:** `GET http://localhost:3000/`
- **Liveness:** `GET http://localhost:3000/live`
- **Readiness:** `GET http://localhost:3000/health`
- **Prometheus Metrics:** `GET http://localhost:3000/metrics`
- **Public Scalar API Reference:** `http://localhost:3000/documentation`
- **Internal Scalar API Reference** _(non-production only)_: `http://localhost:3000/documentation/internal`

### 4. Run Background Consumers & Scheduler

```sh
# BullMQ + RabbitMQ + AWS SNS/SQS consumers
cargo run --bin service -- consumers:work

# Run scheduled periodic jobs locally
cargo run --bin service -- schedule:work

# Inspect BullMQ UserImportJob queue
cargo run --bin service -- jobs:user-import --queue=waiting

# Export OpenAPI 3.1 YAML specification
cargo run --bin service -- openapi:generate --output openApiSpec.yaml

# Generate a dev RS256 JWT token
cargo run --bin service -- jwt:generate --private-key scripts/keys/jwtRS256.key --public-key scripts/keys/jwtRS256.key.pub
```

### 5. Run Full End-to-End Docker Integration Tests

With `docker compose up -d --wait` running in `apps/service`:

```sh
DB_CONNECTION=postgres \
DATABASE_URL=postgresql://serviceuser:pass@127.0.0.1:5432/service_db_test \
REDIS_URL=redis://:sOmE_sEcUrE_pAsS@127.0.0.1:6379 \
CACHE_STORE=redis \
cargo test --workspace -- --ignored --nocapture
```
