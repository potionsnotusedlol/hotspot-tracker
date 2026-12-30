//! Demo implementations used until the data, security and chat modules provide real ones.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::{
    AccessPointView, AccessPoints, AdmAreaCount, AuditEntry, AuditLog, CatalogFilter, Chat,
    Credentials, DayType, DistanceBucket, DistrictCount, DistrictLoad, HourlyLoad, ImportJob,
    ImportJobs, LoadLevel, MapPoint, ModelParam, ModelParams, NearestStop, Page, PageRequest,
    PortError, PortResult, Stats, TransportType, UsageEvents, UsageSummary, UserAccount,
    UserAccounts,
};
use crate::users::Role;

const DISTRICTS: [(&str, &str); 4] = [
    ("Центральный", "Тверской"),
    ("Северный", "Савёловский"),
    ("Южный", "Нагатинский"),
    ("Западный", "Очаково-Матвеевское"),
];

/// Sixty made-up access points.
pub struct DemoAccessPoints {
    points: Vec<AccessPointView>,
}

impl DemoAccessPoints {
    pub fn new() -> Self {
        let points = (1..=60)
            .map(|i: u32| {
                let (area, district) = DISTRICTS[i as usize % DISTRICTS.len()];
                let load = f64::from(40 + (i * 37) % 260);
                AccessPointView {
                    id: i64::from(i),
                    name: format!("Точка {i}"),
                    address: format!("Адрес демо, {i}"),
                    adm_area: format!("{area} округ"),
                    district: district.to_owned(),
                    nearest_transport: TransportType::ALL[i as usize % TransportType::ALL.len()],
                    distance_to_stop_m: (50 + (i * 73) % 1200) as i32,
                    estimated_load: load,
                    load_level: if load < 100.0 {
                        LoadLevel::Low
                    } else if load < 200.0 {
                        LoadLevel::Medium
                    } else {
                        LoadLevel::High
                    },
                    latitude: 55.70 + f64::from(i % 15) * 0.01,
                    longitude: 37.45 + f64::from(i % 20) * 0.02,
                }
            })
            .collect();
        Self { points }
    }

    fn matching<'a>(
        &'a self,
        filter: &'a CatalogFilter,
    ) -> impl Iterator<Item = &'a AccessPointView> {
        let query = filter.query.as_deref().map(str::to_lowercase);
        self.points.iter().filter(move |p| {
            filter
                .adm_area
                .as_deref()
                .is_none_or(|area| area == p.adm_area)
                && filter
                    .district
                    .as_deref()
                    .is_none_or(|district| district == p.district)
                && query
                    .as_deref()
                    .is_none_or(|query| p.name.to_lowercase().contains(query))
                && filter
                    .transport_type
                    .is_none_or(|kind| kind == p.nearest_transport)
                && filter
                    .distance_from
                    .is_none_or(|from| p.distance_to_stop_m >= from)
                && filter
                    .distance_to
                    .is_none_or(|to| p.distance_to_stop_m <= to)
                && filter.load_from.is_none_or(|from| p.estimated_load >= from)
                && filter.load_to.is_none_or(|to| p.estimated_load <= to)
        })
    }
}

impl Default for DemoAccessPoints {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AccessPoints for DemoAccessPoints {
    async fn search(
        &self,
        filter: &CatalogFilter,
        page: PageRequest,
    ) -> PortResult<Page<AccessPointView>> {
        let matched: Vec<_> = self.matching(filter).collect();
        let skip = usize::try_from(page.offset()).unwrap_or(usize::MAX);
        let take = usize::try_from(page.size).unwrap_or(usize::MAX);
        Ok(Page {
            content: matched
                .iter()
                .skip(skip)
                .take(take)
                .copied()
                .cloned()
                .collect(),
            number: page.number,
            size: page.size,
            total_elements: matched.len() as u64,
        })
    }

    async fn find_by_id(&self, id: i64) -> PortResult<Option<AccessPointView>> {
        Ok(self.points.iter().find(|p| p.id == id).cloned())
    }

    async fn nearest_stops(&self, _id: i64) -> PortResult<Vec<NearestStop>> {
        Ok(vec![
            NearestStop {
                transport_type: TransportType::Bus,
                name: "Остановка «Улица Демо», 1".to_owned(),
                distance_m: 120,
                rank: 1,
            },
            NearestStop {
                transport_type: TransportType::Metro,
                name: "Станция «Демо»".to_owned(),
                distance_m: 480,
                rank: 1,
            },
        ])
    }

    /// An illustrative daily profile: a peak in the evening and a minimum at night.
    async fn load_profile(&self, id: i64, day: DayType) -> PortResult<Vec<HourlyLoad>> {
        let base = self
            .points
            .iter()
            .find(|p| p.id == id)
            .map_or(100.0, |p| p.estimated_load);
        let factor = match day {
            DayType::Weekday => 1.0,
            DayType::Weekend => 0.8,
        };
        Ok((0..24)
            .map(|hour| {
                let angle = (f64::from(hour) - 6.0) * std::f64::consts::PI / 12.0;
                let wave = 0.6 + 0.4 * angle.sin();
                HourlyLoad {
                    hour,
                    estimated_load: (base * factor * wave + 0.5).floor(),
                }
            })
            .collect())
    }

