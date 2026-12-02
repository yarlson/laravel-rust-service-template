use laravel::container::Inject;
use laravel::http::{Created, NoContent};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use service_api_contracts::{
    ApiErrorPayload, CreateUserRequestBody, CreateUserResponseBody, GetUserResponseBody,
    GetUsersByIdsRequestBody, GetUsersByIdsResponseBody, UpdateUserRequestBody,
};

use crate::infrastructure::middleware::current_audience;
use crate::modules::users::UserService;

#[laravel::input]
#[validate(anyone)]
#[serde(rename_all = "camelCase")]
pub struct StoreUserInput {
    #[validate(required)]
    pub name: String,
    pub age: Option<i32>,
    #[validate(required, email)]
    pub email: String,
    #[validate(required)]
    pub internal_note: String,
}

#[laravel::input]
#[validate(anyone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUserInput {
    #[validate(required)]
    pub name: Sometimes<String>,
    #[validate(required, email)]
    pub email: Sometimes<String>,
}

#[laravel::input]
#[validate(anyone)]
#[serde(rename_all = "camelCase")]
pub struct GetUsersByIdsInput {
    #[validate(min_items(1))]
    pub user_ids: Vec<String>,
}

/// Create user (`POST /users`).
///
/// # Errors
///
/// Returns an error if persisting the new user fails.
#[utoipa::path(
    post,
    path = "/users",
    tag = "User",
    summary = "Create user",
    description = "Create a new user and return the created record.",
    security(("bearerAuth" = [])),
    request_body = CreateUserRequestBody,
    responses(
        (status = 201, description = "User created", body = CreateUserResponseBody),
        (status = 400, description = "Validation error", body = ApiErrorPayload),
        (status = 401, description = "Unauthorized", body = ApiErrorPayload),
        (status = 500, description = "Internal server error", body = ApiErrorPayload)
    )
)]
pub async fn store(
    service: Inject<UserService>,
    Valid(input): Valid<StoreUserInput>,
) -> laravel::Result<Created<CreateUserResponseBody>> {
    let audience = current_audience();
    let created = service
        .create_user(CreateUserRequestBody {
            name: input.name,
            age: input.age,
            email: input.email,
            internal_note: input.internal_note,
        })
        .await?;

    Ok(Created(CreateUserResponseBody { data: created.into_dto(audience) }))
}

/// Get user (`GET /users/{user_id}`).
///
/// # Errors
///
/// Returns [`UserNotFoundError`](crate::modules::users::UserNotFoundError) if the user does not
/// exist, or a database error if the lookup fails.
#[utoipa::path(
    get,
    path = "/users/{userId}",
    tag = "User",
    summary = "Get user",
    description = "Retrieve a single user by their unique identifier.",
    security(("bearerAuth" = [])),
    params(
        ("userId" = String, Path, description = "Unique identifier of the user to retrieve")
    ),
    responses(
        (status = 200, description = "User retrieved", body = GetUserResponseBody),
        (status = 401, description = "Unauthorized", body = ApiErrorPayload),
        (status = 404, description = "User not found", body = ApiErrorPayload),
        (status = 500, description = "Internal server error", body = ApiErrorPayload)
    )
)]
pub async fn show(
    service: Inject<UserService>,
    Params(user_id): Params<String>,
) -> laravel::Result<Json<GetUserResponseBody>> {
    let audience = current_audience();
    let user = service.get_user(&user_id).await?;

    Ok(Json(GetUserResponseBody { data: user.into_dto(audience) }))
}

/// Update user (`PATCH /users/{user_id}`).
///
/// # Errors
///
/// Returns an error if updating the user record fails.
#[utoipa::path(
    patch,
    path = "/users/{userId}",
    tag = "User",
    summary = "Update user",
    description = "Update mutable fields of an existing user.",
    security(("bearerAuth" = [])),
    params(
        ("userId" = String, Path, description = "Unique identifier of the user to update")
    ),
    request_body = UpdateUserRequestBody,
    responses(
        (status = 204, description = "User updated"),
        (status = 400, description = "Validation error", body = ApiErrorPayload),
        (status = 401, description = "Unauthorized", body = ApiErrorPayload)
    )
)]
pub async fn update(
    service: Inject<UserService>,
    Params(user_id): Params<String>,
    Valid(input): Valid<UpdateUserInput>,
) -> laravel::Result<NoContent> {
    service
        .update_user(
            &user_id,
            UpdateUserRequestBody {
                name: input.name.present().cloned(),
                email: input.email.present().cloned(),
            },
        )
        .await?;

    Ok(NoContent)
}

/// Delete user (`DELETE /users/{user_id}`).
///
/// # Errors
///
/// Returns an error if deleting the user record fails.
#[utoipa::path(
    delete,
    path = "/users/{userId}",
    tag = "User",
    summary = "Delete user",
    description = "Delete an existing user by their unique identifier.",
    security(("bearerAuth" = [])),
    params(
        ("userId" = String, Path, description = "Unique identifier of the user to delete")
    ),
    responses(
        (status = 204, description = "User deleted"),
        (status = 401, description = "Unauthorized", body = ApiErrorPayload)
    )
)]
pub async fn destroy(
    service: Inject<UserService>,
    Params(user_id): Params<String>,
) -> laravel::Result<NoContent> {
    service.delete_user(&user_id).await?;

    Ok(NoContent)
}

/// Batch-resolve users by their IDs (`POST /internal/users/get-by-ids`, internal only).
///
/// # Errors
///
/// Returns an error if querying the user records fails.
#[utoipa::path(
    post,
    path = "/internal/users/get-by-ids",
    tag = "User",
    summary = "Batch-resolve users by their IDs (internal service-to-service lookup)",
    description = "Resolve multiple users by their identifiers in a single internal request.",
    security(("bearerAuth" = [])),
    request_body = GetUsersByIdsRequestBody,
    responses(
        (status = 200, description = "Users resolved", body = GetUsersByIdsResponseBody),
        (status = 400, description = "Validation error", body = ApiErrorPayload),
        (status = 401, description = "Unauthorized", body = ApiErrorPayload),
        (status = 404, description = "Not found for public callers", body = ApiErrorPayload)
    )
)]
pub async fn get_by_ids(
    service: Inject<UserService>,
    Valid(input): Valid<GetUsersByIdsInput>,
) -> laravel::Result<Json<GetUsersByIdsResponseBody>> {
    let audience = current_audience();
    let users = service.get_users(&input.user_ids).await?;

    Ok(Json(GetUsersByIdsResponseBody {
        data: users.into_iter().map(|u| u.into_dto(audience)).collect(),
    }))
}
