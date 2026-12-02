use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Creates a fresh isolated application for tests, reading `.env.testing` (or `.env`)
/// with the deterministic overrides below and `refresh_database()` enabled.
#[must_use]
pub fn create() -> Application {
    configure().create()
}

/// Returns a pre-configured [`ApplicationBuilder`] for isolated tests.
pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("CACHE_STORE", "memory"),
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("BUGSNAG_ENABLED", "false"),
            ("AMPLITUDE_ENABLED", "false"),
            ("BULLMQ_ENABLED", "false"),
            ("AMQP_ENABLED", "false"),
            ("SNS_SQS_ENABLED", "false"),
            ("PYROSCOPE_ENABLED", "false"),
        ])
        .refresh_database()
}
