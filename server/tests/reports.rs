//! Excel files, the report queue, access to reports and retention (FR-REP-01..07).

mod common;
mod fakes;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use calamine::{Data, Reader as _, Xlsx, open_workbook};
use chrono::{TimeDelta, Utc};
use common::TestApp;
use fakes::{FakeAccessPoints, FakeStats, FakeUsage, point};
use hotspot_server::ports::{CatalogFilter, PortError, Ports, TransportType, UsageSummary};
use hotspot_server::reports::excel::ReportWriter;
use hotspot_server::reports::job::{self, ReportJob};
use hotspot_server::reports::params::ReportParams;
use hotspot_server::reports::service::{
    QUEUE_CAPACITY, ReportError, ReportQueue, ReportService, ReportWorker, spawn_workers,
};
use hotspot_server::reports::{ReportStatus, ReportType};
use uuid::Uuid;

fn empty() -> ReportParams {
    ReportParams::default()
}

fn area(name: &str, district: Option<&str>) -> ReportParams {
    ReportParams {
        adm_area: Some(name.to_owned()),
        district: district.map(str::to_owned),
        ..ReportParams::default()
    }
}

fn access_point(id: i64) -> ReportParams {
    ReportParams {
        access_point_id: Some(id),
        ..ReportParams::default()
    }
}

/// A directory of its own, so that tests do not see each other's files.
fn directory() -> PathBuf {
    std::env::temp_dir().join(format!("reports-{}", Uuid::new_v4().simple()))
}

async fn write(ports: &Ports, kind: ReportType, params: &ReportParams) -> PathBuf {
    let target = directory().join("report.xlsx");
    ReportWriter::new(ports)
        .write(kind, params, &target)
        .await
        .unwrap();
    target
}

fn sheet_names(file: &Path) -> Vec<String> {
    let book: Xlsx<_> = open_workbook(file).unwrap();
    book.sheet_names()
}

/// The cells of a sheet as text; numbers are written without a fraction when they are whole.
fn rows(file: &Path, sheet: &str) -> Vec<Vec<String>> {
    let mut book: Xlsx<_> = open_workbook(file).unwrap();
    book.worksheet_range(sheet)
        .unwrap()
        .rows()
        .map(|row| {
            row.iter()
                .map(|cell| match cell {
                    Data::Empty => String::new(),
                    other => other.to_string(),
                })
                .collect()
        })
        .collect()
}

fn column(rows: &[Vec<String>], index: usize) -> Vec<&str> {
    rows.iter().map(|row| row[index].as_str()).collect()
}

#[tokio::test]
async fn an_access_point_report_has_the_card_and_both_day_profiles() {
    let hours = |factor: u32| (0..24).map(|h| f64::from(h * factor)).collect::<Vec<_>>();
    let ports = Ports {
        access_points: Arc::new(FakeAccessPoints {
            total: 9,
            profiles: Some((hours(10), hours(3))),
            ..FakeAccessPoints::default()
        }),
        ..Ports::demo()
    };
    let file = write(&ports, ReportType::AccessPoint, &access_point(5)).await;

    assert_eq!(sheet_names(&file), ["Точка", "Нагрузка по часам"]);
    let card = rows(&file, "Точка");
    for value in [
        "Point 5",
        "Address 5",
        "Area A",
        "District A",
        "150",
        "121",
        "55.75",
    ] {
        assert!(column(&card, 1).contains(&value), "no {value} in {card:?}");
    }
    assert!(
        column(&card, 0)
            .iter()
            .any(|title| title.contains("оценка"))
    );

    let hours = rows(&file, "Нагрузка по часам");
    assert_eq!(hours.len(), 25);
    assert!(hours[0][1].contains("оценка") && hours[0][2].contains("оценка"));
    assert_eq!(hours[19], ["18:00", "180", "54"]);
}

