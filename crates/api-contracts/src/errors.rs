use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

/// Error code emitted when a requested user does not exist.
pub const CODE_USER_NOT_FOUND: &str = "USER_NOT_FOUND";
/// Error code emitted when request validation fails.
pub const CODE_VALIDATION_ERROR: &str = "VALIDATION_ERROR";
/// Error code emitted when authentication fails.
pub const CODE_UNAUTHORIZED: &str = "UNAUTHORIZED";
/// Error code emitted when no route or resource matches the request.
pub const CODE_NOT_FOUND: &str = "NOT_FOUND";
/// Error code emitted for unexpected internal server failures.
pub const CODE_INTERNAL_SERVER_ERROR: &str = "INTERNAL_SERVER_ERROR";

/// Standard JSON error envelope matching `node-service-template` / `@lokalise/errors`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApiErrorPayload {
    /// Human-readable description of the error.
    pub message: String,
    /// Machine-readable error code.
    pub code: String,
    /// Compatibility alias mirroring `code` as `errorCode` in JSON.
    pub error_code: String,
    /// Optional structured metadata describing the failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl ApiErrorPayload {
    /// Creates a new error payload with matching `code` and `error_code` fields.
    ///
    /// # Examples
    ///
    /// ```
    /// use service_api_contracts::{ApiErrorPayload, CODE_UNAUTHORIZED};
    ///
    /// let payload = ApiErrorPayload::new(CODE_UNAUTHORIZED, "Missing token", None);
    /// assert_eq!(payload.code, CODE_UNAUTHORIZED);
    /// assert_eq!(payload.error_code, CODE_UNAUTHORIZED);
    /// assert_eq!(payload.message, "Missing token");
    /// ```
    #[must_use]
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        details: Option<Value>,
    ) -> Self {
        let code = code.into();
        Self { message: message.into(), error_code: code.clone(), code, details }
    }

    /// Creates a standardized `USER_NOT_FOUND` error payload with [`UserNotFoundDetails`].
    ///
    /// # Examples
    ///
    /// ```
    /// use service_api_contracts::{ApiErrorPayload, CODE_USER_NOT_FOUND};
    ///
    /// let payload = ApiErrorPayload::user_not_found("user-42");
    /// assert_eq!(payload.code, CODE_USER_NOT_FOUND);
    /// assert_eq!(payload.details.unwrap()["id"], "user-42");
    /// ```
    #[must_use]
    pub fn user_not_found(id: impl Into<String>) -> Self {
        let details = serde_json::to_value(UserNotFoundDetails { id: id.into() }).ok();
        Self::new(CODE_USER_NOT_FOUND, "User not found", details)
    }
}

/// Structured details included in a [`CODE_USER_NOT_FOUND`] error response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserNotFoundDetails {
    /// Identifier of the user that could not be found.
    pub id: String,
}

#[cfg(test)]
mod tests {
    use super::{ApiErrorPayload, CODE_USER_NOT_FOUND};

    #[test]
    fn user_not_found_populates_code_and_details() {
        let payload = ApiErrorPayload::user_not_found("u-123");
        assert_eq!(payload.code, CODE_USER_NOT_FOUND);
        assert_eq!(payload.error_code, CODE_USER_NOT_FOUND);
        assert_eq!(payload.message, "User not found");
        assert_eq!(payload.details, Some(serde_json::json!({ "id": "u-123" })));
    }
}
