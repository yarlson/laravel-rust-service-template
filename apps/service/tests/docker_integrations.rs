use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::config::{AmqpConfig, AwsConfig, BullmqConfig};
use app::infrastructure::messaging::{PermissionsPayload, UserCreatedPayload, build_aws_clients};
use app::infrastructure::{HealthcheckStatus, HealthcheckStore};
use app::modules::users::{
    PermissionConsumer, PermissionPublisher, PermissionsService,
    SERVICE_TEMPLATE_USER_EVENTS_QUEUE, USER_EVENTS_TOPIC, User, UserEventConsumer,
    UserEventPublisher, UserImportJobPayload, UserImportQueue, UserImportWorker, UserService,
};
use laravel::Application;
use laravel::testing::prelude::*;
use service_api_contracts::CreateUserRequestBody;

fn docker_app() -> Application {
    let db_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgresql://serviceuser:pass@127.0.0.1:5432/service_db_test".to_owned()
    });
    let redis_url = std::env::var("REDIS_URL")
        .unwrap_or_else(|_| "redis://:sOmE_sEcUrE_pAsS@127.0.0.1:6379".to_owned());

    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("DB_CONNECTION", "postgres"),
            ("DATABASE_URL", db_url.as_str()),
            ("CACHE_STORE", "redis"),
            ("REDIS_URL", redis_url.as_str()),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .create()
}

/// Requires `apps/service/docker-compose.yml` running (Postgres, Redis, `RabbitMQ`, Fauxqs).
#[laravel::test(app = docker_app)]
#[ignore = "requires docker compose stack (postgres, redis, rabbitmq, fauxqs)"]
async fn docker_healthchecks_verify_postgres_and_redis(app: Application) -> laravel::Result<()> {
    let store = app.resolve::<HealthcheckStore>().await;
    store.refresh_all().await;

    let snap = store.snapshot();
    assert_eq!(snap["postgres"].status, HealthcheckStatus::Healthy);
    assert_eq!(snap["redis"].status, HealthcheckStatus::Healthy);

    app.get("/health")
        .await
        .assert_ok()
        .assert_json_path("checks.postgres", "HEALTHY")
        .assert_json_path("checks.redis", "HEALTHY");

    Ok(())
}

/// Verifies official Rust `BullMQ` (`bullmq-official`) enqueues to Redis and processes jobs into PostgreSQL.
#[laravel::test(app = docker_app)]
#[ignore = "requires docker compose stack (postgres, redis)"]
async fn docker_bullmq_user_import_job_persists_user_in_postgres(
    app: Application,
) -> laravel::Result<()> {
    app.command("migrate --force").await.assert_successful();

    let bullmq_config = app.config().section::<BullmqConfig>().clone();
    let email = format!("bullmq-{}@example.com", uuid::Uuid::now_v7());

    let worker = UserImportWorker::start(app.clone(), &bullmq_config).await?;
    let queue = UserImportQueue::connect(&bullmq_config).await?;

    queue
        .enqueue(&UserImportJobPayload {
            name: "BullMQ Rust User".to_owned(),
            age: 34,
            email: email.clone(),
            internal_note: "imported-via-bullmq-rust".to_owned(),
            metadata: None,
        })
        .await?;

    let mut found = None;
    for _ in 0..50 {
        if let Some(user) = User::query().filter(User::email.eq(&email)).first().await? {
            found = Some(user);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    worker.close(5000).await?;

    let user = found.expect("BullMQ worker should have created the user in PostgreSQL");
    assert_eq!(user.name, "BullMQ Rust User");
    assert_eq!(user.age, Some(34));
    assert_eq!(user.internal_note, "imported-via-bullmq-rust");

    user.delete().await?;

    Ok(())
}

/// Verifies `RabbitMQ` (`lapin`) `PermissionConsumer` with `retryLater` until all referenced users exist.
#[laravel::test(app = docker_app)]
#[ignore = "requires docker compose stack (postgres, rabbitmq)"]
async fn docker_rabbitmq_permission_consumer_retries_until_user_exists(
    app: Application,
) -> laravel::Result<()> {
    app.command("migrate --force").await.assert_successful();

    let amqp_config = app.config().section::<AmqpConfig>().clone();
    let user_service = app.resolve::<UserService>().await;
    let permissions = app.resolve::<PermissionsService>().await;
    permissions.delete_all();

    let consumer = PermissionConsumer::start(app.clone(), &amqp_config).await?;
    let publisher = PermissionPublisher::connect(&amqp_config).await?;

    let created = user_service
        .create_user(CreateUserRequestBody {
            name: "AMQP User".to_owned(),
            age: Some(29),
            email: format!("amqp-{}@example.com", uuid::Uuid::now_v7()),
            internal_note: "amqp-test".to_owned(),
        })
        .await?;

    let uid = created.id.to_string();
    publisher
        .publish_added(PermissionsPayload {
            user_ids: vec![uid.clone()],
            permissions: vec!["users:read".to_owned(), "users:write".to_owned()],
        })
        .await?;

    let mut resolved = None;
    for _ in 0..50 {
        let map = permissions.get_user_permissions_bulk(std::slice::from_ref(&uid));
        if let Some(perms) = map.get(&uid) {
            resolved = Some(perms.clone());
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    consumer.stop().await;
    user_service.delete_user(&uid).await?;

    assert_eq!(resolved, Some(vec!["users:read".to_owned(), "users:write".to_owned()]));

    Ok(())
}

/// Verifies AWS SNS -> SQS (`aws-sdk-sns` + `aws-sdk-sqs`) against Fauxqs, including locate-only enforcement.
#[laravel::test(app = docker_app)]
#[ignore = "requires docker compose stack (fauxqs)"]
async fn docker_sns_sqs_user_event_consumer_delivers_and_enforces_locate_only(
    app: Application,
) -> laravel::Result<()> {
    let aws_config = app.config().section::<AwsConfig>().clone();
    let (sns, sqs) = build_aws_clients(&aws_config).await;

    // Missing topic must fail startup (locate-only guarantee).
    let missing = UserEventConsumer::start(
        app.clone(),
        sns.clone(),
        sqs.clone(),
        "nonexistent-topic",
        SERVICE_TEMPLATE_USER_EVENTS_QUEUE,
        None,
    )
    .await;
    assert!(missing.is_err(), "locate-only consumer must fail on missing topic");

    let received = Arc::new(Mutex::new(Vec::<UserCreatedPayload>::new()));
    let received_clone = Arc::clone(&received);

    let consumer = UserEventConsumer::start(
        app.clone(),
        sns.clone(),
        sqs.clone(),
        USER_EVENTS_TOPIC,
        SERVICE_TEMPLATE_USER_EVENTS_QUEUE,
        Some(Arc::new(move |payload| {
            received_clone.lock().unwrap().push(payload);
        })),
    )
    .await?;

    let publisher = UserEventPublisher::locate(sns, USER_EVENTS_TOPIC).await?;
    let expected = UserCreatedPayload {
        user_id: uuid::Uuid::now_v7().to_string(),
        name: "SQS User".to_owned(),
        email: "sqs-user@example.com".to_owned(),
    };
    publisher.publish_user_created(expected.clone()).await?;

    let mut matched = false;
    for _ in 0..50 {
        if received.lock().unwrap().iter().any(|p| p.user_id == expected.user_id) {
            matched = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    consumer.stop().await;
    assert!(matched, "expected UserEventConsumer to receive user.created event from SNS/SQS");

    Ok(())
}
