use laravel::config::redis::{ConnectionConfig, Redis};
use laravel::config::{self, Env};

#[config::section]
fn redis(env: &Env) -> Redis {
    let mut redis = Redis::from_env(env);

    let scheduler_url: String = env
        .get("SCHEDULER_REDIS_URL")
        .or_else(|| env.get("REDIS_URL"))
        .unwrap_or_else(|| "redis://127.0.0.1:6379".to_owned());

    let scheduler_db: u32 = env.get("SCHEDULER_REDIS_DB").unwrap_or(0);

    redis.add_connection("scheduler", ConnectionConfig::new(scheduler_url).database(scheduler_db));

    redis
}