#[tokio::test]
async fn an_unknown_access_point_is_an_error_for_the_user() {
    let ports = Ports::demo();
    let error = ReportWriter::new(&ports)
        .write(
            ReportType::AccessPoint,
            &access_point(404),
            &directory().join("report.xlsx"),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, PortError::Rejected(message) if message == "Точка не найдена"));
}

#[tokio::test]
async fn a_district_report_reads_every_page_of_the_area() {
    let catalog = Arc::new(FakeAccessPoints {
        total: 1234,
        ..FakeAccessPoints::default()
    });
    let ports = Ports {
        access_points: catalog.clone(),
        stats: Arc::new(FakeStats {
            districts: vec![("District A", 1000), ("District B", 234)],
            ..FakeStats::default()
        }),
        ..Ports::demo()
    };
    let file = write(
        &ports,
        ReportType::District,
        &area("Area A", Some("District A")),
    )
    .await;

    let searches = catalog.searches.lock().unwrap();
    assert_eq!(searches.len(), 3);
    let expected = CatalogFilter {
        adm_area: Some("Area A".to_owned()),
        district: Some("District A".to_owned()),
        ..CatalogFilter::default()
    };
    assert_eq!(searches[0].0, expected);

    assert_eq!(sheet_names(&file), ["ТД", "Районы"]);
    let points = rows(&file, "ТД");
    assert_eq!(points.len(), 1235);
    assert_eq!(points[1][0], "Point 1");
    assert_eq!(points[1234][0], "Point 1234");
    assert!(points[0].iter().any(|title| title.contains("оценка")));
    let districts = rows(&file, "Районы");
    assert_eq!(districts[1], ["District A", "1000"]);
    assert_eq!(districts[2], ["District B", "234"]);
}

#[tokio::test]
async fn points_that_do_not_fit_on_one_sheet_continue_on_the_next() {
    let ports = Ports {
        access_points: Arc::new(FakeAccessPoints {
            total: 11,
            ..FakeAccessPoints::default()
        }),
        stats: Arc::new(FakeStats::default()),
        ..Ports::demo()
    };
    let file = directory().join("report.xlsx");
    ReportWriter::new(&ports)
        .with_max_rows_per_sheet(10)
        .write(ReportType::District, &area("Area A", None), &file)
        .await
        .unwrap();

    assert_eq!(sheet_names(&file), ["ТД", "ТД 2", "Районы"]);
    assert_eq!(rows(&file, "ТД").len(), 11);
    let second = rows(&file, "ТД 2");
    assert_eq!(second.len(), 2);
    assert_eq!(second[0][0], "Название");
    assert_eq!(second[1][0], "Point 11");
}

#[tokio::test]
async fn the_moscow_report_has_areas_distances_by_transport_and_the_top_fifty() {
    let stats = Arc::new(FakeStats {
        adm_areas: vec![("A", 3), ("B", 4)],
        buckets: vec![("0-100", 1), ("100-250", 2)],
        top: vec![point(1, "Point 1"), point(2, "Point 2")],
        ..FakeStats::default()
    });
    let ports = Ports {
        stats: stats.clone(),
        ..Ports::demo()
    };
    let file = write(&ports, ReportType::Moscow, &empty()).await;

    let calls = stats.calls();
    assert!(calls.contains(&"top_by_load 50".to_owned()), "{calls:?}");
    for kind in TransportType::ALL {
        let call = format!("by_stop_distance {}", kind.name());
        assert!(calls.contains(&call), "{calls:?}");
    }
    assert_eq!(
        sheet_names(&file),
        ["По округам", "По расстоянию", "Топ по нагрузке"]
    );
    assert_eq!(column(&rows(&file, "По округам"), 0), ["Округ", "A", "B"]);
    let distance = rows(&file, "По расстоянию");
    assert_eq!(distance.len(), TransportType::ALL.len() + 1);
    assert_eq!(distance[0][1..], ["0-100", "100-250"]);
    assert_eq!(distance[1], ["Автобус", "1", "2"]);
    let top = rows(&file, "Топ по нагрузке");
    assert_eq!(top.len(), 3);
    assert!(top[0][3].contains("оценка"));
}

