use laravel::errors::Status;
use laravel::prelude::*;
use serde_json::{Value, json};
use service_api_contracts::{
    ApiErrorPayload, CODE_INTERNAL_SERVER_ERROR, CODE_NOT_FOUND, CODE_UNAUTHORIZED,
    CODE_VALIDATION_ERROR,
};

use crate::modules::users::UserNotFoundError;

#[derive(Debug, thiserror::Error, Status)]
#[error("{message}")]
#[status(401)]
pub struct UnauthorizedError {
    pub message: String,
}

impl UnauthorizedError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into() }
    }
}

#[derive(Debug, thiserror::Error, Status)]
#[error("{message}")]
#[status(400)]
pub struct BadRequestError {
    pub message: String,
    pub details: Option<Value>,
}

impl BadRequestError {
    pub fn validation(message: impl Into<String>, details: Value) -> Self {
        Self { message: message.into(), details: Some(details) }
    }
}

#[derive(Debug, thiserror::Error, Status)]
#[error("Resource not found")]
#[status(404)]
pub struct RouteNotFoundError;

/// Configures global error rendering and reporting in `Application::configure().with_errors(...)`.
pub fn configure_errors(errors: &mut laravel::errors::Errors) {
    errors.render(|error: &UserNotFoundError, _request, status| {
        let payload = ApiErrorPayload::user_not_found(&error.id);
        Some((status, Json(payload)).into_response())
    });

    errors.render(|error: &UnauthorizedError, _request, status| {
        let payload = ApiErrorPayload::new(CODE_UNAUTHORIZED, &error.message, None);
        Some((status, Json(payload)).into_response())
    });

    errors.render(|error: &BadRequestError, _request, status| {
        let payload =
            ApiErrorPayload::new(CODE_VALIDATION_ERROR, &error.message, error.details.clone());
        Some((status, Json(payload)).into_response())
    });

    errors.render(|_error: &RouteNotFoundError, _request, status| {
        let payload = ApiErrorPayload::new(CODE_NOT_FOUND, "Not Found", None);
        Some((status, Json(payload)).into_response())
    });

    errors.render(|error: &laravel::validation::InvalidInput, _request, _status| {
        let payload = ApiErrorPayload::new(
            CODE_VALIDATION_ERROR,
            "Invalid params",
            Some(json!({ "errors": error.errors() })),
        );
        Some((StatusCode::BAD_REQUEST, Json(payload)).into_response())
    });

    errors.respond(|response, error, request| {
        let status = response.status();
        if status.is_server_error() && !error.is::<UserNotFoundError>() {
            let debug = laravel::config().app.debug;
            let message = if debug && request.header("x-force-prod-error").is_none() {
                error.to_string()
            } else {
                "Internal server error".to_owned()
            };
            let payload = ApiErrorPayload::new(CODE_INTERNAL_SERVER_ERROR, message, None);
            return (status, Json(payload)).into_response();
        }
        response
    });
}
