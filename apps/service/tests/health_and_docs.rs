use laravel::testing::prelude::*;

#[laravel::test]
async fn liveness_and_heartbeat_and_readiness_work(app: Application) {
    app.get("/live").await.assert_ok().assert_json(json!({ "status": "OK" }));

    app.get("/").await.assert_ok().assert_json(json!({
        "heartbeat": "HEALTHY",
        "version": "1",
        "gitCommitSha": "sha",
    }));

    app.get("/health")
        .await
        .assert_ok()
        .assert_json_path("heartbeat", "HEALTHY")
        .assert_json_path("checks.postgres", "HEALTHY");
}

#[laravel::test]
async fn prometheus_metrics_endpoint_exposes_http_and_healthcheck_metrics(app: Application) {
    app.get("/health").await.assert_ok();

    let response = app.get("/metrics").await;
    response.assert_ok();
    let body = response.text();

    assert!(
        body.contains("postgres_availability"),
        "expected postgres_availability metric in:\n{body}"
    );
    assert!(
        body.contains("http_requests_total"),
        "expected http_requests_total metric in:\n{body}"
    );
}

#[laravel::test]
async fn openapi_and_scalar_documentation_respect_public_and_internal_surfaces(app: Application) {
    app.get("/documentation").await.assert_ok().assert_see("scalar");

    let public_spec: serde_json::Value =
        app.get("/documentation/openapi.json").await.assert_ok().json();

    assert_eq!(public_spec["info"]["title"], "SampleApi");
    assert!(public_spec["paths"]["/users"].is_object());
    assert!(
        public_spec["paths"]["/internal/users/get-by-ids"].is_null(),
        "public spec must not expose internal routes"
    );
    assert!(
        public_spec["components"]["schemas"]["UserDto"]["properties"]["internalNote"].is_null(),
        "public spec must strip internalNote"
    );

    let internal_spec: serde_json::Value =
        app.get("/documentation/internal/openapi.json").await.assert_ok().json();

    assert!(
        internal_spec["paths"]["/internal/users/get-by-ids"].is_object(),
        "internal spec must include internal batch endpoint"
    );
    assert!(
        internal_spec["components"]["schemas"]["UserDto"]["properties"]["internalNote"].is_object(),
        "internal spec must include internalNote"
    );
}