#[tokio::test]
async fn the_usage_report_covers_thirty_days_unless_asked_otherwise() {
    for (days, expected) in [(None, 30), (Some(7), 7)] {
        let usage = Arc::new(FakeUsage {
            summary: UsageSummary {
                users: 11,
                web_requests: 22,
                api_requests: 33,
                bot_requests: 44,
                chat_requests: 55,
                errors: 6,
            },
            ..FakeUsage::default()
        });
        let ports = Ports {
            usage: usage.clone(),
            ..Ports::demo()
        };
        let params = ReportParams { days, ..empty() };
        let file = write(&ports, ReportType::Usage, &params).await;

        assert_eq!(*usage.periods.lock().unwrap(), [TimeDelta::days(expected)]);
        assert_eq!(sheet_names(&file), ["Использование"]);
        let values = rows(&file, "Использование");
        assert_eq!(
            column(&values, 1)[1..],
            [&expected.to_string(), "11", "22", "33", "44", "55", "6"]
        );
    }
}

/// A service whose queue nobody takes jobs from, and a registered user to own them.
struct Queue {
    app: TestApp,
    service: ReportService,
    queue: ReportQueue,
    owner: Uuid,
}

async fn queue() -> Queue {
    let app = TestApp::start().await;
    let registered = app.register("owner@example.com").await;
    let owner = registered.body["id"].as_str().unwrap().parse().unwrap();
    let (service, queue) = ReportService::new(app.pool.clone());
    Queue {
        app,
        service,
        queue,
        owner,
    }
}

async fn stored(queue: &Queue, id: Uuid) -> ReportJob {
    job::find(&queue.app.pool, id).await.unwrap().unwrap()
}

/// Saves a job in the given state without queueing it.
async fn saved(queue: &Queue, status: ReportStatus) -> ReportJob {
    let mut report = ReportJob::new(ReportType::Moscow, String::new(), queue.owner);
    job::insert(&queue.app.pool, &report).await.unwrap();
    match status {
        ReportStatus::Done => report.mark_done("/reports/r.xlsx".to_owned(), Utc::now()),
        ReportStatus::Failed => report.mark_failed("error", Utc::now()),
        other => report.status = other,
    }
    job::update(&queue.app.pool, &report).await.unwrap();
    report
}

#[tokio::test]
async fn a_request_saves_a_pending_job_of_the_owner_and_queues_it() {
    let mut queue = queue().await;
    let params = area("Area", Some("District"));
    let requested = queue
        .service
        .request(ReportType::District, &params, queue.owner, false)
        .await
        .unwrap();

    assert_eq!(queue.queue.try_recv().unwrap(), requested.id);
    let job = stored(&queue, requested.id).await;
    assert_eq!(job.status, ReportStatus::Pending);
    assert_eq!(job.user_id, queue.owner);
    assert_eq!(job.report_type, ReportType::District);
    assert!((Utc::now() - job.created_at).num_seconds() < 5);
    assert_eq!(ReportParams::from_query(&job.parameters), Ok(params));
}

#[tokio::test]
async fn refused_requests_are_not_saved() {
    let mut queue = queue().await;
    let denied = queue
        .service
        .request(ReportType::Usage, &empty(), queue.owner, false)
        .await;
    assert!(matches!(denied, Err(ReportError::Denied(_))));
    let invalid = queue
        .service
        .request(ReportType::AccessPoint, &empty(), queue.owner, false)
        .await;
    assert!(matches!(invalid, Err(ReportError::Invalid(_))));
    assert_eq!(queue.app.count("SELECT count(*) FROM report_job").await, 0);
    assert!(queue.queue.try_recv().is_err());

    let allowed = queue
        .service
        .request(ReportType::Usage, &empty(), queue.owner, true)
        .await;
    assert!(allowed.is_ok());
}

