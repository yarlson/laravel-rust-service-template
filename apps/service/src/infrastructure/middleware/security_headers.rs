use laravel::http::{Next, Request, Response, middleware};

const STRICT_CSP: &str = "default-src 'self'; base-uri 'self'; frame-ancestors 'self'; object-src 'none'; script-src 'self'";
const DOCUMENTATION_CSP: &str = "default-src 'self'; base-uri 'self'; frame-ancestors 'self'; object-src 'none'; script-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; worker-src 'self' blob:; style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; font-src 'self' data: https://fonts.scalar.com https://cdn.jsdelivr.net";

/// Applies strict CSP outside local/development (mirrors Helmet config in `app.ts`).
#[middleware]
pub async fn service_csp(request: Request, next: Next) -> Response {
    let response = next.run(request).await;

    if laravel::config().app.env.is_local() {
        return response;
    }

    if response.headers().contains_key("content-security-policy") {
        return response;
    }

    response.with_header("content-security-policy", STRICT_CSP)
}

/// Relaxes CSP solely for Scalar documentation routes (mirrors `documentationHelmetOptions`).
#[middleware]
pub async fn documentation_csp(request: Request, next: Next) -> Response {
    let response = next.run(request).await;

    if laravel::config().app.env.is_local() {
        return response;
    }

    response.with_header("content-security-policy", DOCUMENTATION_CSP)
}
