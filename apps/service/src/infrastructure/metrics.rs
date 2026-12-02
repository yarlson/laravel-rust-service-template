use std::sync::OnceLock;
use std::time::Instant;

use laravel::container::{Inject, singleton};
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;
use metrics::{
    SharedString, counter, describe_counter, describe_gauge, describe_histogram, gauge, histogram,
};
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};

pub const MESSAGE_PROCESSING_BUCKETS_MS: &[f64] =
    &[100.0, 200.0, 300.0, 500.0, 1_000.0, 3_000.0, 10_000.0, 50_000.0, 100_000.0];

static PROMETHEUS_HANDLE: OnceLock<Result<PrometheusHandle, String>> = OnceLock::new();

/// Error returned when installing the process-wide Prometheus metrics recorder fails.
#[derive(Debug, thiserror::Error)]
#[error("failed to initialize Prometheus metrics recorder: {message}")]
pub struct MetricsInitError {
    pub message: String,
}

#[derive(Clone)]
pub struct PrometheusMetrics {
    handle: PrometheusHandle,
}

#[singleton]
async fn prometheus_metrics() -> laravel::Result<PrometheusMetrics> {
    Ok(PrometheusMetrics::try_global()?)
}

impl PrometheusMetrics {
    /// Initializes (once per process) and returns the shared Prometheus metrics handle.
    ///
    /// # Errors
    ///
    /// Returns [`MetricsInitError`] if configuring histogram buckets or installing the
    /// global Prometheus recorder fails.
    pub fn try_global() -> Result<Self, MetricsInitError> {
        let init = PROMETHEUS_HANDLE.get_or_init(|| {
            let handle = PrometheusBuilder::new()
                .set_buckets_for_metric(
                    Matcher::Full("message_processing_milliseconds".to_owned()),
                    MESSAGE_PROCESSING_BUCKETS_MS,
                )
                .map_err(|err| format!("invalid processing buckets: {err}"))?
                .set_buckets_for_metric(
                    Matcher::Full("message_lifetime_milliseconds".to_owned()),
                    MESSAGE_PROCESSING_BUCKETS_MS,
                )
                .map_err(|err| format!("invalid lifetime buckets: {err}"))?
                .install_recorder()
                .map_err(|err| format!("recorder installation failed: {err}"))?;

            describe_counter!("http_requests_total", "Total HTTP requests handled");
            describe_histogram!("http_request_duration_seconds", "HTTP request latency in seconds");
            describe_gauge!(
                "postgres_availability",
                "PostgreSQL healthcheck availability (1 = healthy, 0 = unhealthy)"
            );
            describe_gauge!(
                "postgres_latency_msecs",
                "PostgreSQL healthcheck latency in milliseconds"
            );
            describe_gauge!(
                "redis_availability",
                "Redis healthcheck availability (1 = healthy, 0 = unhealthy)"
            );
            describe_gauge!("redis_latency_msecs", "Redis healthcheck latency in milliseconds");
            describe_histogram!(
                "message_processing_milliseconds",
                "Message processing time in milliseconds"
            );
            describe_histogram!(
                "message_lifetime_milliseconds",
                "Message lifetime in milliseconds"
            );

            Ok(handle)
        });

        match init {
            Ok(handle) => Ok(Self { handle: handle.clone() }),
            Err(message) => Err(MetricsInitError { message: message.clone() }),
        }
    }

    #[must_use]
    pub fn render(&self) -> String {
        self.handle.render()
    }

    pub fn record_http_request(&self, method: &str, route: &str, status: u16, duration_secs: f64) {
        let method = SharedString::from(method.to_owned());
        let route = SharedString::from(route.to_owned());
        let status = SharedString::from(status.to_string());

        counter!(
            "http_requests_total",
            "method" => method.clone(),
            "route" => route.clone(),
            "status" => status.clone(),
        )
        .increment(1);
        histogram!(
            "http_request_duration_seconds",
            "method" => method,
            "route" => route,
            "status" => status,
        )
        .record(duration_secs);
    }

    pub fn record_healthcheck(&self, check_id: &str, healthy: bool, latency_ms: f64) {
        let availability = if healthy { 1.0 } else { 0.0 };
        match check_id {
            "postgres" => {
                gauge!("postgres_availability").set(availability);
                gauge!("postgres_latency_msecs").set(latency_ms);
            }
            "redis" => {
                gauge!("redis_availability").set(availability);
                gauge!("redis_latency_msecs").set(latency_ms);
            }
            other => {
                gauge!(format!("{other}_availability")).set(availability);
                gauge!(format!("{other}_latency_msecs")).set(latency_ms);
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct MessageProcessingMetrics;

#[singleton]
async fn message_processing_metrics() -> laravel::Result<MessageProcessingMetrics> {
    let _ = PrometheusMetrics::try_global()?;
    Ok(MessageProcessingMetrics)
}

impl MessageProcessingMetrics {
    pub fn register_processed_message(
        &self,
        queue_name: &str,
        message_type: &str,
        result: &str,
        processing_time_ms: f64,
        lifetime_ms: Option<f64>,
    ) {
        let queue = SharedString::from(queue_name.to_owned());
        let msg_type = SharedString::from(message_type.to_owned());
        let outcome = SharedString::from(result.to_owned());

        histogram!(
            "message_processing_milliseconds",
            "queue" => queue.clone(),
            "type" => msg_type.clone(),
            "result" => outcome.clone(),
        )
        .record(processing_time_ms);

        if let Some(lifetime_ms) = lifetime_ms {
            histogram!(
                "message_lifetime_milliseconds",
                "queue" => queue,
                "type" => msg_type,
                "result" => outcome,
            )
            .record(lifetime_ms);
        }
    }
}

/// Records Prometheus request counters and duration histograms for every HTTP request.
#[middleware]
pub async fn record_http_metrics(
    metrics: Inject<PrometheusMetrics>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().as_str().to_owned();
    let route =
        request.current_route().map_or_else(|| request.path().to_owned(), |r| r.uri().to_owned());
    let started = Instant::now();

    let response = next.run(request).await;

    metrics.record_http_request(
        &method,
        &route,
        response.status().as_u16(),
        started.elapsed().as_secs_f64(),
    );

    response
}

/// Exposes Prometheus metrics in text exposition format (`GET /metrics`).
pub async fn show(metrics: Inject<PrometheusMetrics>) -> Response {
    metrics.render().with_header("content-type", "text/plain; version=0.0.4; charset=utf-8")
}