#[tokio::test]
async fn a_job_that_does_not_fit_into_the_queue_fails_at_once() {
    let queue = queue().await;
    for _ in 0..QUEUE_CAPACITY {
        let job = queue
            .service
            .request(ReportType::Moscow, &empty(), queue.owner, false)
            .await
            .unwrap();
        assert_eq!(job.status, ReportStatus::Pending);
    }
    let rejected = queue
        .service
        .request(ReportType::Moscow, &empty(), queue.owner, false)
        .await
        .unwrap();

    let job = stored(&queue, rejected.id).await;
    assert_eq!(job.status, ReportStatus::Failed);
    assert!(job.error_message.unwrap().contains("Очередь"));
    assert_eq!(
        job.expires_at.unwrap() - job.finished_at.unwrap(),
        TimeDelta::days(7)
    );
}

#[tokio::test]
async fn unfinished_jobs_are_queued_again_after_a_restart() {
    let mut queue = queue().await;
    let pending = saved(&queue, ReportStatus::Pending).await;
    let running = saved(&queue, ReportStatus::Running).await;
    saved(&queue, ReportStatus::Done).await;

    queue.service.requeue_unfinished().await.unwrap();

    assert_eq!(queue.queue.try_recv().unwrap(), pending.id);
    assert_eq!(queue.queue.try_recv().unwrap(), running.id);
    assert!(queue.queue.try_recv().is_err());
    assert_eq!(
        stored(&queue, running.id).await.status,
        ReportStatus::Pending
    );
}

