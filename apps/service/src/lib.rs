//! Domain-modular Laravel for Rust microservice template.
//!
//! Layout:
//! - [`config`] — strongly typed environment configuration sections.
//! - [`infrastructure`] — HTTP middleware, error rendering, healthchecks, Prometheus metrics,
//!   `OpenAPI`/Scalar docs, messaging envelopes, and vendor integrations.
//! - [`integrations`] — outgoing HTTP clients (e.g. `FakeStoreApiClient`).
//! - [`modules`] — domain-oriented modules (`users`, `posts`) owning their models, services,
//!   loaders, HTTP handlers, routes, `BullMQ`/periodic jobs, and AMQP/SNS+SQS consumers.
//! - [`console`] — CLI commands and scheduled task definitions.

mod app;
/// Typed application configuration sections.
pub mod config;
/// CLI commands and cron/periodic schedule definitions.
pub mod console;
/// Cross-cutting HTTP, observability, messaging, and vendor infrastructure.
pub mod infrastructure;
/// Outgoing external HTTP API integrations.
pub mod integrations;
/// Domain modules organized by business capability.
pub mod modules;
/// Isolated test harness helpers.
pub mod testing;

pub use app::{configure, create};
