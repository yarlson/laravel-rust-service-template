use std::future::Future;

use laravel::cache;
use laravel::prelude::*;

const LOCK_TIMEOUT_SECS: i64 = 60;
const SEND_EMAILS_COOLDOWN_SECS: i64 = 3600;
const FILE_PROCESSING_BATCH_SIZE: usize = 20;

/// Cluster-wide mutually exclusive periodic job (mirrors `DeleteOldUsersJob.ts`).
/// Acquires an atomic distributed lock via `laravel::cache::lock` and releases it on completion.
///
/// # Errors
///
/// Returns an error if acquiring the distributed lock fails.
pub async fn delete_old_users() -> laravel::Result<bool> {
    let lock = cache::lock("DeleteOldUsersJob:locks:exclusive", LOCK_TIMEOUT_SECS.seconds())?;

    if !lock.acquire().await? {
        tracing::debug!("DeleteOldUsersJob already running in another node, skipping");
        return Ok(false);
    }

    let result: laravel::Result<()> = async {
        tracing::info!("Running DeleteOldUsersJob");
        Ok(())
    }
    .await;

    let _ = lock.release().await;
    result?;

    Ok(true)
}

/// Per-item distributed-lock batch processor (mirrors `ProcessLogFilesJob.ts`).
/// Processes up to 20 items per run, acquiring a per-file lock `ProcessLogFilesJob:locks:log:<file>`.
/// Intentionally leaves each lock to expire via TTL rather than releasing early so poison files
/// cannot hot-loop across nodes.
///
/// # Errors
///
/// Returns an error if acquiring a per-item lock or processing a file fails.
pub async fn process_log_files() -> laravel::Result<usize> {
    process_log_files_with(
        |index| async move { if index == 0 { Ok(Some("someData".to_owned())) } else { Ok(None) } },
        |_file| async move { Ok(()) },
    )
    .await
}

/// Processes a batch of files supplied by `next_file` using per-item TTL distributed locks.
///
/// # Errors
///
/// Returns an error if `next_file`, lock acquisition, or `process_file` returns an error.
pub async fn process_log_files_with<Fetch, FetchFut, Process, ProcessFut>(
    mut next_file: Fetch,
    mut process_file: Process,
) -> laravel::Result<usize>
where
    Fetch: FnMut(usize) -> FetchFut,
    FetchFut: Future<Output = laravel::Result<Option<String>>>,
    Process: FnMut(String) -> ProcessFut,
    ProcessFut: Future<Output = laravel::Result<()>>,
{
    let mut processed = 0;

    for idx in 0..FILE_PROCESSING_BATCH_SIZE {
        let Some(file) = next_file(idx).await? else {
            tracing::debug!("Nothing left to process in ProcessLogFilesJob");
            break;
        };

        let lock_key = format!("ProcessLogFilesJob:locks:log:{file}");
        let lock = cache::lock(&lock_key, LOCK_TIMEOUT_SECS.seconds())?;

        if !lock.acquire().await? {
            continue;
        }

        // Deliberately do not release lock on completion/error; TTL prevents poison-file hot loops.
        process_file(file).await?;
        processed += 1;
    }

    Ok(processed)
}

/// Cron-scheduled periodic job with post-success cooldown lock (mirrors `SendEmailsJob.ts`).
/// Acquires an exclusive lock while running, then refreshes it to a 1-hour cooldown on success.
///
/// # Errors
///
/// Returns an error if acquiring the distributed lock fails.
pub async fn send_emails() -> laravel::Result<bool> {
    let lock = cache::lock("SendEmailsJob:locks:exclusive", LOCK_TIMEOUT_SECS.seconds())?;

    if !lock.acquire().await? {
        tracing::debug!("SendEmailsJob already running in another node, skipping");
        return Ok(false);
    }

    tracing::info!("Running SendEmailsJob");

    // Hold lock for 1 hour after success to avoid re-running across nodes in the same window.
    let _ = lock.refresh_for(SEND_EMAILS_COOLDOWN_SECS.seconds()).await;

    Ok(true)
}
