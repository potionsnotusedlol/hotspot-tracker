//! The Excel files of the four report types (FR-REP-01..05).
//!
//! Point sheets are written in constant memory mode and continue on a new sheet when full, so a
//! report does not hold the whole catalog in memory.

use std::path::Path;
use std::sync::Arc;

use chrono::{TimeDelta, Utc};
use rust_xlsxwriter::{Format, Workbook, Worksheet, XlsxError};

use super::ReportType;
use super::params::ReportParams;
use crate::ports::{
    AccessPoints, CatalogFilter, DayType, PageRequest, PortError, PortResult, Ports, Stats,
    TransportType, UsageEvents,
};

/// Data rows on one sheet; Excel itself allows a little more.
pub const MAX_ROWS_PER_SHEET: u32 = 1_000_000;
const PAGE_SIZE: u64 = 500;
const COLUMN_WIDTH: f64 = 24.0;
const TOP_LIMIT: usize = 50;
const USAGE_DAYS_DEFAULT: i32 = 30;

const POINT_TITLES: [&str; 8] = [
    "Название",
    "Адрес",
    "Округ",
    "Район",
    "Ближайший транспорт",
    "До остановки, м",
    "Нагрузка, чел. (оценка)",
    "Уровень (оценка)",
];

pub struct ReportWriter {
    access_points: Arc<dyn AccessPoints>,
    stats: Arc<dyn Stats>,
    usage: Arc<dyn UsageEvents>,
    max_rows_per_sheet: u32,
}

fn failed(error: XlsxError) -> PortError {
    PortError::Failed(error.into())
}

/// Rounds a load figure to whole people.
fn whole(load: f64) -> f64 {
    (load + 0.5).floor()
}

impl ReportWriter {
    pub fn new(ports: &Ports) -> Self {
        Self {
            access_points: ports.access_points.clone(),
            stats: ports.stats.clone(),
            usage: ports.usage.clone(),
            max_rows_per_sheet: MAX_ROWS_PER_SHEET,
        }
    }

    /// Makes the sheets shorter, so that tests can fill one.
    pub fn with_max_rows_per_sheet(mut self, rows: u32) -> Self {
        self.max_rows_per_sheet = rows;
        self
    }

    /// Writes the report to `target`, creating its directory.
    pub async fn write(
        &self,
        kind: ReportType,
        params: &ReportParams,
        target: &Path,
    ) -> PortResult<()> {
        if let Some(directory) = target.parent() {
            tokio::fs::create_dir_all(directory)
                .await
                .map_err(|error| PortError::Failed(error.into()))?;
        }
        let mut book = Workbook::new();
        match kind {
            ReportType::AccessPoint => self.access_point_sheets(&mut book, params).await?,
            ReportType::District => self.district_sheets(&mut book, params).await?,
            ReportType::Moscow => self.moscow_sheets(&mut book).await?,
            ReportType::Usage => self.usage_sheet(&mut book, params).await?,
        }
        let target = target.to_owned();
        tokio::task::spawn_blocking(move || book.save(target))
            .await
            .map_err(|error| PortError::Failed(error.into()))?
            .map_err(failed)
    }

