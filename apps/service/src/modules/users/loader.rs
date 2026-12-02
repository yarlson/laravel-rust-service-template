use std::sync::Arc;
use std::time::Duration;

use laravel::container::singleton;
use laravel::redis;
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use moka::future::Cache;
use tokio::sync::watch;

use crate::modules::users::User;

const IN_MEMORY_MAX_CAPACITY: u64 = 1_000;
const IN_MEMORY_TTL: Duration = Duration::from_mins(5);
const REDIS_TTL: Duration = Duration::from_hours(1);
const REDIS_PREFIX: &str = "layered-loader:users:";
pub const USER_CACHE_INVALIDATION_CHANNEL: &str = "user-cache-notifications";

/// Multi-tier user cache mirroring `layered-loader`:
/// - L1: in-memory `moka` async cache (max 1000 items, 5m TTL)
/// - L2: Redis JSON cache (`layered-loader:users:<id>`, 1h TTL)
/// - L3: PostgreSQL / SQLite database via `User::find`
/// - Cross-instance invalidation via Redis Pub/Sub on `user-cache-notifications`
pub struct UserLoader {
    memory: Cache<String, Option<User>>,
    redis_enabled: bool,
    shutdown: watch::Sender<bool>,
}

#[singleton]
async fn user_loader() -> laravel::Result<UserLoader> {
    let redis_enabled = laravel::config().cache.default == "redis";
    Ok(UserLoader::new(redis_enabled))
}

impl UserLoader {
    #[must_use]
    pub fn new(redis_enabled: bool) -> Self {
        let (shutdown, _) = watch::channel(false);
        Self {
            memory: Cache::builder()
                .max_capacity(IN_MEMORY_MAX_CAPACITY)
                .time_to_live(IN_MEMORY_TTL)
                .build(),
            redis_enabled,
            shutdown,
        }
    }

    pub async fn get_in_memory_only(&self, user_id: &str) -> Option<User> {
        self.memory.get(user_id).await.flatten()
    }

    /// Loads a user through L1 in-memory cache, optional L2 Redis cache, and L3 database.
    ///
    /// # Errors
    ///
    /// Returns an error if the database lookup fails. Redis cache errors are logged and fall
    /// through to the database.
    pub async fn get(&self, user_id: &str) -> laravel::Result<Option<User>> {
        if let Some(cached) = self.memory.get(user_id).await {
            return Ok(cached);
        }

        if self.redis_enabled
            && let Some(user) = Self::read_redis(user_id).await
        {
            self.memory.insert(user_id.to_owned(), Some(user.clone())).await;
            return Ok(Some(user));
        }

        let Ok(uuid) = Uuid::parse_str(user_id) else {
            return Ok(None);
        };

        let user = User::find(uuid).await?;

        if let Some(ref found) = user {
            self.memory.insert(user_id.to_owned(), Some(found.clone())).await;
            if self.redis_enabled {
                Self::write_redis(user_id, found).await;
            }
        }

        Ok(user)
    }

    pub async fn invalidate(&self, user_id: &str) {
        self.memory.invalidate(user_id).await;

        if self.redis_enabled {
            let key = format!("{REDIS_PREFIX}{user_id}");
            if let Err(err) = redis::del(&key).await {
                tracing::warn!(%err, key, "Failed to delete user from Redis cache");
            }
            if let Err(err) = Self::publish_invalidation(user_id).await {
                tracing::warn!(%err, user_id, "Failed to publish user cache invalidation");
            }
        }
    }

    pub async fn clear_memory(&self) {
        self.memory.invalidate_all();
        self.memory.run_pending_tasks().await;
    }

    /// Starts a background Redis Pub/Sub listener that evicts L1 cache entries invalidated
    /// by peer instances.
    #[must_use]
    pub fn start_invalidation_listener(self: &Arc<Self>) -> Option<tokio::task::JoinHandle<()>> {
        if !self.redis_enabled {
            return None;
        }

        let loader = Arc::clone(self);
        let mut shutdown_rx = self.shutdown.subscribe();

        Some(laravel::task::spawn(async move {
            let mut messages = match redis::default_connection() {
                Ok(conn) => match conn.subscribe(USER_CACHE_INVALIDATION_CHANNEL).await {
                    Ok(stream) => stream,
                    Err(err) => {
                        tracing::warn!(%err, "Failed to subscribe to user cache invalidation channel");
                        return;
                    }
                },
                Err(err) => {
                    tracing::warn!(%err, "Could not resolve Redis connection for user cache");
                    return;
                }
            };

            loop {
                if *shutdown_rx.borrow() {
                    break;
                }
                tokio::select! {
                    biased;
                    _ = shutdown_rx.changed() => break,
                    msg = messages.next() => {
                        match msg {
                            Some(message) => {
                                let user_id = message.text();
                                loader.memory.invalidate(user_id.as_ref()).await;
                            }
                            None => break,
                        }
                    }
                }
            }
        }))
    }

    pub fn stop_invalidation_listener(&self) {
        let _ = self.shutdown.send(true);
    }

    async fn read_redis(user_id: &str) -> Option<User> {
        let key = format!("{REDIS_PREFIX}{user_id}");
        match redis::get(&key).await {
            Ok(Some(raw)) => serde_json::from_str(&raw).ok(),
            Ok(None) => None,
            Err(err) => {
                tracing::warn!(%err, key, "Redis L2 cache read failed; falling back to DB");
                None
            }
        }
    }

    async fn write_redis(user_id: &str, user: &User) {
        let key = format!("{REDIS_PREFIX}{user_id}");
        match serde_json::to_string(user) {
            Ok(json) => {
                if let Err(err) = redis::set_ex(&key, json, REDIS_TTL).await {
                    tracing::warn!(%err, key, "Redis L2 cache write failed");
                }
            }
            Err(err) => {
                tracing::warn!(%err, key, "Failed to serialize user for Redis L2 cache");
            }
        }
    }

    async fn publish_invalidation(user_id: &str) -> laravel::Result<()> {
        redis::default_connection()?.publish(USER_CACHE_INVALIDATION_CHANNEL, user_id).await?;
        Ok(())
    }
}
