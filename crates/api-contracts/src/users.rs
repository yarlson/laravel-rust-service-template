use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::ApiAudience;

/// Internal API representation of a user (includes `internalNote`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    /// Unique identifier of the user (`UUIDv7`).
    pub id: String,
    /// Display name of the user.
    pub name: String,
    /// Age of the user in years, if known.
    pub age: Option<i32>,
    /// Email address of the user.
    pub email: String,
    /// Internal-only note about the user; stripped on public API responses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_note: Option<String>,
}

impl UserDto {
    /// Strips internal-only fields when serving a public audience.
    #[must_use]
    pub fn for_audience(mut self, audience: ApiAudience) -> Self {
        if !audience.is_internal() {
            self.internal_note = None;
        }
        self
    }

    /// Drops internal-only fields and converts this DTO into a [`PublicUserDto`].
    #[must_use]
    pub fn into_public(self) -> PublicUserDto {
        self.into()
    }
}

impl From<UserDto> for PublicUserDto {
    fn from(user: UserDto) -> Self {
        Self { id: user.id, name: user.name, age: user.age, email: user.email }
    }
}

/// Public `OpenAPI` schema for a user (omits internal-only fields such as `internalNote`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = User)]
#[serde(rename_all = "camelCase")]
pub struct PublicUserDto {
    /// Unique identifier of the user (`UUIDv7`).
    pub id: String,
    /// Display name of the user.
    pub name: String,
    /// Age of the user in years, if known.
    pub age: Option<i32>,
    /// Email address of the user.
    pub email: String,
}

/// Request payload for creating a user (`POST /users`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateUserRequestBody {
    /// Display name of the user.
    pub name: String,
    /// Age of the user in years, if known.
    #[serde(default)]
    pub age: Option<i32>,
    /// Email address of the user.
    pub email: String,
    /// Internal-only note about the user.
    pub internal_note: String,
}

/// Response envelope for `POST /users`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateUserResponseBody {
    /// Created user payload.
    pub data: UserDto,
}

/// Response envelope for `GET /users/{userId}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetUserResponseBody {
    /// Resolved user payload.
    pub data: UserDto,
}

/// Request payload for partially updating a user (`PATCH /users/{userId}`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUserRequestBody {
    /// New display name for the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New email address for the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

/// Request payload for internal batch lookup (`POST /internal/users/get-by-ids`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetUsersByIdsRequestBody {
    /// Non-empty list of user identifiers to resolve.
    pub user_ids: Vec<String>,
}

/// Response envelope for `POST /internal/users/get-by-ids`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetUsersByIdsResponseBody {
    /// Resolved users matching the requested identifiers.
    pub data: Vec<UserDto>,
}

#[cfg(test)]
mod tests {
    use super::{PublicUserDto, UserDto};
    use crate::ApiAudience;

    fn sample_user() -> UserDto {
        UserDto {
            id: "01950000-0000-7000-8000-000000000001".to_owned(),
            name: "Alice".to_owned(),
            age: Some(30),
            email: "alice@example.com".to_owned(),
            internal_note: Some("secret".to_owned()),
        }
    }

    #[test]
    fn for_audience_strips_internal_note_for_public_callers() {
        let public = sample_user().for_audience(ApiAudience::Public);
        assert!(public.internal_note.is_none());
    }

    #[test]
    fn for_audience_preserves_internal_note_for_internal_callers() {
        let internal = sample_user().for_audience(ApiAudience::Internal);
        assert_eq!(internal.internal_note.as_deref(), Some("secret"));
    }

    #[test]
    fn into_public_drops_internal_note() {
        let public: PublicUserDto = sample_user().into_public();
        assert_eq!(public.id, "01950000-0000-7000-8000-000000000001");
        assert_eq!(public.name, "Alice");
    }
}
