---
name: writing-laravel-rust-apps
description: Builds and refactors Laravel for Rust microservice code using the installed framework's Markdown documentation, domain-modular layout, resource-oriented handlers, and strict Rust best practices. Use when adding features, domain modules, routes, handlers, models, migrations, validation, jobs, scheduling, console commands, or any backend Rust code.
---

# Writing Laravel for Rust Microservice Code

## 1. Consult the Installed Framework Docs

The `laravel-rust` crate bundles the complete Markdown documentation for the exact version this workspace depends on. Always check the relevant guide before using or changing a framework API—never guess from Laravel PHP or other Rust frameworks.

Locate the docs directory for this project:

```sh
.agents/skills/writing-laravel-rust-apps/scripts/docs-path.sh
```

Start with `<docs>/documentation.md` for the full table of contents, or open the guide you need directly:

| Topic | Guide |
| --- | --- |
| App layout, config, prelude | `structure.md`, `configuration.md`, `prelude.md` |
| Routing, handlers, middleware, requests, responses | `routing.md`, `handlers.md`, `middleware.md`, `requests.md`, `responses.md`, `urls.md` |
| Validation & errors | `validation.md`, `errors.md` |
| Models, relationships, factories, queries, migrations | `models.md`, `model-relationships.md`, `factories.md`, `queries.md`, `migrations.md`, `pagination.md` |
| Auth, container & DI | `authentication.md`, `authorization.md`, `container.md` |
| Queues, events, scheduling, workflows | `queues.md`, `events.md`, `scheduling.md`, `workflows.md` |
| Cache, Redis, storage, HTTP client, rate limiting | `cache.md`, `redis.md`, `filesystem.md`, `http-client.md`, `rate-limiting.md` |
| Time, strings, console commands, observability | `time.md`, `strings.md`, `console.md`, `logging.md` |
| Testing | `testing.md` |

## 2. Domain-Modular Organization & Rust Craftsmanship

This repository uses a Cargo workspace with a **domain-modular** layout inside `apps/service`:

### Where Things Live

| Responsibility | Location |
| --- | --- |
| Shared DTOs, `ApiAudience`, `ApiErrorPayload`, `OpenAPI` tags | `crates/api-contracts/src/` (`service-api-contracts`) |
| Application bootstrap, migrations, ticks, boot hooks | `apps/service/src/app.rs` |
| Typed environment configuration sections (`#[derive(Section)]`) | `apps/service/src/config/` |
| Root router wiring operational, docs, and JWT-protected routes | `apps/service/src/modules/mod.rs` |
| Domain module (models+factories, errors, handlers, routes, service, loader, jobs, consumers) | `apps/service/src/modules/<domain>/` |
| HTTP middleware, error rendering, healthchecks, Prometheus metrics, `OpenAPI`/Scalar, messaging envelopes, vendors | `apps/service/src/infrastructure/` |
| Outgoing third-party HTTP API clients | `apps/service/src/integrations/` |
| CLI commands & scheduled task registrations | `apps/service/src/console/` (`mod.rs` holds `#[schedule::tasks]`) |
| Forward-only Rust migrations | `apps/service/database/migrations/` |
| Isolated test harness configuration | `apps/service/src/testing.rs` |
| Feature, CLI, mocking, and Docker integration tests | `apps/service/tests/` |

### Code & Safety Rules

- **Match sibling modules first.** Inspect `apps/service/src/modules/users/` before introducing a new domain module.
- **No panics in production paths.** Root `Cargo.toml` enables `clippy::unwrap_used`, `clippy::expect_used`, `clippy::pedantic`, `clippy::perf`, `clippy::redundant_clone`, and `unreachable_pub`:
  - Propagate typed `thiserror::Error` enums (implementing `laravel::errors::Status` for HTTP domain errors).
  - Recover from `RwLock`/`Mutex` poisoning via `.unwrap_or_else(PoisonError::into_inner)`.
  - Never silence warnings with `#[allow(dead_code)]`; remove dead code or use `#[expect(..., reason = "...")]` when an exception is genuinely unavoidable.
- **Borrow and move instead of cloning.** Prefer `&str` / `&[T]` inputs, move owned models into DTOs (`User::into_dto`), use `Cow<'_, str>` when data is conditionally owned, and use `metrics::SharedString` when recording repeated metric labels.
- **Encode invariants in types.** Prefer enums (like `BullmqJobState`, `ApiAudience`) over stringly-typed parameters.
- **Document public APIs cleanly.** Add `# Errors` sections on public fallible functions, add `#[must_use]` on pure constructors/accessors, and keep `crates/api-contracts` 100% documented (`#![deny(missing_docs)]`) with runnable doc-tests.
- **Use comments sparingly.** Let domain names and small cohesive functions explain what the code does; reserve `//` comments for non-obvious *why* invariants.
- **Keep a model and its factory in the same file** (e.g., `apps/service/src/modules/users/models.rs`, `apps/service/src/modules/posts/model.rs`).

## 3. Resource-Oriented, Lean Handlers

Keep handlers under `apps/service/src/modules/<domain>/handlers.rs` thin and resource-oriented (`index`, `store`, `show`, `update`, `destroy`), with `#[utoipa::path(...)]` annotations kept in sync with `crates/api-contracts`:

1. Extract dependencies via handler arguments: `service: Inject<UserService>`, `Params(user_id): Params<String>`, and `Valid(input): Valid<StoreUserInput>` as the **last** argument (because `Valid<T>` consumes the request body).
2. Always annotate `#[laravel::input]` structs with `#[validate(anyone)]`, `#[validate(authenticated)]`, or an explicit authorization hook.
3. Read caller visibility via `current_audience()` and convert models via `.into_dto(audience)` so internal fields never leak to public callers.
4. Keep business logic and caching inside the domain service (`service.rs` / `loader.rs`) and register module routes in `routes.rs`.

## 4. Framework & Container Idioms

- Keep `[lib] name = "app"` in `apps/service/Cargo.toml`; integration tests import from `app::*`.
- `Inject<T>` converts into `Arc<T>` via `.into()`.
- `#[singleton(as = dyn Trait)]` must return a concrete type implementing `Trait` (use an enum wrapper like `ConfiguredAmplitude` when switching implementations by config).
- Always read wall-clock time via `laravel::now()` (never `SystemTime::now()`) and express durations with readable helpers like `10.seconds()`, `60.seconds()`, or `Duration::from_mins(5)`.
- Keep scheduled callbacks thin in `apps/service/src/console/mod.rs`: delegate to plain async functions (e.g., `delete_old_users`, `process_log_files`, `send_emails`) so they can be tested directly without invoking the scheduler.
- Read environment variables through `#[derive(Section)]` structs in `apps/service/src/config/`, never scattered `std::env::var` calls in handlers.
- Verify changes before committing:
  ```sh
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
  RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
  cargo test --workspace --locked
  ```
