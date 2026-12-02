pub mod posts;
pub mod users;

use laravel::prelude::*;

use crate::infrastructure::middleware::{
    documentation_csp, resolve_api_audience, service_csp, verify_jwt,
};
use crate::infrastructure::{RouteNotFoundError, docs, healthchecks, metrics, record_http_metrics};

pub fn routes(route: &mut Router) {
    routes_with_internal_docs(route, true);
}

pub fn routes_for_production(route: &mut Router) {
    routes_with_internal_docs(route, false);
}

fn routes_with_internal_docs(route: &mut Router, expose_internal_docs: bool) {
    route.middleware((resolve_api_audience, record_http_metrics, service_csp)).group(|route| {
        // Operational & observability routes (no JWT required).
        route.get("/", healthchecks::heartbeat);
        route.get("/live", healthchecks::live);
        route.get("/health", healthchecks::readiness);
        route.get("/metrics", metrics::show);
        route.get("/favicon.ico", async || StatusCode::NO_CONTENT);

        // OpenAPI 3.1 & Scalar API Reference routes (relaxed CSP).
        route.middleware(documentation_csp).group(|route| {
            route.get("/documentation", docs::scalar_public);
            route.get("/documentation/openapi.json", docs::openapi_public);

            if expose_internal_docs {
                route.get("/documentation/internal", docs::scalar_internal);
                route.get("/documentation/internal/openapi.json", docs::openapi_internal);
            }
        });

        // Domain module routes (RS256 Bearer JWT protected).
        route.middleware(verify_jwt).group(|route| {
            users::routes::register(route);
        });

        route.fallback(async || Err::<Response, laravel::Error>(RouteNotFoundError.into()));
    });
}
