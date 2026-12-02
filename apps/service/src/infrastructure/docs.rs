use laravel::config::Section;
use laravel::prelude::*;
use service_api_contracts::{
    ApiErrorPayload, CreateUserRequestBody, CreateUserResponseBody, GetUserResponseBody,
    GetUsersByIdsRequestBody, GetUsersByIdsResponseBody, PublicUserDto, USER_TAG_DESCRIPTION,
    USER_TAG_NAME, UpdateUserRequestBody, UserDto, UserNotFoundDetails,
};
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::openapi::{OpenApi as OpenApiSpec, Server};
use utoipa::{Modify, OpenApi};
use utoipa_scalar::Scalar;

use crate::config::ServiceConfig;
use crate::modules::users::handlers as users;

struct BearerAuthAddon;

impl Modify for BearerAuthAddon {
    fn modify(&self, openapi: &mut OpenApiSpec) {
        let components = openapi.components.get_or_insert_default();
        components.add_security_scheme(
            "bearerAuth",
            SecurityScheme::Http(
                HttpBuilder::new().scheme(HttpAuthScheme::Bearer).bearer_format("JWT").build(),
            ),
        );
    }
}

/// Strips internal-only properties (such as `internalNote`) from the public `OpenAPI` document.
struct StripInternalFieldsAddon;

impl Modify for StripInternalFieldsAddon {
    fn modify(&self, openapi: &mut OpenApiSpec) {
        if let Some(ref mut components) = openapi.components
            && let Some(utoipa::openapi::RefOr::T(utoipa::openapi::Schema::Object(obj))) =
                components.schemas.get_mut("UserDto")
        {
            obj.properties.remove("internalNote");
            obj.required.retain(|field| field != "internalNote");
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "SampleApi",
        description = "Sample backend service",
        version = "1.0.0"
    ),
    tags(
        (name = USER_TAG_NAME, description = USER_TAG_DESCRIPTION)
    ),
    paths(
        users::store,
        users::show,
        users::update,
        users::destroy,
    ),
    components(
        schemas(
            PublicUserDto,
            UserDto,
            CreateUserRequestBody,
            CreateUserResponseBody,
            GetUserResponseBody,
            UpdateUserRequestBody,
            ApiErrorPayload,
            UserNotFoundDetails,
        )
    ),
    modifiers(&BearerAuthAddon, &StripInternalFieldsAddon)
)]
pub struct PublicApiDoc;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "SampleApi (Internal)",
        description = "Sample backend service — internal surface",
        version = "1.0.0"
    ),
    tags(
        (name = USER_TAG_NAME, description = USER_TAG_DESCRIPTION)
    ),
    paths(
        users::store,
        users::show,
        users::update,
        users::destroy,
        users::get_by_ids,
    ),
    components(
        schemas(
            PublicUserDto,
            UserDto,
            CreateUserRequestBody,
            CreateUserResponseBody,
            GetUserResponseBody,
            UpdateUserRequestBody,
            GetUsersByIdsRequestBody,
            GetUsersByIdsResponseBody,
            ApiErrorPayload,
            UserNotFoundDetails,
        )
    ),
    modifiers(&BearerAuthAddon)
)]
pub struct InternalApiDoc;

#[must_use]
pub fn build_public_openapi(base_url: &str) -> OpenApiSpec {
    let mut spec = PublicApiDoc::openapi();
    spec.servers = Some(vec![Server::new(base_url)]);
    spec
}

#[must_use]
pub fn build_internal_openapi(base_url: &str) -> OpenApiSpec {
    let mut spec = InternalApiDoc::openapi();
    spec.servers = Some(vec![Server::new(base_url)]);
    spec
}

pub async fn scalar_public(config: Section<ServiceConfig>) -> Response {
    let html = Scalar::new(build_public_openapi(&config.base_url)).to_html();
    html.with_header("content-type", "text/html; charset=utf-8")
}

pub async fn openapi_public(config: Section<ServiceConfig>) -> Json<OpenApiSpec> {
    Json(build_public_openapi(&config.base_url))
}

pub async fn scalar_internal(config: Section<ServiceConfig>) -> Response {
    let html = Scalar::new(build_internal_openapi(&config.base_url)).to_html();
    html.with_header("content-type", "text/html; charset=utf-8")
}

pub async fn openapi_internal(config: Section<ServiceConfig>) -> Json<OpenApiSpec> {
    Json(build_internal_openapi(&config.base_url))
}
