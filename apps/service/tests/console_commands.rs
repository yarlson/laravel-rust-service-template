use laravel::testing::prelude::*;

#[laravel::test]
async fn openapi_generate_command_writes_public_and_internal_yaml(
    app: Application,
) -> laravel::Result<()> {
    let dir = tempfile::tempdir()?;
    let public_path = dir.path().join("public.yaml");
    let internal_path = dir.path().join("internal.yaml");

    app.command_args(["openapi:generate", "--output", public_path.to_str().unwrap()])
        .await
        .assert_successful();

    let public_yaml = tokio::fs::read_to_string(&public_path).await?;
    assert!(public_yaml.contains("SampleApi"));
    assert!(!public_yaml.contains("/internal/users/get-by-ids"));

    app.command_args([
        "openapi:generate",
        "--internal",
        "--output",
        internal_path.to_str().unwrap(),
    ])
    .await
    .assert_successful();

    let internal_yaml = tokio::fs::read_to_string(&internal_path).await?;
    assert!(internal_yaml.contains("/internal/users/get-by-ids"));

    Ok(())
}

#[laravel::test]
async fn jwt_generate_command_signs_and_verifies_rs256_token(app: Application) {
    let private_key = format!("{}/tests/keys/jwtRS256-testing.key", env!("CARGO_MANIFEST_DIR"));
    let public_key = format!("{}/tests/keys/jwtRS256-testing.key.pub", env!("CARGO_MANIFEST_DIR"));

    app.command_args([
        "jwt:generate",
        "--private-key",
        &private_key,
        "--public-key",
        &public_key,
        "--sub",
        "cli-test-user",
    ])
    .await
    .assert_successful()
    .assert_output_contains("Public key:")
    .assert_output_contains("JWT:")
    .assert_output_contains("cli-test-user");
}
