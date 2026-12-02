use std::time::Instant;

use futures_util::StreamExt;
use lapin::options::{
    BasicAckOptions, BasicConsumeOptions, BasicNackOptions, BasicPublishOptions,
    ExchangeDeclareOptions, QueueBindOptions, QueueDeclareOptions,
};
use lapin::types::FieldTable;
use lapin::{BasicProperties, Channel, Connection, ConnectionProperties, ExchangeKind};
use laravel::Application;
use serde_json::Value;
use tokio::sync::watch;

use crate::config::AmqpConfig;
use crate::infrastructure::MessageProcessingMetrics;
use crate::infrastructure::messaging::{
    MessageEnvelope, PERMISSIONS_ADDED_TYPE, PERMISSIONS_REMOVED_TYPE, PermissionsPayload,
};
use crate::modules::users::{PermissionsService, UserService};

pub const PERMISSIONS_EXCHANGE: &str = "permissions";
pub const SERVICE_TEMPLATE_PERMISSIONS_QUEUE: &str = "service_template.user_permissions";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlerOutcome {
    Success,
    RetryLater,
    InvalidMessage,
    Failed,
}

/// AMQP topic publisher for `permissions` exchange (mirrors `PublisherManagerAdapter.ts`).
pub struct PermissionPublisher {
    _connection: Connection,
    channel: Channel,
}

impl PermissionPublisher {
    /// Connects to `RabbitMQ` and ensures the durable `permissions` topic exchange exists.
    ///
    /// # Errors
    ///
    /// Returns an error if the AMQP connection, channel creation, or exchange declaration fails.
    pub async fn connect(config: &AmqpConfig) -> laravel::Result<Self> {
        let connection =
            Connection::connect(&config.uri(), ConnectionProperties::default()).await?;
        let channel = connection.create_channel().await?;

        channel
            .exchange_declare(
                PERMISSIONS_EXCHANGE.into(),
                ExchangeKind::Topic,
                ExchangeDeclareOptions { durable: true, auto_delete: false, ..Default::default() },
                FieldTable::default(),
            )
            .await?;

        Ok(Self { _connection: connection, channel })
    }

    /// Publishes a `permissions.added` event and returns its generated envelope ID.
    ///
    /// # Errors
    ///
    /// Returns an error if serialization or AMQP publishing fails.
    pub async fn publish_added(&self, payload: PermissionsPayload) -> laravel::Result<String> {
        let envelope = MessageEnvelope::new(PERMISSIONS_ADDED_TYPE, "1.0.1", payload);
        self.publish_envelope(&envelope).await?;
        Ok(envelope.id)
    }

    /// Publishes a `permissions.removed` event and returns its generated envelope ID.
    ///
    /// # Errors
    ///
    /// Returns an error if serialization or AMQP publishing fails.
    pub async fn publish_removed(&self, payload: PermissionsPayload) -> laravel::Result<String> {
        let envelope = MessageEnvelope::new(PERMISSIONS_REMOVED_TYPE, "1.0.0", payload);
        self.publish_envelope(&envelope).await?;
        Ok(envelope.id)
    }

    /// Serializes `envelope` as JSON and publishes it with `envelope.message_type` as routing key.
    ///
    /// # Errors
    ///
    /// Returns an error if JSON serialization or AMQP publishing fails.
    pub async fn publish_envelope<T: serde::Serialize>(
        &self,
        envelope: &MessageEnvelope<T>,
    ) -> laravel::Result<()> {
        let body = serde_json::to_vec(envelope)?;
        self.publish_raw(&envelope.message_type, &body).await
    }

    /// Publishes a raw JSON payload to the `permissions` exchange.
    ///
    /// # Errors
    ///
    /// Returns an error if the broker rejects or fails to confirm the publication.
    pub async fn publish_raw(&self, routing_key: &str, body: &[u8]) -> laravel::Result<()> {
        self.channel
            .basic_publish(
                PERMISSIONS_EXCHANGE.into(),
                routing_key.into(),
                BasicPublishOptions::default(),
                body,
                BasicProperties::default().with_content_type("application/json".into()),
            )
            .await?
            .await?;
        Ok(())
    }
}

/// `RabbitMQ` topic consumer for `permissions` -> `service_template.user_permissions`
/// (mirrors `PermissionConsumer.ts` + `AddPermissionsHandler.ts` + `RemovePermissionsHandler.ts`).
pub struct PermissionConsumer {
    shutdown: watch::Sender<bool>,
    handle: tokio::task::JoinHandle<()>,
}

