use std::sync::{Arc, Mutex};

use app::modules::users::{
    delete_old_users, process_log_files, process_log_files_with, send_emails,
};
use laravel::cache;
use laravel::testing::prelude::*;

#[laravel::test]
async fn delete_old_users_acquires_and_releases_exclusive_lock(
    _app: Application,
) -> laravel::Result<()> {
    // First run acquires and releases lock.
    assert!(delete_old_users().await?);
    // Second run succeeds immediately because the lock was released.
    assert!(delete_old_users().await?);

    // If another node holds the lock, execution is skipped.
    let held = cache::lock("DeleteOldUsersJob:locks:exclusive", 60.seconds())?;
    assert!(held.acquire().await?);
    assert!(!delete_old_users().await?);
    held.release().await?;

    Ok(())
}

#[laravel::test]
async fn process_log_files_uses_per_item_ttl_locks(_app: Application) -> laravel::Result<()> {
    let processed = Arc::new(Mutex::new(Vec::<String>::new()));
    let processed_clone = Arc::clone(&processed);

    let files = ["file-a.log", "file-b.log", "file-a.log"];
    let count = process_log_files_with(
        |idx| {
            let item = files.get(idx).map(|s| (*s).to_owned());
            async move { Ok(item) }
        },
        move |file| {
            let processed = Arc::clone(&processed_clone);
            async move {
                processed.lock().unwrap().push(file);
                Ok(())
            }
        },
    )
    .await?;

    assert_eq!(count, 2);
    assert_eq!(*processed.lock().unwrap(), vec!["file-a.log".to_owned(), "file-b.log".to_owned()]);

    // Default stub also runs cleanly.
    assert_eq!(process_log_files().await?, 1);

    Ok(())
}

#[laravel::test]
async fn send_emails_holds_cooldown_lock_after_success(_app: Application) -> laravel::Result<()> {
    assert!(send_emails().await?);
    // Cooldown lock stays held after success so another node won't re-run immediately.
    assert!(!send_emails().await?);

    Ok(())
}
