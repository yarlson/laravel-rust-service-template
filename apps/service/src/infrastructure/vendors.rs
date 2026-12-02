use std::sync::{PoisonError, RwLock};

use async_trait::async_trait;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::http::client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::{AmplitudeConfig, BugsnagConfig, PyroscopeConfig, SERVICE_NAME, ServiceConfig};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AmplitudeEvent {
    pub event_type: String,
    pub user_id: Option<String>,
    pub event_properties: Value,
}

#[async_trait]
pub trait AmplitudeClient: Send + Sync {
    async fn track(&self, event: AmplitudeEvent) -> laravel::Result<()>;
}

/// No-op Amplitude client used when `AMPLITUDE_ENABLED=false` or in tests (mirrors `FakeAmplitude.ts`).
#[derive(Default)]
pub struct FakeAmplitude {
    events: RwLock<Vec<AmplitudeEvent>>,
}

impl FakeAmplitude {
    #[must_use]
    pub fn recorded_events(&self) -> Vec<AmplitudeEvent> {
        self.events.read().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

#[async_trait]
impl AmplitudeClient for FakeAmplitude {
    async fn track(&self, event: AmplitudeEvent) -> laravel::Result<()> {
        self.events.write().unwrap_or_else(PoisonError::into_inner).push(event);
        Ok(())
    }
}

/// Real Amplitude HTTP v2 API client using `laravel::http::client`.
pub struct HttpAmplitudeClient {
    api_key: String,
    endpoint: &'static str,
}

impl HttpAmplitudeClient {
    #[must_use]
    pub fn new(api_key: String, server_zone: &str) -> Self {
        let endpoint = if server_zone.eq_ignore_ascii_case("US") {
            "https://api2.amplitude.com/2/httpapi"
        } else {
            "https://api.eu.amplitude.com/2/httpapi"
        };

        Self { api_key, endpoint }
    }
}

#[async_trait]
impl AmplitudeClient for HttpAmplitudeClient {
    async fn track(&self, event: AmplitudeEvent) -> laravel::Result<()> {
        let payload = json!({
            "api_key": self.api_key,
            "events": [event],
        });

        client::post(self.endpoint).json(payload).ensure_successful().await?;

        Ok(())
    }
}

enum ConfiguredAmplitude {
    Http(HttpAmplitudeClient),
    Fake(FakeAmplitude),
}

#[async_trait]
impl AmplitudeClient for ConfiguredAmplitude {
    async fn track(&self, event: AmplitudeEvent) -> laravel::Result<()> {
        match self {
            Self::Http(client) => client.track(event).await,
            Self::Fake(fake) => fake.track(event).await,
        }
    }
}

#[singleton(as = dyn AmplitudeClient)]
async fn amplitude_client(
    config: Section<AmplitudeConfig>,
) -> laravel::Result<ConfiguredAmplitude> {
    if config.enabled
        && let Some(ref api_key) = config.api_key
        && !api_key.is_empty()
    {
        return Ok(ConfiguredAmplitude::Http(HttpAmplitudeClient::new(
            api_key.clone(),
            &config.server_zone,
        )));
    }

    Ok(ConfiguredAmplitude::Fake(FakeAmplitude::default()))
}

/// Optional Bugsnag HTTP Notify API reporter (mirrors `bugsnagPlugin` / `bugsnagErrorReporter`).
#[derive(Clone)]
pub struct BugsnagReporter {
    enabled: bool,
    api_key: Option<String>,
    release_stage: String,
    app_version: String,
    app_type: Option<String>,
}

#[singleton]
async fn bugsnag_reporter(
    bugsnag: Section<BugsnagConfig>,
    service: Section<ServiceConfig>,
) -> laravel::Result<BugsnagReporter> {
    Ok(BugsnagReporter {
        enabled: bugsnag.enabled,
        api_key: bugsnag.api_key.clone(),
        release_stage: format!("{:?}", laravel::config().app.env).to_lowercase(),
        app_version: service.app_version.clone(),
        app_type: bugsnag.app_type.clone(),
    })
}

impl BugsnagReporter {
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled && self.api_key.as_deref().is_some_and(|k| !k.is_empty())
    }

    pub fn notify_async(&self, error_class: &str, message: &str) {
        if !self.enabled {
            return;
        }
        let Some(api_key) = self.api_key.as_deref().filter(|k| !k.is_empty()).map(str::to_owned)
        else {
            return;
        };

        let payload = json!({
            "apiKey": api_key,
            "payloadVersion": "5",
            "notifier": {
                "name": SERVICE_NAME,
                "version": self.app_version,
                "url": "https://github.com/laravel/rust-framework"
            },
            "events": [{
                "exceptions": [{
                    "errorClass": error_class,
                    "message": message,
                    "stacktrace": []
                }],
                "severity": "error",
                "app": {
                    "releaseStage": self.release_stage,
                    "version": self.app_version,
                    "type": self.app_type,
                }
            }]
        });

        let _ = laravel::task::background(async move {
            let _ = client::post("https://notify.bugsnag.com")
                .header("Bugsnag-Payload-Version", "5")
                .header("Bugsnag-Api-Key", api_key)
                .json(payload)
                .await;
            Ok(())
        });
    }
}

/// Manages the lifecycle of Grafana Pyroscope continuous profiling (`pyroscope` + `pprof-rs`).
pub struct PyroscopeGuard {
    agent: Option<pyroscope::PyroscopeAgent<pyroscope::pyroscope::PyroscopeAgentRunning>>,
}

impl PyroscopeGuard {
    #[must_use]
    pub fn start_from_env() -> Self {
        let config = PyroscopeConfig::from_process_env();
        if !config.enabled {
            return Self { agent: None };
        }

        let mut builder = pyroscope::pyroscope::PyroscopeAgentBuilder::new(
            &config.server_address,
            &config.application_name,
            config.sample_rate,
            "pyroscope-rs",
            env!("CARGO_PKG_VERSION"),
            pyroscope::backend::pprof_backend(
                pyroscope::backend::PprofConfig::default(),
                pyroscope::backend::BackendConfig::default(),
            ),
        );

        if let Some(token) = config.auth_token {
            builder = builder.http_headers(std::collections::HashMap::from([(
                "Authorization".to_owned(),
                format!("Bearer {token}"),
            )]));
        }

        match builder.build().and_then(pyroscope::PyroscopeAgent::start) {
            Ok(running) => {
                tracing::info!(
                    server = %config.server_address,
                    app = %config.application_name,
                    "Started Pyroscope continuous profiler"
                );
                Self { agent: Some(running) }
            }
            Err(err) => {
                tracing::warn!(%err, "Failed to start Pyroscope profiler; continuing without profiling");
                Self { agent: None }
            }
        }
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        self.agent.is_some()
    }
}

impl Drop for PyroscopeGuard {
    fn drop(&mut self) {
        if let Some(running) = self.agent.take() {
            match running.stop() {
                Ok(ready) => ready.shutdown(),
                Err(err) => tracing::warn!(%err, "Failed to stop Pyroscope profiler cleanly"),
            }
        }
    }
}
