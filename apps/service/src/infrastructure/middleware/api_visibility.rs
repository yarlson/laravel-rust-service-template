use laravel::context;
use laravel::http::{Next, Request, Response, middleware};
use service_api_contracts::{API_AUDIENCE_HEADER, ApiAudience};

use crate::infrastructure::RouteNotFoundError;

const CONTEXT_KEY: &str = "api_audience";

/// Reads `x-api-audience` fail-closed and stores it in request context.
#[middleware]
pub async fn resolve_api_audience(request: Request, next: Next) -> Response {
    let audience = ApiAudience::from_header(request.header(API_AUDIENCE_HEADER));
    context::add(CONTEXT_KEY, audience.as_str().to_owned());

    next.run(request).await
}

/// Guards internal-only routes: returns `404` unless `x-api-audience` is `"internal"`.
///
/// # Errors
///
/// Returns [`RouteNotFoundError`] when the request audience is not internal.
#[middleware]
pub async fn require_internal_audience(request: Request, next: Next) -> laravel::Result<Response> {
    if !current_audience().is_internal() {
        return Err(RouteNotFoundError.into());
    }

    Ok(next.run(request).await)
}

#[must_use]
pub fn current_audience() -> ApiAudience {
    let raw: Option<String> = context::get(CONTEXT_KEY);
    ApiAudience::from_header(raw.as_deref())
}
