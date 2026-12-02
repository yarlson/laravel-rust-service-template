use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::SERVICE_NAME;

pub const PERMISSIONS_ADDED_TYPE: &str = "permissions.added";
pub const PERMISSIONS_REMOVED_TYPE: &str = "permissions.removed";
pub const USER_CREATED_TYPE: &str = "user.created";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageMetadata {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    #[serde(default = "default_service_name")]
    pub produced_by: String,
    #[serde(default = "default_service_name")]
    pub originated_from: String,
    #[serde(default)]
    pub correlation_id: Option<String>,
}

fn default_schema_version() -> String {
    "1.0.0".to_owned()
}

fn default_service_name() -> String {
    SERVICE_NAME.to_owned()
}

impl Default for MessageMetadata {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            produced_by: default_service_name(),
            originated_from: default_service_name(),
            correlation_id: Some(Uuid::now_v7().to_string()),
        }
    }
}

/// Wire-compatible message envelope matching `@message-queue-toolkit/core`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageEnvelope<T> {
    pub id: String,
    #[serde(rename = "type")]
    pub message_type: String,
    pub timestamp: String,
    #[serde(default)]
    pub metadata: MessageMetadata,
    pub payload: T,
}

impl<T> MessageEnvelope<T> {
    pub fn new(
        message_type: impl Into<String>,
        schema_version: impl Into<String>,
        payload: T,
    ) -> Self {
        let metadata =
            MessageMetadata { schema_version: schema_version.into(), ..Default::default() };

        Self {
            id: Uuid::now_v7().to_string(),
            message_type: message_type.into(),
            timestamp: Timestamp::now().to_string(),
            metadata,
            payload,
        }
    }

    pub fn correlation_id(&self) -> String {
        self.metadata.correlation_id.clone().unwrap_or_else(|| Uuid::now_v7().to_string())
    }

    /// Computes message lifetime in milliseconds from `timestamp` to now (if parseable).
    pub fn lifetime_ms(&self) -> Option<f64> {
        let sent_at: Timestamp = self.timestamp.parse().ok()?;
        let now = Timestamp::now();
        let diff_secs = now.duration_since(sent_at).as_secs_f64();
        Some((diff_secs * 1000.0).max(0.0))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsPayload {
    pub user_ids: Vec<String>,
    pub permissions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserCreatedPayload {
    pub user_id: String,
    pub name: String,
    pub email: String,
}
