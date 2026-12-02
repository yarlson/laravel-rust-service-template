use std::borrow::Cow;
use std::sync::Arc;
use std::time::Instant;

use aws_sdk_sns::Client as SnsClient;
use aws_sdk_sqs::Client as SqsClient;
use aws_sdk_sqs::types::QueueAttributeName;
use laravel::Application;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::watch;

use crate::infrastructure::MessageProcessingMetrics;
use crate::infrastructure::messaging::{MessageEnvelope, USER_CREATED_TYPE, UserCreatedPayload};

pub const USER_EVENTS_TOPIC: &str = "user-events";
pub const SERVICE_TEMPLATE_USER_EVENTS_QUEUE: &str = "service_template.user_events";

/// Structured errors returned when locating, configuring, or publishing to AWS SNS/SQS resources.
#[derive(Debug, thiserror::Error)]
pub enum UserEventMessagingError {
    #[error("failed to publish to SNS topic: {0}")]
    SnsPublish(String),
    #[error("failed to list SNS topics: {0}")]
    ListTopics(String),
    #[error("locate-only SNS topic `{0}` does not exist")]
    TopicNotFound(String),
    #[error("locate-only SQS queue `{queue_name}` not found: {reason}")]
    QueueLookup { queue_name: String, reason: String },
    #[error("SQS queue `{0}` has no URL")]
    MissingQueueUrl(String),
    #[error("failed to fetch SQS queue attributes for `{queue_name}`: {reason}")]
    QueueAttributes { queue_name: String, reason: String },
    #[error("missing QueueArn for `{0}`")]
    MissingQueueArn(String),
    #[error("failed to list SNS subscriptions: {0}")]
    ListSubscriptions(String),
    #[error("locate-only SNS subscription for `{queue_arn}` on `{topic_arn}` does not exist")]
    SubscriptionNotFound { topic_arn: String, queue_arn: String },
    #[error("failed to set SNS subscription attribute `{attribute}`: {reason}")]
    SetSubscriptionAttribute { attribute: &'static str, reason: String },
}

/// SNS publisher for `user-events` topic.
pub struct UserEventPublisher {
    sns: SnsClient,
    topic_arn: String,
}

impl UserEventPublisher {
    /// Locates an existing SNS topic by name without creating it.
    ///
    /// # Errors
    ///
    /// Returns [`UserEventMessagingError`] if listing topics fails or the topic does not exist.
    pub async fn locate(sns: SnsClient, topic_name: &str) -> laravel::Result<Self> {
        let topic_arn = find_topic_arn(&sns, topic_name).await?;
        Ok(Self { sns, topic_arn })
    }

    /// Publishes a `user.created` event envelope to the located SNS topic.
    ///
    /// # Errors
    ///
    /// Returns an error if JSON serialization or the SNS publish request fails.
    pub async fn publish_user_created(
        &self,
        payload: UserCreatedPayload,
    ) -> laravel::Result<String> {
        let envelope = MessageEnvelope::new(USER_CREATED_TYPE, "1.0.0", payload);
        let body = serde_json::to_string(&envelope)?;

        self.sns
            .publish()
            .topic_arn(&self.topic_arn)
            .message(body)
            .send()
            .await
            .map_err(|err| UserEventMessagingError::SnsPublish(err.to_string()))?;

        Ok(envelope.id)
    }

