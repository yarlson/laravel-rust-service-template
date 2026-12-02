use laravel::Application;
use laravel::config::Section;
use laravel::console::{Console, command};

use crate::config::{AmqpConfig, AwsConfig, BullmqConfig};
use crate::infrastructure::messaging::build_aws_clients;
use crate::modules::users::{
    PermissionConsumer, SERVICE_TEMPLATE_USER_EVENTS_QUEUE, USER_EVENTS_TOPIC, UserEventConsumer,
    UserImportWorker,
};

/// Run `BullMQ`, `RabbitMQ`, and AWS SNS/SQS consumers with graceful shutdown on SIGTERM/SIGINT.
///
/// # Errors
///
/// Returns an error if registering shutdown handlers or starting any enabled consumer fails.
#[command("consumers:work", long_running)]
pub async fn run_consumers(
    app: &Application,
    bullmq_config: Section<BullmqConfig>,
    amqp_config: Section<AmqpConfig>,
    aws_config: Section<AwsConfig>,
    console: &mut Console,
) -> laravel::Result<()> {
    let shutdown = console.trap_shutdown()?;

    let bullmq_worker = if bullmq_config.enabled {
        console.info("Starting BullMQ UserImportJob worker...");
        Some(UserImportWorker::start(app.clone(), &bullmq_config).await?)
    } else {
        None
    };

    let permission_consumer = if amqp_config.enabled {
        console.info("Starting RabbitMQ PermissionConsumer...");
        Some(PermissionConsumer::start(app.clone(), &amqp_config).await?)
    } else {
        None
    };

    let user_event_consumer = if aws_config.sns_sqs_enabled {
        console.info("Starting AWS SNS/SQS UserEventConsumer...");
        let (sns, sqs) = build_aws_clients(&aws_config).await;
        Some(
            UserEventConsumer::start(
                app.clone(),
                sns,
                sqs,
                USER_EVENTS_TOPIC,
                SERVICE_TEMPLATE_USER_EVENTS_QUEUE,
                None,
            )
            .await?,
        )
    } else {
        None
    };

    console.success("Consumers running. Press Ctrl+C to shut down.");
    shutdown.wait().await;
    console.info("Shutting down consumers...");

    if let Some(worker) = bullmq_worker {
        let _ = worker.close(5000).await;
    }
    if let Some(consumer) = permission_consumer {
        consumer.stop().await;
    }
    if let Some(consumer) = user_event_consumer {
        consumer.stop().await;
    }

    Ok(())
}