    async fn access_point_sheets(
        &self,
        book: &mut Workbook,
        params: &ReportParams,
    ) -> PortResult<()> {
        let not_found = || PortError::Rejected("Точка не найдена".to_owned());
        let id = params.access_point_id.ok_or_else(not_found)?;
        let point = self
            .access_points
            .find_by_id(id)
            .await?
            .ok_or_else(not_found)?;
        let weekday = self
            .access_points
            .load_profile(point.id, DayType::Weekday)
            .await?;
        let weekend = self
            .access_points
            .load_profile(point.id, DayType::Weekend)
            .await?;
        if weekday.len() < 24 || weekend.len() < 24 {
            return Err(PortError::Failed(anyhow::anyhow!(
                "the load profile of point {id} is shorter than a day"
            )));
        }

        let card = sheet(book, "Точка", &["Показатель", "Значение"]).map_err(failed)?;
        let facts = [
            ("Название", point.name.clone()),
            ("Адрес", point.address.clone()),
            ("Округ", point.adm_area.clone()),
            ("Район", point.district.clone()),
            (
                "Ближайший транспорт",
                point.nearest_transport.label().to_owned(),
            ),
            ("До остановки, м", point.distance_to_stop_m.to_string()),
            (
                "Нагрузка, чел. (расчётная оценка)",
                whole(point.estimated_load).to_string(),
            ),
            (
                "Уровень нагрузки (оценка)",
                point.load_level.label().to_owned(),
            ),
            ("Широта", format!("{:?}", point.latitude)),
            ("Долгота", format!("{:?}", point.longitude)),
        ];
        for (row, (key, value)) in (1..).zip(facts) {
            card.write_string(row, 0, key).map_err(failed)?;
            card.write_string(row, 1, value).map_err(failed)?;
        }

        let hours = sheet(
            book,
            "Нагрузка по часам",
            &["Час", "Будни, чел. (оценка)", "Выходные, чел. (оценка)"],
        )
        .map_err(failed)?;
        for (hour, (weekday, weekend)) in (0..24_u32).zip(weekday.iter().zip(&weekend)) {
            let row = hour + 1;
            hours
                .write_string(row, 0, format!("{hour}:00"))
                .map_err(failed)?;
            hours
                .write_number(row, 1, whole(weekday.estimated_load))
                .map_err(failed)?;
            hours
                .write_number(row, 2, whole(weekend.estimated_load))
                .map_err(failed)?;
        }
        Ok(())
    }

    async fn district_sheets(&self, book: &mut Workbook, params: &ReportParams) -> PortResult<()> {
        let filter = CatalogFilter {
            adm_area: params.adm_area.clone(),
            district: params.district.clone(),
            ..CatalogFilter::default()
        };
        self.point_sheets(book, &filter).await?;

        let adm_area = params.adm_area.as_deref().unwrap_or_default();
        let counts = self.stats.by_district(adm_area).await?;
        let districts = sheet(book, "Районы", &["Район", "Точек"]).map_err(failed)?;
        for (row, count) in (1..).zip(counts) {
            districts
                .write_string(row, 0, count.district)
                .map_err(failed)?;
            districts
                .write_number(row, 1, count.count as f64)
                .map_err(failed)?;
        }
        Ok(())
    }

    /// Reads the points page by page into as many sheets as they need.
    async fn point_sheets(&self, book: &mut Workbook, filter: &CatalogFilter) -> PortResult<()> {
        let mut sheet_number = 1;
        let mut points = point_sheet(book, sheet_number).map_err(failed)?;
        let mut row = 1;
        let mut page_number = 0;
        loop {
            let page = self
                .access_points
                .search(filter, PageRequest::new(page_number, PAGE_SIZE))
                .await?;
            for point in &page.content {
                if row > self.max_rows_per_sheet {
                    sheet_number += 1;
                    points = point_sheet(book, sheet_number).map_err(failed)?;
                    row = 1;
                }
                let texts = [
                    (0, point.name.as_str()),
                    (1, &point.address),
                    (2, &point.adm_area),
                    (3, &point.district),
                    (4, point.nearest_transport.label()),
                    (7, point.load_level.label()),
                ];
                for (column, text) in texts {
                    points.write_string(row, column, text).map_err(failed)?;
                }
                points
                    .write_number(row, 5, f64::from(point.distance_to_stop_m))
                    .map_err(failed)?;
                points
                    .write_number(row, 6, whole(point.estimated_load))
                    .map_err(failed)?;
                row += 1;
            }
            if !page.has_next() {
                return Ok(());
            }
            page_number += 1;
        }
    }

