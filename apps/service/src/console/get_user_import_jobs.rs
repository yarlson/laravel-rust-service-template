use laravel::config::Section;
use laravel::console::{Console, command};

use crate::config::BullmqConfig;
use crate::modules::users::{BullmqJobState, UserImportQueue};

/// Inspect `BullMQ` jobs in the `UserImportJob` queue (mirrors `scripts/cmd/getUserImportJobs.ts`).
///
/// # Errors
///
/// Returns an error if connecting to Redis or listing jobs from `BullMQ` fails.
#[command("jobs:user-import")]
pub async fn get_user_import_jobs(
    /// Queue state to inspect.
    #[arg(long, value_enum, default_value_t = BullmqJobState::Active)]
    queue: BullmqJobState,
    /// Maximum number of jobs to fetch.
    #[arg(long, default_value_t = 50)]
    limit: i64,
    config: Section<BullmqConfig>,
    console: &mut Console,
) -> laravel::Result<()> {
    let client = UserImportQueue::connect(&config).await?;
    let jobs = client.list_jobs(queue, 0, limit.saturating_sub(1)).await?;

    console.info(format!("Found {} job(s) in UserImportJob ({queue})", jobs.len()));

    for job in jobs {
        console.line(format!("{} [{}] {}", job.id(), job.name(), job.data()));
    }

    Ok(())
}
