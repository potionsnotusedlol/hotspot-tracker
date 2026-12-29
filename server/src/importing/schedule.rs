//! Background work of the import: the worker, the scheduled file and the nightly statistics.

use std::path::Path;
use std::str::FromStr as _;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Utc};
use cron::Schedule;
use sqlx::PgPool;

use crate::error::ErrorCode;
use crate::importing::dataset::Dataset;
use crate::importing::jobs::{ImportLauncher as _, Receipt, Submission};
use crate::importing::launcher::FileImportLauncher;
use crate::importing::worker::ImportWorker;

/// Moscow has had no daylight saving time since 2014.
pub fn moscow() -> FixedOffset {
    FixedOffset::east_opt(3 * 60 * 60).expect("three hours are a valid offset")
}

/// Reads an expression of six fields, from the second to the day of the week, in which days are
/// numbered from Sunday as 0 or 7, or named.
pub fn parse_cron(expression: &str) -> anyhow::Result<Schedule> {
    let mut fields: Vec<String> = expression.split_whitespace().map(str::to_owned).collect();
    if let [_, _, _, _, _, day] = fields.as_mut_slice() {
        *day = named_days(day);
    }
    Ok(Schedule::from_str(&fields.join(" "))?)
}

/// The parser numbers the days from Sunday as 1, so numbers are replaced by names.
fn named_days(field: &str) -> String {
    const NAMES: [&str; 8] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];
    let name = |day: &str| match day.parse::<usize>() {
        Ok(number) if number < NAMES.len() => NAMES[number].to_owned(),
        _ => day.to_owned(),
    };
    let item = |item: &str| {
        let (range, step) = match item.split_once('/') {
            Some((range, step)) => (range, format!("/{step}")),
            None => (item, String::new()),
        };
        match range.split_once('-') {
            // Sunday ends the week here and starts it in the parser.
            Some((from, "7")) if from != "0" => format!("{}-SAT{step},SUN", name(from)),
            Some((from, to)) => format!("{}-{}{step}", name(from), name(to)),
            None => format!("{}{step}", name(range)),
        }
    };
    field.split(',').map(item).collect::<Vec<_>>().join(",")
}

/// Calls `job` at every time of the schedule in Moscow, one call at a time.
pub async fn run_on_schedule<F>(schedule: Schedule, mut job: impl FnMut() -> F)
where
    F: Future<Output = ()>,
{
    let mut last: DateTime<FixedOffset> = Utc::now().with_timezone(&moscow());
    loop {
        // Not before the last time, so that an early wake-up does not repeat it.
        let after = last.max(Utc::now().with_timezone(&moscow()));
        let Some(next) = schedule.after(&after).next() else {
            return;
        };
        let delay = next.with_timezone(&Utc) - Utc::now();
        tokio::time::sleep(delay.to_std().unwrap_or_default()).await;
        last = next;
        job().await;
    }
}

/// Processes queued files, waiting `pause` between the rounds.
pub async fn run_worker(worker: ImportWorker, pause: Duration) {
    loop {
        if let Err(error) = worker.poll().await {
            tracing::warn!(%error, "import processing failed");
        }
        tokio::time::sleep(pause).await;
    }
}

/// Refreshes the Wi-Fi statistics of the administrative areas (FR-DB-06).
pub async fn refresh_statistics(pool: &PgPool) {
    if let Err(error) = sqlx::query("SELECT public.refresh_wifi_stats()")
        .execute(pool)
        .await
    {
        tracing::warn!(%error, "statistics were not refreshed");
    }
}

/// Queues a local file, without an actor.
pub async fn submit_file(
    launcher: &FileImportLauncher,
    file: &Path,
    dataset: Dataset,
    scheduled: bool,
) -> anyhow::Result<Option<Receipt>> {
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow::anyhow!("The import file has no name"))?;
    let mut content = tokio::fs::File::open(file).await?;
    let submission = Submission {
        dataset,
        file_name: name.into(),
        content: &mut content,
        encoding: None,
        delimiter: None,
    };
    let result = if scheduled {
        launcher.submit_scheduled(submission).await
    } else {
        launcher.submit_cli(submission).await
    };
    match result {
        Ok(receipt) => {
            tracing::info!("Accepted import {}", receipt.id);
            Ok(Some(receipt))
        }
        // The next occurrence tries again; the active job is left alone.
        Err(error) if scheduled && error.code == ErrorCode::ImportInProgress => Ok(None),
        Err(error) => Err(anyhow::anyhow!("{}: {}", error.code.title(), error.detail)),
    }
}

/// One occurrence of the configured import.
pub async fn submit_scheduled_file(
    launcher: Arc<FileImportLauncher>,
    file: std::path::PathBuf,
    dataset: Dataset,
) {
    if let Err(error) = submit_file(&launcher, &file, dataset, true).await {
        tracing::warn!(%error, "the scheduled import was not accepted");
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Datelike as _, TimeZone as _, Weekday};

    use super::*;

    fn next_days(expression: &str, count: usize) -> Vec<Weekday> {
        // A Sunday.
        let start = moscow().with_ymd_and_hms(2026, 12, 27, 12, 0, 0).unwrap();
        parse_cron(expression)
            .unwrap()
            .after(&start)
            .take(count)
            .map(|time| time.weekday())
            .collect()
    }

    #[test]
    fn days_of_the_week_count_from_sunday_as_zero_or_seven() {
        use Weekday::{Fri, Mon, Sat, Sun, Tue};
        assert_eq!(next_days("0 0 3 * * 1", 2), [Mon, Mon]);
        assert_eq!(next_days("0 0 3 * * MON", 1), [Mon]);
        assert_eq!(next_days("0 0 3 * * 0", 1), [Sun]);
        assert_eq!(next_days("0 0 3 * * 7", 1), [Sun]);
        assert_eq!(next_days("0 0 3 * * 5-7", 3), [Fri, Sat, Sun]);
        assert_eq!(next_days("0 0 3 * * 1,2", 2), [Mon, Tue]);
    }

    #[test]
    fn times_are_in_moscow() {
        let start = Utc.with_ymd_and_hms(2026, 12, 27, 1, 0, 0).unwrap();
        let next = parse_cron("0 0 3 * * *")
            .unwrap()
            .after(&start.with_timezone(&moscow()))
            .next()
            .unwrap();
        assert_eq!(
            next.with_timezone(&Utc).to_rfc3339(),
            "2026-12-28T00:00:00+00:00"
        );
        assert!(parse_cron("every night").is_err());
    }
}