    async fn moscow_sheets(&self, book: &mut Workbook) -> PortResult<()> {
        let counts = self.stats.by_adm_area().await?;
        let areas = sheet(book, "По округам", &["Округ", "Точек"]).map_err(failed)?;
        for (row, count) in (1..).zip(counts) {
            areas.write_string(row, 0, count.adm_area).map_err(failed)?;
            areas
                .write_number(row, 1, count.count as f64)
                .map_err(failed)?;
        }

        // The distribution by distance for every transport type (FR-STAT-03)
        let all = self.stats.by_stop_distance(None).await?;
        let mut titles = vec!["Вид транспорта"];
        titles.extend(all.iter().map(|bucket| bucket.label.as_str()));
        let mut by_type = Vec::new();
        for kind in TransportType::ALL {
            by_type.push((kind, self.stats.by_stop_distance(Some(kind)).await?));
        }
        let distance = sheet(book, "По расстоянию", &titles).map_err(failed)?;
        for (row, (kind, buckets)) in (1..).zip(by_type) {
            distance
                .write_string(row, 0, kind.label())
                .map_err(failed)?;
            for (column, bucket) in (1..).zip(buckets) {
                distance
                    .write_number(row, column, bucket.count as f64)
                    .map_err(failed)?;
            }
        }

        let points = self.stats.top_by_load(TOP_LIMIT).await?;
        let top = sheet(
            book,
            "Топ по нагрузке",
            &["Название", "Округ", "Район", "Нагрузка, чел. (оценка)"],
        )
        .map_err(failed)?;
        for (row, point) in (1..).zip(points) {
            top.write_string(row, 0, point.name).map_err(failed)?;
            top.write_string(row, 1, point.adm_area).map_err(failed)?;
            top.write_string(row, 2, point.district).map_err(failed)?;
            top.write_number(row, 3, whole(point.estimated_load))
                .map_err(failed)?;
        }
        Ok(())
    }

    async fn usage_sheet(&self, book: &mut Workbook, params: &ReportParams) -> PortResult<()> {
        let days = params.days.unwrap_or(USAGE_DAYS_DEFAULT);
        let to = Utc::now();
        let summary = self
            .usage
            .summary(to - TimeDelta::days(i64::from(days)), to)
            .await?;
        let usage = sheet(book, "Использование", &["Показатель", "Значение"]).map_err(failed)?;
        let facts = [
            ("Период, дней", i64::from(days)),
            ("Пользователей", summary.users),
            ("Запросов в веб-интерфейсе", summary.web_requests),
            ("Запросов к API", summary.api_requests),
            ("Обращений к Telegram-боту", summary.bot_requests),
            ("Обращений к чат-боту", summary.chat_requests),
            ("Ошибок", summary.errors),
        ];
        for (row, (key, value)) in (1..).zip(facts) {
            usage.write_string(row, 0, key).map_err(failed)?;
            usage
                .write_string(row, 1, value.to_string())
                .map_err(failed)?;
        }
        Ok(())
    }
}

/// Adds a sheet with a bold header row. Its rows have to be written from top to bottom.
fn sheet<'a>(
    book: &'a mut Workbook,
    name: &str,
    titles: &[&str],
) -> Result<&'a mut Worksheet, XlsxError> {
    let bold = Format::new().set_bold();
    let sheet = book.add_worksheet_with_constant_memory()?;
    sheet.set_name(name)?;
    for (column, title) in (0..).zip(titles) {
        sheet.set_column_width(column, COLUMN_WIDTH)?;
        sheet.write_string_with_format(0, column, *title, &bold)?;
    }
    Ok(sheet)
}

fn point_sheet(book: &mut Workbook, number: u32) -> Result<&mut Worksheet, XlsxError> {
    let name = if number == 1 {
        "ТД".to_owned()
    } else {
        format!("ТД {number}")
    };
    sheet(book, &name, &POINT_TITLES)
}
