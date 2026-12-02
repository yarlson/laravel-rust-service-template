#![deny(missing_docs)]

//! Publishable HTTP API contracts, domain DTOs, error payloads, and `OpenAPI` constants
//! shared between `laravel-rust-service-template` and external consumers.
//!
//! # Examples
//!
//! Project a [`UserDto`] according to the caller's [`ApiAudience`]:
//!
//! ```
//! use service_api_contracts::{ApiAudience, UserDto};
//!
//! let user = UserDto {
//!     id: "01950000-0000-7000-8000-000000000001".to_owned(),
//!     name: "Alice".to_owned(),
//!     age: Some(31),
//!     email: "alice@example.com".to_owned(),
//!     internal_note: Some("vip-tier-1".to_owned()),
//! };
//!
//! let public = user.clone().for_audience(ApiAudience::Public);
//! assert!(public.internal_note.is_none());
//!
//! let internal = user.for_audience(ApiAudience::Internal);
//! assert_eq!(internal.internal_note.as_deref(), Some("vip-tier-1"));
//! ```

/// Request audience parsing and header constants.
pub mod audience;
/// Standard JSON error payloads and machine-readable error codes.
pub mod errors;
/// Shared `OpenAPI` tag metadata.
pub mod open_api;
/// User resource request and response DTOs.
pub mod users;

pub use audience::{API_AUDIENCE_HEADER, ApiAudience};
pub use errors::{
    ApiErrorPayload, CODE_INTERNAL_SERVER_ERROR, CODE_NOT_FOUND, CODE_UNAUTHORIZED,
    CODE_USER_NOT_FOUND, CODE_VALIDATION_ERROR, UserNotFoundDetails,
};
pub use open_api::{USER_TAG_DESCRIPTION, USER_TAG_NAME};
pub use users::{
    CreateUserRequestBody, CreateUserResponseBody, GetUserResponseBody, GetUsersByIdsRequestBody,
    GetUsersByIdsResponseBody, PublicUserDto, UpdateUserRequestBody, UserDto,
};