    #[must_use]
    pub fn topic_arn(&self) -> &str {
        &self.topic_arn
    }
}

/// Locate-only AWS SNS -> SQS consumer (mirrors `AbstractSnsSqsConsumer.ts` & `UserEventConsumer.ts`).
/// Fails startup if the topic, queue, or subscription does not already exist; only writes the
/// `FilterPolicy` + `FilterPolicyScope: "MessageBody"` on the existing subscription.
pub struct UserEventConsumer {
    shutdown: watch::Sender<bool>,
    handle: tokio::task::JoinHandle<()>,
    queue_url: String,
    subscription_arn: String,
}

impl UserEventConsumer {
    /// Locates existing SNS/SQS resources, applies the message-body filter policy, and starts
    /// polling for `user.created` events.
    ///
    /// # Errors
    ///
    /// Returns [`UserEventMessagingError`] if the topic, queue, or subscription does not already
    /// exist, or if configuring the SNS subscription filter policy fails.
    pub async fn start(
        app: Application,
        sns: SnsClient,
        sqs: SqsClient,
        topic_name: &str,
        queue_name: &str,
        on_event: Option<Arc<dyn Fn(UserCreatedPayload) + Send + Sync>>,
    ) -> laravel::Result<Self> {
        let topic_arn = find_topic_arn(&sns, topic_name).await?;

        let queue_url = sqs
            .get_queue_url()
            .queue_name(queue_name)
            .send()
            .await
            .map_err(|err| UserEventMessagingError::QueueLookup {
                queue_name: queue_name.to_owned(),
                reason: err.to_string(),
            })?
            .queue_url
            .ok_or_else(|| UserEventMessagingError::MissingQueueUrl(queue_name.to_owned()))?;

        let queue_arn = sqs
            .get_queue_attributes()
            .queue_url(&queue_url)
            .attribute_names(QueueAttributeName::QueueArn)
            .send()
            .await
            .map_err(|err| UserEventMessagingError::QueueAttributes {
                queue_name: queue_name.to_owned(),
                reason: err.to_string(),
            })?
            .attributes
            .and_then(|mut attrs| attrs.remove(&QueueAttributeName::QueueArn))
            .ok_or_else(|| UserEventMessagingError::MissingQueueArn(queue_name.to_owned()))?;

        let subscription_arn = find_subscription_arn(&sns, &topic_arn, &queue_arn).await?;

        let filter_policy = json!({ "type": [USER_CREATED_TYPE] }).to_string();
        sns.set_subscription_attributes()
            .subscription_arn(&subscription_arn)
            .attribute_name("FilterPolicyScope")
            .attribute_value("MessageBody")
            .send()
            .await
            .map_err(|err| UserEventMessagingError::SetSubscriptionAttribute {
                attribute: "FilterPolicyScope",
                reason: err.to_string(),
            })?;

        sns.set_subscription_attributes()
            .subscription_arn(&subscription_arn)
            .attribute_name("FilterPolicy")
            .attribute_value(&filter_policy)
            .send()
            .await
            .map_err(|err| UserEventMessagingError::SetSubscriptionAttribute {
                attribute: "FilterPolicy",
                reason: err.to_string(),
            })?;

        let (shutdown, mut shutdown_rx) = watch::channel(false);
        let poll_queue_url = queue_url.clone();

        let handle = tokio::spawn(async move {
            loop {
                if *shutdown_rx.borrow() {
                    break;
                }
                tokio::select! {
                    biased;
                    _ = shutdown_rx.changed() => break,
                    received = sqs
                        .receive_message()
                        .queue_url(&poll_queue_url)
                        .max_number_of_messages(10)
                        .wait_time_seconds(1)
                        .send() => {
                        let Ok(output) = received else {
                            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                            continue;
                        };

                        for message in output.messages.unwrap_or_default() {
                            let Some(body) = message.body else {
                                continue;
                            };

                            let callback = on_event.clone();
                            let processed = app
                                .scope(async move || handle_sqs_message(&body, callback.as_ref()).await)
                                .await;

                            if processed && let Some(receipt) = message.receipt_handle {
                                let _ = sqs
                                    .delete_message()
                                    .queue_url(&poll_queue_url)
                                    .receipt_handle(receipt)
                                    .send()
                                    .await;
                            }
                        }
                    }
                }
            }
        });

        Ok(Self { shutdown, handle, queue_url, subscription_arn })
    }

    #[must_use]
    pub fn queue_url(&self) -> &str {
        &self.queue_url
    }

    #[must_use]
    pub fn subscription_arn(&self) -> &str {
        &self.subscription_arn
    }