#[tokio::test]
async fn the_list_shows_the_twenty_newest_reports_of_the_owner() {
    let queue = queue().await;
    let mut ids = Vec::new();
    for _ in 0..21 {
        ids.push(saved(&queue, ReportStatus::Done).await.id);
    }
    let listed = queue.service.list_for(queue.owner).await.unwrap();
    let expected: Vec<_> = ids.iter().rev().take(20).copied().collect();
    assert_eq!(
        listed.iter().map(|job| job.id).collect::<Vec<_>>(),
        expected
    );
    assert!(
        queue
            .service
            .list_for(Uuid::new_v4())
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_foreign_report_looks_like_a_missing_one() {
    let queue = queue().await;
    let report = saved(&queue, ReportStatus::Done).await;
    let stranger = Uuid::new_v4();

    let foreign = queue.service.find(report.id, stranger, false).await;
    let missing = queue.service.find(Uuid::new_v4(), stranger, false).await;
    assert_eq!(
        foreign.unwrap_err().to_string(),
        missing.unwrap_err().to_string()
    );
    assert!(
        queue
            .service
            .find(report.id, queue.owner, false)
            .await
            .is_ok()
    );
    assert!(queue.service.find(report.id, stranger, true).await.is_ok());
    assert!(
        queue
            .service
            .ready_file(report.id, stranger, false)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn only_a_finished_report_has_a_file() {
    let queue = queue().await;
    let done = saved(&queue, ReportStatus::Done).await;
    let file = queue
        .service
        .ready_file(done.id, queue.owner, false)
        .await
        .unwrap();
    assert_eq!(file, Path::new("/reports/r.xlsx"));

    for status in [
        ReportStatus::Pending,
        ReportStatus::Running,
        ReportStatus::Failed,
    ] {
        let job = saved(&queue, status).await;
        let refused = queue.service.ready_file(job.id, queue.owner, false).await;
        assert!(
            matches!(refused, Err(ReportError::NotFound(_))),
            "{status:?}"
        );
    }
}

#[tokio::test]
async fn expired_reports_are_deleted_with_their_files() {
    let queue = queue().await;
    let directory = directory();
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("expired.xlsx");
    std::fs::write(&file, b"report").unwrap();
    let long_ago = Utc::now() - TimeDelta::days(8);
    for path in [file.clone(), directory.join("already-gone.xlsx")] {
        let mut job = saved(&queue, ReportStatus::Pending).await;
        job.mark_done(path.to_string_lossy().into_owned(), long_ago);
        job::update(&queue.app.pool, &job).await.unwrap();
    }
    let fresh = saved(&queue, ReportStatus::Done).await;

    queue.service.remove_expired().await.unwrap();

    assert!(!file.exists());
    assert_eq!(queue.app.count("SELECT count(*) FROM report_job").await, 1);
    assert_eq!(stored(&queue, fresh.id).await.status, ReportStatus::Done);
}

async fn worker_outcome(ports: Ports, kind: ReportType, params: ReportParams) -> ReportJob {
    let queue = queue().await;
    let job = queue
        .service
        .request(kind, &params, queue.owner, true)
        .await
        .unwrap();
    let directory = directory();
    let worker = ReportWorker::new(
        queue.app.pool.clone(),
        ReportWriter::new(&ports),
        directory.clone(),
    );
    worker.generate(job.id).await.unwrap();
    let job = stored(&queue, job.id).await;
    let file = directory.join(format!("{}.xlsx", job.id));
    assert_eq!(file.exists(), job.status == ReportStatus::Done);
    if job.status == ReportStatus::Done {
        assert_eq!(job.file_path.as_deref(), file.to_str());
    }
    job
}

#[tokio::test]
async fn a_generated_report_is_done_and_kept_for_seven_days() {
    let job = worker_outcome(Ports::demo(), ReportType::Moscow, empty()).await;

    assert_eq!(job.status, ReportStatus::Done);
    assert!((Utc::now() - job.finished_at.unwrap()).num_seconds() < 30);
    assert_eq!(
        job.expires_at.unwrap() - job.finished_at.unwrap(),
        TimeDelta::days(7)
    );
}

#[tokio::test]
async fn an_error_written_for_the_user_is_shown_as_it_is() {
    let job = worker_outcome(Ports::demo(), ReportType::AccessPoint, access_point(404)).await;

    assert_eq!(job.status, ReportStatus::Failed);
    assert_eq!(job.error_message.as_deref(), Some("Точка не найдена"));
}

#[tokio::test]
async fn details_of_an_internal_error_are_not_shown() {
    let ports = Ports {
        usage: Arc::new(FakeUsage {
            failing: true,
            ..FakeUsage::default()
        }),
        ..Ports::demo()
    };
    let job = worker_outcome(ports, ReportType::Usage, empty()).await;

    assert_eq!(job.status, ReportStatus::Failed);
    let message = job.error_message.unwrap();
    assert!(
        !message.is_empty() && !message.contains("secret"),
        "{message}"
    );
}

#[tokio::test]
async fn a_crashed_generation_fails_the_job_and_the_workers_go_on() {
    let queue = queue().await;
    let ports = Ports {
        access_points: Arc::new(FakeAccessPoints {
            broken: true,
            ..FakeAccessPoints::default()
        }),
        ..Ports::demo()
    };
    let worker = ReportWorker::new(
        queue.app.pool.clone(),
        ReportWriter::new(&ports),
        directory(),
    );
    let Queue {
        app,
        service,
        queue: receiver,
        owner,
    } = queue;
    spawn_workers(receiver, Arc::new(worker));

    // More crashes than there are workers, followed by a report that works.
    let mut jobs = Vec::new();
    for _ in 0..6 {
        jobs.push(
            service
                .request(ReportType::AccessPoint, &access_point(1), owner, false)
                .await
                .unwrap(),
        );
    }
    jobs.push(
        service
            .request(ReportType::Moscow, &empty(), owner, false)
            .await
            .unwrap(),
    );

    let mut statuses = Vec::new();
    for _ in 0..200 {
        statuses.clear();
        for job in &jobs {
            let job = service.find(job.id, owner, false).await.unwrap();
            statuses.push(job.status);
        }
        if statuses
            .iter()
            .all(|status| matches!(status, ReportStatus::Done | ReportStatus::Failed))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(statuses[..6], [ReportStatus::Failed; 6]);
    assert_eq!(statuses[6], ReportStatus::Done);
    drop(app);
}
