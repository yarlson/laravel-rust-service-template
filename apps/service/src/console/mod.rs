pub mod generate_jwt;
pub mod generate_openapi;
pub mod get_user_import_jobs;
pub mod workers;

use laravel::config::Config;
use laravel::schedule::{self, Schedule};

use crate::config::JobsConfig;
use crate::modules::users::{delete_old_users, process_log_files, send_emails};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule, config: &Config) {
    let jobs = config.section::<JobsConfig>();

    schedule
        .call(async || {
            delete_old_users().await?;
            Ok(())
        })
        .name("delete-old-users")
        .every_minute()
        .on_one_runner();

    schedule
        .call(async || {
            process_log_files().await?;
            Ok(())
        })
        .name("process-log-files")
        .every_minute()
        .on_one_runner();

    schedule
        .call(async || {
            send_emails().await?;
            Ok(())
        })
        .name("send-emails")
        .cron(&jobs.send_emails_cron)
        .on_one_runner();
}