    pub async fn stop(self) {
        let _ = self.shutdown.send(true);
        let _ = self.handle.await;
    }
}

#[derive(Deserialize)]
struct SnsWrapper {
    #[serde(rename = "Message")]
    message: String,
}

async fn handle_sqs_message(
    raw_body: &str,
    on_event: Option<&Arc<dyn Fn(UserCreatedPayload) + Send + Sync>>,
) -> bool {
    let started = Instant::now();
    let metrics = laravel::resolve::<MessageProcessingMetrics>().await.ok();

    // Support both SNS-wrapped payloads (`{ "Message": "..." }`) and raw delivery.
    let inner_json: Cow<'_, str> = match serde_json::from_str::<SnsWrapper>(raw_body) {
        Ok(wrapper) => Cow::Owned(wrapper.message),
        Err(_) => Cow::Borrowed(raw_body),
    };

    let envelope: MessageEnvelope<UserCreatedPayload> = match serde_json::from_str(&inner_json) {
        Ok(env) => env,
        Err(err) => {
            tracing::warn!(%err, "Discarding invalid SQS user event payload");
            return true;
        }
    };

    if envelope.message_type != USER_CREATED_TYPE {
        tracing::debug!(message_type = %envelope.message_type, "Ignoring unmatched user event");
        return true;
    }

    laravel::context::add("correlation_id", envelope.correlation_id());
    tracing::info!(
        user.id = %envelope.payload.user_id,
        "Received user.created event"
    );

    let lifetime_ms = envelope.lifetime_ms();
    if let Some(callback) = on_event {
        callback(envelope.payload);
    }

    if let Some(metrics) = metrics {
        metrics.register_processed_message(
            SERVICE_TEMPLATE_USER_EVENTS_QUEUE,
            USER_CREATED_TYPE,
            "success",
            started.elapsed().as_secs_f64() * 1000.0,
            lifetime_ms,
        );
    }

    true
}

async fn find_topic_arn(
    sns: &SnsClient,
    topic_name: &str,
) -> Result<String, UserEventMessagingError> {
    let suffix = format!(":{topic_name}");
    let mut next_token: Option<String> = None;

    loop {
        let mut req = sns.list_topics();
        if let Some(ref token) = next_token {
            req = req.next_token(token);
        }

        let output =
            req.send().await.map_err(|err| UserEventMessagingError::ListTopics(err.to_string()))?;

        for topic in output.topics.unwrap_or_default() {
            if let Some(arn) = topic.topic_arn
                && arn.ends_with(&suffix)
            {
                return Ok(arn);
            }
        }

        next_token = output.next_token;
        if next_token.is_none() {
            break;
        }
    }

    Err(UserEventMessagingError::TopicNotFound(topic_name.to_owned()))
}

async fn find_subscription_arn(
    sns: &SnsClient,
    topic_arn: &str,
    queue_arn: &str,
) -> Result<String, UserEventMessagingError> {
    let mut next_token: Option<String> = None;

    loop {
        let mut req = sns.list_subscriptions_by_topic().topic_arn(topic_arn);
        if let Some(ref token) = next_token {
            req = req.next_token(token);
        }

        let output = req
            .send()
            .await
            .map_err(|err| UserEventMessagingError::ListSubscriptions(err.to_string()))?;

        for sub in output.subscriptions.unwrap_or_default() {
            if sub.endpoint.as_deref() == Some(queue_arn)
                && let Some(arn) = sub.subscription_arn
            {
                return Ok(arn);
            }
        }

        next_token = output.next_token;
        if next_token.is_none() {
            break;
        }
    }

    Err(UserEventMessagingError::SubscriptionNotFound {
        topic_arn: topic_arn.to_owned(),
        queue_arn: queue_arn.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::UserEventMessagingError;

    #[test]
    fn error_messages_describe_locate_only_failures() {
        let missing_topic = UserEventMessagingError::TopicNotFound("user-events".to_owned());
        assert_eq!(missing_topic.to_string(), "locate-only SNS topic `user-events` does not exist");

        let missing_sub = UserEventMessagingError::SubscriptionNotFound {
            topic_arn: "arn:aws:sns:eu-central-1:000:user-events".to_owned(),
            queue_arn: "arn:aws:sqs:eu-central-1:000:queue".to_owned(),
        };
        assert!(missing_sub.to_string().contains("locate-only SNS subscription"));
    }
}