    async fn map_points(&self, filter: &CatalogFilter, limit: usize) -> PortResult<Vec<MapPoint>> {
        Ok(self
            .matching(filter)
            .take(limit)
            .map(|p| MapPoint {
                id: p.id,
                name: p.name.clone(),
                latitude: p.latitude,
                longitude: p.longitude,
                estimated_load: p.estimated_load,
                load_level: p.load_level,
            })
            .collect())
    }
}

/// Statistics counted over the demo points.
pub struct DemoStats {
    access_points: Arc<DemoAccessPoints>,
}

impl DemoStats {
    pub fn new(access_points: Arc<DemoAccessPoints>) -> Self {
        Self { access_points }
    }

    fn all(&self) -> &[AccessPointView] {
        &self.access_points.points
    }
}

#[async_trait]
impl Stats for DemoStats {
    async fn by_adm_area(&self) -> PortResult<Vec<AdmAreaCount>> {
        let mut counts = BTreeMap::new();
        for point in self.all() {
            *counts.entry(point.adm_area.clone()).or_insert(0) += 1;
        }
        Ok(counts
            .into_iter()
            .map(|(adm_area, count)| AdmAreaCount { adm_area, count })
            .collect())
    }

    async fn by_district(&self, adm_area: &str) -> PortResult<Vec<DistrictCount>> {
        let mut counts = BTreeMap::new();
        for point in self.all().iter().filter(|p| p.adm_area == adm_area) {
            *counts.entry(point.district.clone()).or_insert(0) += 1;
        }
        Ok(counts
            .into_iter()
            .map(|(district, count)| DistrictCount { district, count })
            .collect())
    }

    async fn by_stop_distance(
        &self,
        transport_type: Option<TransportType>,
    ) -> PortResult<Vec<DistanceBucket>> {
        let buckets = [
            ("0–100 м", 0, 100),
            ("100–250 м", 100, 250),
            ("250–500 м", 250, 500),
            ("500–1000 м", 500, 1000),
            ("свыше 1000 м", 1000, i32::MAX),
        ];
        Ok(buckets
            .into_iter()
            .map(|(label, from, to)| DistanceBucket {
                label: label.to_owned(),
                count: self
                    .all()
                    .iter()
                    .filter(|p| transport_type.is_none_or(|kind| kind == p.nearest_transport))
                    .filter(|p| (from..to).contains(&p.distance_to_stop_m))
                    .count() as i64,
            })
            .collect())
    }

    async fn top_by_load(&self, limit: usize) -> PortResult<Vec<AccessPointView>> {
        let mut points = self.all().to_vec();
        points.sort_by(|a, b| b.estimated_load.total_cmp(&a.estimated_load));
        points.truncate(limit);
        Ok(points)
    }

    async fn top_districts_by_load(&self, limit: usize) -> PortResult<Vec<DistrictLoad>> {
        let mut groups: BTreeMap<(&str, &str), Vec<f64>> = BTreeMap::new();
        for point in self.all() {
            groups
                .entry((&point.adm_area, &point.district))
                .or_default()
                .push(point.estimated_load);
        }
        let mut districts: Vec<_> = groups
            .into_iter()
            .map(|((adm_area, district), loads)| DistrictLoad {
                adm_area: adm_area.to_owned(),
                district: district.to_owned(),
                count: loads.len() as i64,
                average_load: loads.iter().sum::<f64>() / loads.len() as f64,
            })
            .collect();
        districts.sort_by(|a, b| b.average_load.total_cmp(&a.average_load));
        districts.truncate(limit);
        Ok(districts)
    }
}

/// No accounts: registration and role changes are refused.
pub struct DemoAccounts;

#[async_trait]
impl UserAccounts for DemoAccounts {
    async fn find_all(&self) -> PortResult<Vec<UserAccount>> {
        Ok(Vec::new())
    }

    async fn change_role(&self, _id: Uuid, _role: Role, _actor: &str) -> PortResult<()> {
        Err(PortError::Rejected(
            "Управление ролями появится с модулем безопасности".to_owned(),
        ))
    }

    async fn register(&self, _email: &str, _raw_password: &str) -> PortResult<UserAccount> {
        Err(PortError::Rejected(
            "Регистрация пока недоступна".to_owned(),
        ))
    }

    async fn find_credentials(&self, _email: &str) -> PortResult<Option<Credentials>> {
        Ok(None)
    }
}

pub struct DemoModelParams;

#[async_trait]
impl ModelParams for DemoModelParams {
    async fn find_all(&self) -> PortResult<Vec<ModelParam>> {
        Ok(Vec::new())
    }

    async fn update(&self, _key: &str, _value: &str, _actor: &str) -> PortResult<()> {
        Err(PortError::Rejected(
            "Параметры модели пока не подключены".to_owned(),
        ))
    }
}

pub struct DemoImports;

#[async_trait]
impl ImportJobs for DemoImports {
    async fn recent(&self, _limit: usize) -> PortResult<Vec<ImportJob>> {
        Ok(Vec::new())
    }
}

pub struct DemoAuditLog;

#[async_trait]
impl AuditLog for DemoAuditLog {
    async fn recent(&self, _limit: usize) -> PortResult<Vec<AuditEntry>> {
        Ok(Vec::new())
    }
}

pub struct DemoUsage;

#[async_trait]
impl UsageEvents for DemoUsage {
    async fn summary(&self, _from: DateTime<Utc>, _to: DateTime<Utc>) -> PortResult<UsageSummary> {
        Ok(UsageSummary::default())
    }
}

pub struct DemoChat;

#[async_trait]
impl Chat for DemoChat {
    async fn reply(&self, _user_email: &str, _message: &str) -> PortResult<String> {
        Ok("Чат-бот пока не подключён. Воспользуйтесь каталогом и статистикой.".to_owned())
    }
}
