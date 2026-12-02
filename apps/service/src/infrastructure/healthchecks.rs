use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Instant;

use laravel::config::Section;
use laravel::container::{Inject, singleton};
use laravel::prelude::*;
use laravel::{db, redis};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::config::ServiceConfig;
use crate::infrastructure::PrometheusMetrics;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HealthcheckStatus {
    Healthy,
    Unhealthy,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthcheckResult {
    pub status: HealthcheckStatus,
    pub latency_ms: f64,
    pub error: Option<String>,
}

/// Synchronous cache of dependency healthchecks refreshed periodically in the background
/// (mirrors `@lokalise/healthcheck-utils` `HealthcheckResultsStore`).
pub struct HealthcheckStore {
    results: RwLock<BTreeMap<String, HealthcheckResult>>,
    metrics: Arc<PrometheusMetrics>,
}

#[singleton]
async fn healthcheck_store(
    metrics: Inject<PrometheusMetrics>,
) -> laravel::Result<HealthcheckStore> {
    Ok(HealthcheckStore::new(metrics.into()))
}

impl HealthcheckStore {
    #[must_use]
    pub fn new(metrics: Arc<PrometheusMetrics>) -> Self {
        Self { results: RwLock::new(BTreeMap::new()), metrics }
    }

    pub async fn check_postgres(&self) -> HealthcheckResult {
        let started = Instant::now();
        let outcome = db::query!("SELECT 1").statement().await;
        let latency_ms = started.elapsed().as_secs_f64() * 1000.0;

        let result = match outcome {
            Ok(_) => {
                HealthcheckResult { status: HealthcheckStatus::Healthy, latency_ms, error: None }
            }
            Err(err) => HealthcheckResult {
                status: HealthcheckStatus::Unhealthy,
                latency_ms,
                error: Some(format!("An error occurred during DB healthcheck: {err}")),
            },
        };

        self.record("postgres", result.clone());
        result
    }

    pub async fn check_redis(&self) -> HealthcheckResult {
        let started = Instant::now();
        let outcome: laravel::Result<String> = async {
            let conn = redis::default_connection()?;
            let pong: String = conn.command("PING").await?;
            Ok(pong)
        }
        .await;
        let latency_ms = started.elapsed().as_secs_f64() * 1000.0;

        let result = match outcome {
            Ok(ref pong) if pong == "PONG" => {
                HealthcheckResult { status: HealthcheckStatus::Healthy, latency_ms, error: None }
            }
            Ok(unexpected) => HealthcheckResult {
                status: HealthcheckStatus::Unhealthy,
                latency_ms,
                error: Some(format!("Redis responded with unexpected payload: {unexpected}")),
            },
            Err(err) => HealthcheckResult {
                status: HealthcheckStatus::Unhealthy,
                latency_ms,
                error: Some(format!("Redis healthcheck failed: {err}")),
            },
        };

        self.record("redis", result.clone());
        result
    }

    pub async fn refresh_all(&self) {
        let include_redis = laravel::config().cache.default == "redis";
        self.check_postgres().await;
        if include_redis {
            self.check_redis().await;
        }
    }

    pub fn record(&self, id: &str, result: HealthcheckResult) {
        self.metrics.record_healthcheck(
            id,
            result.status == HealthcheckStatus::Healthy,
            result.latency_ms,
        );
        let mut guard = self.results.write().unwrap_or_else(PoisonError::into_inner);
        guard.insert(id.to_owned(), result);
    }

    #[must_use]
    pub fn snapshot(&self) -> BTreeMap<String, HealthcheckResult> {
        self.results.read().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveResponse {
    pub status: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeartbeatResponse {
    pub heartbeat: HealthcheckStatus,
    pub version: String,
    pub git_commit_sha: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessResponse {
    pub heartbeat: HealthcheckStatus,
    pub version: String,
    pub git_commit_sha: String,
    pub checks: BTreeMap<String, HealthcheckStatus>,
}

/// Shallow liveness probe (`GET /live`).
pub async fn live() -> Json<LiveResponse> {
    Json(LiveResponse { status: "OK" })
}

/// Public heartbeat (`GET /`).
pub async fn heartbeat(config: Section<ServiceConfig>) -> Json<HeartbeatResponse> {
    Json(HeartbeatResponse {
        heartbeat: HealthcheckStatus::Healthy,
        version: config.app_version.clone(),
        git_commit_sha: config.git_commit_sha.clone(),
    })
}

/// Readiness probe (`GET /health`).
pub async fn readiness(
    store: Inject<HealthcheckStore>,
    config: Section<ServiceConfig>,
) -> Response {
    let mut snapshot = store.snapshot();
    if snapshot.is_empty() {
        store.refresh_all().await;
        snapshot = store.snapshot();
    }

    let all_healthy = !snapshot.is_empty()
        && snapshot.values().all(|res| res.status == HealthcheckStatus::Healthy);

    let checks = snapshot.into_iter().map(|(name, res)| (name, res.status)).collect();

    let payload = ReadinessResponse {
        heartbeat: if all_healthy {
            HealthcheckStatus::Healthy
        } else {
            HealthcheckStatus::Unhealthy
        },
        version: config.app_version.clone(),
        git_commit_sha: config.git_commit_sha.clone(),
        checks,
    };

    let status = if all_healthy { StatusCode::OK } else { StatusCode::INTERNAL_SERVER_ERROR };

    (status, Json(payload)).into_response()
}
