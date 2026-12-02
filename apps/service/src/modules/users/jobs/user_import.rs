use std::fmt;
use std::sync::Arc;

use bullmq::options::RedisConnectionOptions;
use bullmq::worker::CancellationToken;
use bullmq::{Job, Queue, QueueOptions, Worker, WorkerOptions};
use laravel::Application;
use laravel::console::clap;
use serde::{Deserialize, Serialize};
use serde_json::json;
use service_api_contracts::CreateUserRequestBody;

use crate::config::BullmqConfig;
use crate::modules::users::UserService;

pub const USER_IMPORT_QUEUE_ID: &str = "UserImportJob";

/// Valid `BullMQ` queue states for inspecting jobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum BullmqJobState {
    Active,
    Waiting,
    Delayed,
    Completed,
    Failed,
    Prioritized,
}

impl BullmqJobState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Waiting => "waiting",
            Self::Delayed => "delayed",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Prioritized => "prioritized",
        }
    }
}

impl fmt::Display for BullmqJobState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobMetadata {
    #[serde(default)]
    pub correlation_id: Option<String>,
}

/// Payload schema wire-compatible with `node-service-template`'s `USER_IMPORT_JOB_PAYLOAD`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserImportJobPayload {
    pub name: String,
    pub age: i32,
    pub email: String,
    pub internal_note: String,
    #[serde(default)]
    pub metadata: Option<JobMetadata>,
}

/// `BullMQ` producer for `UserImportJob` (wire-compatible with `Node.js` `BullMQ` queues).
pub struct UserImportQueue {
    queue: Queue,
}

impl UserImportQueue {
    /// Connects a `BullMQ` queue producer to Redis using `config`.
    ///
    /// # Errors
    ///
    /// Returns an error if the Redis connection or queue initialization fails.
    pub async fn connect(config: &BullmqConfig) -> laravel::Result<Self> {
        let opts = QueueOptions {
            connection: RedisConnectionOptions::new().url(&config.redis_url),
            prefix: config.prefix.clone(),
            ..Default::default()
        };

        let queue = Queue::with_options(USER_IMPORT_QUEUE_ID, opts).await?;
        Ok(Self { queue })
    }

    /// Serializes and enqueues a new `UserImportJob`.
    ///
    /// # Errors
    ///
    /// Returns an error if payload serialization or the Redis `BullMQ` enqueue fails.
    pub async fn enqueue(&self, payload: &UserImportJobPayload) -> laravel::Result<Job> {
        let value = serde_json::to_value(payload)?;
        let job = self.queue.add(USER_IMPORT_QUEUE_ID, value).await?;
        Ok(job)
    }

    /// Lists jobs in the given `state` within the inclusive index range `[start, end]`.
    ///
    /// # Errors
    ///
    /// Returns an error if querying Redis for the requested queue state fails.
    pub async fn list_jobs(
        &self,
        state: BullmqJobState,
        start: i64,
        end: i64,
    ) -> laravel::Result<Vec<Job>> {
        let jobs = match state {
            BullmqJobState::Active => self.queue.get_active(start, end).await?,
            BullmqJobState::Waiting => self.queue.get_waiting(start, end).await?,
            BullmqJobState::Delayed => self.queue.get_delayed(start, end).await?,
            BullmqJobState::Completed => self.queue.get_completed(start, end).await?,
            BullmqJobState::Failed => self.queue.get_failed(start, end).await?,
            BullmqJobState::Prioritized => self.queue.get_prioritized(start, end).await?,
        };

        Ok(jobs)
    }

    #[must_use]
    pub fn inner(&self) -> &Queue {
        &self.queue
    }
}

/// `BullMQ` worker processing `UserImportJob` items (concurrency = 10 by default).
pub struct UserImportWorker {
    worker: Worker,
}

impl UserImportWorker {
    /// Starts a `BullMQ` worker loop processing `UserImportJob` items within `app`.
    ///
    /// # Errors
    ///
    /// Returns an error if the Redis connection or worker startup fails.
    pub async fn start(app: Application, config: &BullmqConfig) -> laravel::Result<Self> {
        let opts = WorkerOptions {
            connection: RedisConnectionOptions::new().url(&config.redis_url),
            prefix: config.prefix.clone(),
            concurrency: config.user_import_concurrency.max(1),
            ..Default::default()
        };

        let app = Arc::new(app);
        let worker = Worker::with_options(
            USER_IMPORT_QUEUE_ID,
            move |job: Job, _token: CancellationToken| {
                let app = Arc::clone(&app);
                async move {
                    let payload: UserImportJobPayload = serde_json::from_value(job.data().clone())
                        .map_err(|err| {
                            bullmq::Error::Unrecoverable(format!(
                                "Invalid UserImportJob payload: {err}"
                            ))
                        })?;

                    let correlation_id = payload
                        .metadata
                        .as_ref()
                        .and_then(|m| m.correlation_id.clone())
                        .unwrap_or_else(|| uuid::Uuid::now_v7().to_string());

                    let created_id = app
                        .scope(async move || {
                            laravel::context::add("correlation_id", correlation_id);

                            let user_service = laravel::resolve::<UserService>().await?;
                            let user = user_service
                                .create_user(CreateUserRequestBody {
                                    name: payload.name,
                                    age: Some(payload.age),
                                    email: payload.email,
                                    internal_note: payload.internal_note,
                                })
                                .await?;

                            tracing::info!(user.id = %user.id, "Created new user from BullMQ job");

                            Ok::<String, laravel::Error>(user.id.to_string())
                        })
                        .await
                        .map_err(|err| bullmq::Error::ProcessingError(err.to_string()))?;

                    Ok(json!({ "userId": created_id }))
                }
            },
            opts,
        )
        .await?;

        Ok(Self { worker })
    }

    /// Gracefully stops the worker, waiting up to `timeout_ms` for active jobs to complete.
    ///
    /// # Errors
    ///
    /// Returns an error if closing the underlying `BullMQ` worker fails.
    pub async fn close(&self, timeout_ms: u64) -> laravel::Result<()> {
        self.worker.close(timeout_ms).await?;
        Ok(())
    }

    #[must_use]
    pub fn inner(&self) -> &Worker {
        &self.worker
    }
}

#[cfg(test)]
mod tests {
    use super::BullmqJobState;

    #[test]
    fn job_state_display_matches_bullmq_state_names() {
        assert_eq!(BullmqJobState::Active.to_string(), "active");
        assert_eq!(BullmqJobState::Waiting.to_string(), "waiting");
        assert_eq!(BullmqJobState::Delayed.to_string(), "delayed");
        assert_eq!(BullmqJobState::Completed.to_string(), "completed");
        assert_eq!(BullmqJobState::Failed.to_string(), "failed");
        assert_eq!(BullmqJobState::Prioritized.to_string(), "prioritized");
    }
}
