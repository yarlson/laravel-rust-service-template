use laravel::config::Section;

pub const SERVICE_NAME: &str = "laravel-rust-service-template";

/// Decodes PEM public keys encoded in single-line env vars using `||` as newline separators.
#[must_use]
pub fn decode_jwt_public_key(raw: &str) -> String {
    raw.replace("||", "\n")
}

#[derive(Debug, Clone, Section)]
pub struct ServiceConfig {
    #[env("APP_VERSION", default = "local")]
    pub app_version: String,

    #[env("GIT_COMMIT_SHA", default = "local")]
    pub git_commit_sha: String,

    #[env("BASE_URL", default = "http://localhost:3000")]
    pub base_url: String,

    #[env("METRICS_ENABLED", default = false)]
    pub metrics_enabled: bool,

    #[env("METRICS_BIND_ADDRESS", default = "0.0.0.0")]
    pub metrics_bind_address: String,

    #[env("METRICS_PORT", default = 9080)]
    pub metrics_port: u16,

    #[env("HEALTHCHECKS_ENABLED", default = true)]
    pub healthchecks_enabled: bool,

    #[env("REDIS_KEY_PREFIX", default = "laravel-rust-service-template:")]
    pub redis_key_prefix: String,
}

#[derive(Debug, Clone, Section)]
pub struct JwtConfig {
    #[env("JWT_PUBLIC_KEY", default = "")]
    pub public_key_raw: String,
}

impl JwtConfig {
    #[must_use]
    pub fn public_key_pem(&self) -> String {
        decode_jwt_public_key(&self.public_key_raw)
    }
}

#[derive(Debug, Clone, Section)]
pub struct BullmqConfig {
    #[env("BULLMQ_ENABLED", default = false)]
    pub enabled: bool,

    #[env("REDIS_URL", default = "redis://:sOmE_sEcUrE_pAsS@127.0.0.1:6379")]
    pub redis_url: String,

    #[env("BULLMQ_PREFIX", default = "bull")]
    pub prefix: String,

    #[env("BULLMQ_USER_IMPORT_CONCURRENCY", default = 10)]
    pub user_import_concurrency: usize,
}

#[derive(Debug, Clone, Section)]
pub struct AmqpConfig {
    #[env("AMQP_ENABLED", default = false)]
    pub enabled: bool,

    #[env("AMQP_HOSTNAME", default = "127.0.0.1")]
    pub hostname: String,

    #[env("AMQP_PORT", default = 5672)]
    pub port: u16,

    #[env("AMQP_USERNAME", default = "guest")]
    pub username: String,

    #[env("AMQP_PASSWORD", default = "guest")]
    pub password: String,

    #[env("AMQP_VHOST", default = "")]
    pub vhost: String,

    #[env("AMQP_USE_TLS", default = false)]
    pub use_tls: bool,
}

impl AmqpConfig {
    #[must_use]
    pub fn uri(&self) -> String {
        let scheme = if self.use_tls { "amqps" } else { "amqp" };
        let vhost = if self.vhost.is_empty() { "%2f" } else { &self.vhost };

        format!(
            "{scheme}://{}:{}@{}:{}/{vhost}",
            self.username, self.password, self.hostname, self.port
        )
    }
}

#[derive(Debug, Clone, Section)]
pub struct AwsConfig {
    #[env("SNS_SQS_ENABLED", default = false)]
    pub sns_sqs_enabled: bool,

    #[env("AWS_REGION", default = "eu-central-1")]
    pub region: String,

    #[env("AWS_ENDPOINT")]
    pub endpoint: Option<String>,

    #[env("AWS_ACCESS_KEY_ID")]
    pub access_key_id: Option<String>,

    #[env("AWS_SECRET_ACCESS_KEY")]
    pub secret_access_key: Option<String>,

    #[env("AWS_RESOURCE_PREFIX", default = "")]
    pub resource_prefix: String,
}

#[derive(Debug, Clone, Section)]
pub struct FakeStoreConfig {
    #[env("SAMPLE_FAKE_STORE_BASE_URL", default = "https://fakestoreapi.com")]
    pub base_url: String,
}

#[derive(Debug, Clone, Section)]
pub struct JobsConfig {
    #[env("DELETE_OLD_USERS_JOB_PERIOD_IN_SECS", default = 60000)]
    pub delete_old_users_period_secs: u64,

