use laravel::Application;
use laravel::container::Inject;
use laravel::foundation::{ApplicationBuilder, Host};
use laravel::prelude::*;

use crate::infrastructure::{BugsnagReporter, HealthcheckStore, PrometheusMetrics};
use crate::modules;
use crate::modules::users::UserLoader;

async fn refresh_healthchecks(store: Inject<HealthcheckStore>) {
    store.refresh_all().await;
}

/// Configures the Laravel Rust application builder with migrations, routes, error handlers,
/// background healthcheck ticks, and post-boot hooks.
pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_routing(|routing, config| {
            if config.app.env.is_production() {
                routing.routes(modules::routes_for_production);
            } else {
                routing.routes(modules::routes);
            }
            routing.health("/up");
        })
        .with_errors(|errors, _| {
            crate::infrastructure::configure_errors(errors);

            errors.report_all(|error| {
                let message = error.to_string();
                let location =
                    error.location().map_or_else(|| "unknown".to_owned(), ToString::to_string);
                let _ = laravel::task::background(async move {
                    if let Ok(reporter) = laravel::resolve::<BugsnagReporter>().await
                        && reporter.is_enabled()
                    {
                        reporter.notify_async(&location, &message);
                    }
                    Ok(())
                });
            });
        })
        .with_ticks(|ticks, _| {
            ticks
                .every(10.seconds(), refresh_healthchecks)
                .name("refresh-healthchecks")
                .immediately()
                .when(Host::is_server);
        })
        .booted(async |app| {
            let _ = app.resolve::<PrometheusMetrics>().await?;

            if laravel::foundation::host().as_ref().is_some_and(Host::is_server) {
                let loader = app.resolve::<UserLoader>().await?;
                let _ = loader.start_invalidation_listener();
            }

            Ok(())
        })
}

/// Builds a configured [`Application`] instance ready to serve requests or execute commands.
#[must_use]
pub fn create() -> Application {
    configure().create()
}
