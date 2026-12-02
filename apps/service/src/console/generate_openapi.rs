use std::path::PathBuf;

use laravel::config::Section;
use laravel::console::{Console, command};

use crate::config::ServiceConfig;
use crate::infrastructure::docs::{build_internal_openapi, build_public_openapi};

/// Error returned when serializing the `OpenAPI` document to YAML fails.
#[derive(Debug, thiserror::Error)]
#[error("failed to serialize OpenAPI YAML: {0}")]
pub struct OpenApiSerializeError(String);

/// Generate the `OpenAPI` 3.1 specification YAML file (mirrors `scripts/generateOpenApi.ts`).
///
/// # Errors
///
/// Returns an error if serializing the specification or writing the output file fails.
#[command("openapi:generate")]
pub async fn generate_openapi(
    /// Output path for the generated `OpenAPI` specification.
    #[arg(long, default_value = "openApiSpec.yaml")]
    output: PathBuf,
    /// Export the internal API surface instead of the public surface.
    #[arg(long)]
    internal: bool,
    config: Section<ServiceConfig>,
    console: &mut Console,
) -> laravel::Result<()> {
    let spec = if internal {
        build_internal_openapi(&config.base_url)
    } else {
        build_public_openapi(&config.base_url)
    };

    let yaml = spec.to_yaml().map_err(|err| OpenApiSerializeError(err.to_string()))?;

    tokio::fs::write(&output, yaml).await?;

    console.success(format!("Wrote OpenAPI spec to {}", output.display()));

    Ok(())
}