    #[env("PROCESS_LOGS_FILES_JOB_PERIOD_IN_SECS", default = 6000)]
    pub process_log_files_period_secs: u64,

    #[env("SEND_EMAILS_JOB_CRON", default = "0 * * * *")]
    pub send_emails_cron: String,
}

#[derive(Debug, Clone, Section)]
pub struct BugsnagConfig {
    #[env("BUGSNAG_ENABLED", default = false)]
    pub enabled: bool,

    #[env("BUGSNAG_KEY")]
    pub api_key: Option<String>,

    #[env("BUGSNAG_APP_TYPE")]
    pub app_type: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct AmplitudeConfig {
    #[env("AMPLITUDE_ENABLED", default = false)]
    pub enabled: bool,

    #[env("AMPLITUDE_KEY")]
    pub api_key: Option<String>,

    #[env("AMPLITUDE_SERVER_ZONE", default = "EU")]
    pub server_zone: String,

    #[env("AMPLITUDE_FLUSH_INTERVAL_MILLIS", default = 10000)]
    pub flush_interval_millis: u64,

    #[env("AMPLITUDE_FLUSH_QUEUE_SIZE", default = 300)]
    pub flush_queue_size: usize,

    #[env("AMPLITUDE_FLUSH_MAX_RETRIES", default = 12)]
    pub flush_max_retries: usize,
}

/// Pyroscope continuous profiling config (read directly from env so misconfiguration
/// never blocks service startup, matching node-service-template).
#[derive(Debug, Clone)]
pub struct PyroscopeConfig {
    pub enabled: bool,
    pub server_address: String,
    pub application_name: String,
    pub auth_token: Option<String>,
    pub sample_rate: u32,
}

impl PyroscopeConfig {
    #[must_use]
    pub fn from_process_env() -> Self {
        let is_test = std::env::var("APP_ENV")
            .is_ok_and(|v| v.eq_ignore_ascii_case("testing") || v.eq_ignore_ascii_case("test"));

        let enabled = !is_test
            && std::env::var("PYROSCOPE_ENABLED")
                .is_ok_and(|v| v.eq_ignore_ascii_case("true") || v == "1");

        let server_address = std::env::var("PYROSCOPE_SERVER_ADDRESS")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "http://localhost:4040".to_owned());

        let application_name = std::env::var("PYROSCOPE_APPLICATION_NAME")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| SERVICE_NAME.to_owned());

        let auth_token =
            std::env::var("PYROSCOPE_AUTH_TOKEN").ok().filter(|v| !v.trim().is_empty());

        let sample_rate =
            std::env::var("PYROSCOPE_SAMPLE_RATE").ok().and_then(|v| v.parse().ok()).unwrap_or(100);

        Self { enabled, server_address, application_name, auth_token, sample_rate }
    }
}

#[cfg(test)]
mod tests {
    use super::{AmqpConfig, decode_jwt_public_key};

    #[test]
    fn decode_jwt_public_key_expands_double_pipe_newlines() {
        let pem =
            decode_jwt_public_key("-----BEGIN PUBLIC KEY-----||abc||-----END PUBLIC KEY-----");
        assert_eq!(pem, "-----BEGIN PUBLIC KEY-----\nabc\n-----END PUBLIC KEY-----");
    }

    #[test]
    fn amqp_uri_defaults_empty_vhost_to_encoded_slash() {
        let cfg = AmqpConfig {
            enabled: true,
            hostname: "127.0.0.1".to_owned(),
            port: 5672,
            username: "guest".to_owned(),
            password: "secret".to_owned(),
            vhost: String::new(),
            use_tls: false,
        };
        assert_eq!(cfg.uri(), "amqp://guest:secret@127.0.0.1:5672/%2f");
    }

    #[test]
    fn amqp_uri_uses_amqps_and_custom_vhost_when_tls_enabled() {
        let cfg = AmqpConfig {
            enabled: true,
            hostname: "mq.internal".to_owned(),
            port: 5671,
            username: "svc".to_owned(),
            password: "pw".to_owned(),
            vhost: "prod".to_owned(),
            use_tls: true,
        };
        assert_eq!(cfg.uri(), "amqps://svc:pw@mq.internal:5671/prod");
    }
}
