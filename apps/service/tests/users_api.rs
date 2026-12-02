mod common;

use app::modules::users::User;
use laravel::testing::prelude::*;
use service_api_contracts::{
    API_AUDIENCE_HEADER, CODE_UNAUTHORIZED, CODE_USER_NOT_FOUND, CODE_VALIDATION_ERROR,
};

use crate::common::{app_with_jwt, sign_test_jwt};

#[laravel::test(app = app_with_jwt)]
async fn unauthenticated_and_invalid_jwt_requests_are_rejected(app: Application) {
    app.post("/users")
        .json(json!({
            "name": "Alice",
            "email": "alice@example.com",
            "internalNote": "secret"
        }))
        .await
        .assert_unauthorized()
        .assert_json_path("code", CODE_UNAUTHORIZED);

    app.get("/users/00000000-0000-0000-0000-000000000000")
        .token("not-a-valid-jwt")
        .await
        .assert_unauthorized()
        .assert_json_path("code", CODE_UNAUTHORIZED);
}

#[laravel::test(app = app_with_jwt)]
async fn full_user_crud_lifecycle_respects_visibility_and_cache_invalidation(
    app: Application,
) -> laravel::Result<()> {
    let token = sign_test_jwt("test-user");

    // Create user (public caller -> internalNote must be stripped from response).
    let created: serde_json::Value = app
        .post("/users")
        .token(&token)
        .json(json!({
            "name": "Alice",
            "age": 31,
            "email": "alice@example.com",
            "internalNote": "vip-tier-1"
        }))
        .await
        .assert_created()
        .json();

    let user_id = created["data"]["id"].as_str().expect("user id").to_owned();
    assert_eq!(created["data"]["name"], "Alice");
    assert_eq!(created["data"]["age"], 31);
    assert_eq!(created["data"]["email"], "alice@example.com");
    assert!(
        created["data"].get("internalNote").is_none(),
        "public caller must not receive internalNote"
    );

    // Public GET strips internalNote.
    let public_get: serde_json::Value =
        app.get(format!("/users/{user_id}")).token(&token).await.assert_ok().json();
    assert!(public_get["data"].get("internalNote").is_none());

    // Internal GET exposes internalNote.
    let internal_get: serde_json::Value = app
        .get(format!("/users/{user_id}"))
        .token(&token)
        .header(API_AUDIENCE_HEADER, "internal")
        .await
        .assert_ok()
        .json();
    assert_eq!(internal_get["data"]["internalNote"], "vip-tier-1");

    // PATCH updates fields and invalidates L1 cache.
    app.patch(format!("/users/{user_id}"))
        .token(&token)
        .json(json!({ "name": "Alice Updated" }))
        .await
        .assert_no_content();

    app.get(format!("/users/{user_id}"))
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.name", "Alice Updated")
        .assert_json_path("data.email", "alice@example.com");

    // DELETE removes user and invalidates cache -> subsequent GET returns 404 USER_NOT_FOUND.
    app.delete(format!("/users/{user_id}")).token(&token).await.assert_no_content();

    app.get(format!("/users/{user_id}")).token(&token).await.assert_not_found().assert_json(
        json!({
            "message": "User not found",
            "code": CODE_USER_NOT_FOUND,
            "errorCode": CODE_USER_NOT_FOUND,
            "details": { "id": user_id },
        }),
    );

    Ok(())
}

#[laravel::test(app = app_with_jwt)]
async fn internal_batch_endpoint_is_hidden_from_public_callers(
    app: Application,
) -> laravel::Result<()> {
    let token = sign_test_jwt("svc-caller");
    let u1 = User::factory().create().await?;
    let u2 = User::factory().create().await?;

    // Without x-api-audience: internal -> 404.
    app.post("/internal/users/get-by-ids")
        .token(&token)
        .json(json!({ "userIds": [u1.id.to_string()] }))
        .await
        .assert_not_found();

    // With forged/unknown audience -> fail-closed 404.
    app.post("/internal/users/get-by-ids")
        .token(&token)
        .header(API_AUDIENCE_HEADER, "admin")
        .json(json!({ "userIds": [u1.id.to_string()] }))
        .await
        .assert_not_found();

    // With x-api-audience: internal -> 200 with internalNote included.
    let res: serde_json::Value = app
        .post("/internal/users/get-by-ids")
        .token(&token)
        .header(API_AUDIENCE_HEADER, "internal")
        .json(json!({ "userIds": [u1.id.to_string(), u2.id.to_string()] }))
        .await
        .assert_ok()
        .json();

    let items = res["data"].as_array().expect("data array");
    assert_eq!(items.len(), 2);
    assert!(items[0]["internalNote"].is_string());

    // Empty userIds array fails validation with 400 VALIDATION_ERROR.
    app.post("/internal/users/get-by-ids")
        .token(&token)
        .header(API_AUDIENCE_HEADER, "internal")
        .json(json!({ "userIds": [] }))
        .await
        .assert_bad_request()
        .assert_json_path("code", CODE_VALIDATION_ERROR);

    Ok(())
}

#[laravel::test(app = app_with_jwt)]
async fn validation_errors_return_structured_payload(app: Application) {
    let token = sign_test_jwt("test-user");

    app.post("/users")
        .token(&token)
        .json(json!({
            "name": "",
            "email": "not-an-email",
            "internalNote": "note"
        }))
        .await
        .assert_bad_request()
        .assert_json_path("code", CODE_VALIDATION_ERROR)
        .assert_json_path("errorCode", CODE_VALIDATION_ERROR);
}