impl PermissionConsumer {
    /// Connects to `RabbitMQ`, declares/binds the permissions queue, and spawns the consumer loop.
    ///
    /// # Errors
    ///
    /// Returns an error if AMQP connection, topology setup, or consumer registration fails.
    pub async fn start(app: Application, config: &AmqpConfig) -> laravel::Result<Self> {
        let connection =
            Connection::connect(&config.uri(), ConnectionProperties::default()).await?;
        let channel = connection.create_channel().await?;

        channel
            .exchange_declare(
                PERMISSIONS_EXCHANGE.into(),
                ExchangeKind::Topic,
                ExchangeDeclareOptions { durable: true, auto_delete: false, ..Default::default() },
                FieldTable::default(),
            )
            .await?;

        channel
            .queue_declare(
                SERVICE_TEMPLATE_PERMISSIONS_QUEUE.into(),
                QueueDeclareOptions {
                    durable: true,
                    exclusive: false,
                    auto_delete: false,
                    ..Default::default()
                },
                FieldTable::default(),
            )
            .await?;

        for routing_key in [PERMISSIONS_ADDED_TYPE, PERMISSIONS_REMOVED_TYPE] {
            channel
                .queue_bind(
                    SERVICE_TEMPLATE_PERMISSIONS_QUEUE.into(),
                    PERMISSIONS_EXCHANGE.into(),
                    routing_key.into(),
                    QueueBindOptions::default(),
                    FieldTable::default(),
                )
                .await?;
        }

        let mut consumer = channel
            .basic_consume(
                SERVICE_TEMPLATE_PERMISSIONS_QUEUE.into(),
                "laravel-rust-permissions-consumer".into(),
                BasicConsumeOptions::default(),
                FieldTable::default(),
            )
            .await?;

        let (shutdown, mut shutdown_rx) = watch::channel(false);

        let handle = tokio::spawn(async move {
            let _keep_conn = connection;
            loop {
                if *shutdown_rx.borrow() {
                    break;
                }
                tokio::select! {
                    biased;
                    _ = shutdown_rx.changed() => break,
                    next = consumer.next() => {
                        let Some(delivery_result) = next else {
                            break;
                        };
                        let Ok(mut delivery) = delivery_result else {
                            continue;
                        };

                        let payload_bytes = std::mem::take(&mut delivery.data);
                        let outcome = app
                            .scope(async move || handle_permission_delivery(&payload_bytes).await)
                            .await;

                        match outcome {
                            HandlerOutcome::Success | HandlerOutcome::InvalidMessage => {
                                let _ = delivery.ack(BasicAckOptions::default()).await;
                            }
                            HandlerOutcome::RetryLater => {
                                // Small pause to avoid hot-spinning when users are created asynchronously.
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                let _ = delivery
                                    .nack(BasicNackOptions {
                                        requeue: true,
                                        ..Default::default()
                                    })
                                    .await;
                            }
                            HandlerOutcome::Failed => {
                                let _ = delivery
                                    .nack(BasicNackOptions {
                                        requeue: false,
                                        ..Default::default()
                                    })
                                    .await;
                            }
                        }
                    }
                }
            }
        });

        Ok(Self { shutdown, handle })
    }

    pub async fn stop(self) {
        let _ = self.shutdown.send(true);
        let _ = self.handle.await;
    }
}

/// Processes a single raw `RabbitMQ` delivery inside an active Laravel application scope.
pub async fn handle_permission_delivery(data: &[u8]) -> HandlerOutcome {
    let started = Instant::now();
    let metrics = laravel::resolve::<MessageProcessingMetrics>().await.ok();

    let raw: Value = match serde_json::from_slice(data) {
        Ok(value) => value,
        Err(err) => {
            tracing::warn!(%err, "Discarding unparseable AMQP message");
            return HandlerOutcome::InvalidMessage;
        }
    };

    let msg_type = raw.get("type").and_then(Value::as_str).unwrap_or("unknown").to_owned();

    let (outcome, lifetime_ms) = match msg_type.as_str() {
        PERMISSIONS_ADDED_TYPE => {
            match serde_json::from_value::<MessageEnvelope<PermissionsPayload>>(raw) {
                Ok(envelope) => {
                    let lifetime = envelope.lifetime_ms();
                    if envelope.payload.permissions.is_empty() {
                        tracing::warn!(message_id = %envelope.id, "Empty permissions array");
                        (HandlerOutcome::InvalidMessage, lifetime)
                    } else {
                        laravel::context::add("correlation_id", envelope.correlation_id());
                        let outcome = handle_permissions_added(envelope.payload).await;
                        (outcome, lifetime)
                    }
                }
                Err(err) => {
                    tracing::warn!(%err, "Invalid permissions.added message schema");
                    (HandlerOutcome::InvalidMessage, None)
                }
            }
        }
        PERMISSIONS_REMOVED_TYPE => {
            tracing::error!("permissions.removed handler is not implemented yet");
            (HandlerOutcome::Failed, None)
        }
        other => {
            tracing::warn!(message_type = other, "Unsupported AMQP message type");
            (HandlerOutcome::InvalidMessage, None)
        }
    };

    if let Some(metrics) = metrics {
        let result_label = match outcome {
            HandlerOutcome::Success => "success",
            HandlerOutcome::RetryLater => "retryLater",
            HandlerOutcome::InvalidMessage => "invalid",
            HandlerOutcome::Failed => "error",
        };
        metrics.register_processed_message(
            SERVICE_TEMPLATE_PERMISSIONS_QUEUE,
            &msg_type,
            result_label,
            started.elapsed().as_secs_f64() * 1000.0,
            lifetime_ms,
        );
    }

    outcome
}

async fn handle_permissions_added(payload: PermissionsPayload) -> HandlerOutcome {
    let Ok(user_service) = laravel::resolve::<UserService>().await else {
        return HandlerOutcome::Failed;
    };
    let Ok(permissions_service) = laravel::resolve::<PermissionsService>().await else {
        return HandlerOutcome::Failed;
    };

    let users = match user_service.get_users(&payload.user_ids).await {
        Ok(users) => users,
        Err(err) => {
            tracing::error!(%err, "Failed to resolve users in permissions.added handler");
            return HandlerOutcome::Failed;
        }
    };

    // Match AddPermissionsHandler.ts: if any user doesn't exist yet, retry later!
    if users.len() < payload.user_ids.len() {
        tracing::info!(
            expected = payload.user_ids.len(),
            found = users.len(),
            "Not all users exist yet; requesting retryLater"
        );
        return HandlerOutcome::RetryLater;
    }

    for user in users {
        permissions_service.set_permissions(user.id.to_string(), payload.permissions.clone());
    }

    HandlerOutcome::Success
}
