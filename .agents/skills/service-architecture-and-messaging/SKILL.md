---
name: service-architecture-and-messaging
description: Guides changes to shared API contracts, public/internal API visibility, OpenAPI/Scalar docs, layered caching, BullMQ jobs, RabbitMQ consumers, and locate-only AWS SNS/SQS consumers in this microservice template. Use when modifying API contracts, OpenAPI specs, caches, background queues, or message consumers.
---

# Microservice Architecture & Messaging

## 1. Publishable API Contracts & Fail-Closed Visibility

- Keep all wire DTOs, error codes, and `OpenAPI` tag constants in `crates/api-contracts/` (`service-api-contracts`). Every public item must have doc comments (`#![deny(missing_docs)]`) and `#[serde(rename_all = "camelCase")]`.
- Caller visibility (`ApiAudience`) is resolved fail-closed from the `x-api-audience` header by `resolve_api_audience`:
  - Only the exact lowercase string `"internal"` resolves to `ApiAudience::Internal`; missing, capitalized, or unknown values resolve to `ApiAudience::Public`.
  - Protect internal-only routes with `require_internal_audience` (returns `404 NOT_FOUND`, never `403`, to avoid leaking route existence).
  - Always project response models through `User::into_dto(audience)` / `UserDto::for_audience(audience)` so internal fields (`internalNote`) are omitted on public responses.
- Keep `PublicApiDoc` and `InternalApiDoc` in `apps/service/src/infrastructure/docs.rs` synchronized with handler `#[utoipa::path]` macros. `StripInternalFieldsAddon` strips internal fields from the public schema; `/documentation/internal` is automatically omitted in production (`routes_for_production`).

## 2. Layered Caching (`UserLoader`)

`apps/service/src/modules/users/loader.rs` implements a three-tier cache:
- **L1:** In-memory `moka::future::Cache` (1,000 entries, 5-minute TTL).
- **L2:** Redis JSON cache (`layered-loader:users:<id>`, 1-hour TTL) when `CACHE_STORE=redis`.
- **L3:** Database lookup via `User::find`.
- **Cross-instance invalidation:** Writes/deletes call `loader.invalidate(user_id)` which evicts L1, deletes L2, and publishes on Redis channel `user-cache-notifications`. Each HTTP server boots a background Pub/Sub subscriber via `start_invalidation_listener()`.
- Always use `tokio::sync::watch::channel(false)` with `tokio::select! { biased; _ = shutdown_rx.changed() => break, ... }` (checking `*shutdown_rx.borrow()` before selecting) so consumer/listener shutdown never races or hangs.

## 3. Background Jobs & Messaging Consumers

| Pattern | Implementation | Location |
| --- | --- | --- |
| `BullMQ` worker & producer (`bullmq-official`) | Wire-compatible with Node.js `BullMQ` (`UserImportJob`); strongly typed `BullmqJobState` | `apps/service/src/modules/users/jobs/user_import.rs` |
| Distributed-lock periodic jobs | Exclusive release lock (`delete_old_users`), per-item TTL poison-pill lock (`process_log_files`), cooldown lock (`send_emails`) | `apps/service/src/modules/users/jobs/periodic.rs` |
| `RabbitMQ` topic publisher & consumer (`lapin`) | Durable `permissions` exchange -> `service_template.user_permissions`; returns `HandlerOutcome` (`Success`, `RetryLater`, `InvalidMessage`, `Failed`) | `apps/service/src/modules/users/consumers/permissions.rs` |
| Locate-only AWS SNS/SQS (`aws-sdk-sns` + `aws-sdk-sqs`) | Fails startup via `UserEventMessagingError` if topic, queue, or subscription does not pre-exist; updates `FilterPolicyScope: MessageBody` & `FilterPolicy` only | `apps/service/src/modules/users/consumers/user_events.rs` |
| Wire envelope | `@message-queue-toolkit/core`-compatible `MessageEnvelope<T>` with correlation ID & `lifetime_ms()` | `apps/service/src/infrastructure/messaging/envelope.rs` |

### Adding a New Consumer or Worker

1. Place the consumer/job inside its owning domain module (`apps/service/src/modules/<domain>/consumers/` or `jobs/`).
2. Run message/job handlers inside `app.scope(async move || { ... }).await` and set `laravel::context::add("correlation_id", ...)`.
3. Record processing duration and message lifetime via `MessageProcessingMetrics::register_processed_message(...)`.
4. Wire startup and graceful SIGTERM/SIGINT shutdown into `apps/service/src/console/workers.rs` (`consumers:work`).
5. Add a Docker integration test in `apps/service/tests/docker_integrations.rs` covering delivery, retry/failure behavior, and clean shutdown.
