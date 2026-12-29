//! What the web pages and reports need from the data, security and chat modules.
//!
//! Each trait is a seam: the module that owns the data implements it. Until then
//! [`Ports::demo`] supplies the demo implementations from [`demo`].

pub mod demo;

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::users::Role;

/// Why a port refused a request.
#[derive(Debug, thiserror::Error)]
pub enum PortError {
    /// The request cannot be done; the text is written for the user and can be shown.
    #[error("{0}")]
    Rejected(String),
    /// The requested object does not exist.
    #[error("{0}")]
    NotFound(String),
    /// An internal failure whose details are not for the user.
    #[error(transparent)]
    Failed(#[from] anyhow::Error),
}

pub type PortResult<T> = Result<T, PortError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransportType {
    Bus,
    Tram,
    ElectricBus,
    Mcc,
    Mcd,
    Metro,
}

impl TransportType {
    pub const ALL: [Self; 6] = [
        Self::Bus,
        Self::Tram,
        Self::ElectricBus,
        Self::Mcc,
        Self::Mcd,
        Self::Metro,
    ];

    /// The name used in addresses and forms.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bus => "BUS",
            Self::Tram => "TRAM",
            Self::ElectricBus => "ELECTRIC_BUS",
            Self::Mcc => "MCC",
            Self::Mcd => "MCD",
            Self::Metro => "METRO",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bus => "Автобус",
            Self::Tram => "Трамвай",
            Self::ElectricBus => "Электробус",
            Self::Mcc => "МЦК",
            Self::Mcd => "МЦД",
            Self::Metro => "Метро",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayType {
    Weekday,
    Weekend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LoadLevel {
    Low,
    Medium,
    High,
}

impl LoadLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Низкая",
            Self::Medium => "Средняя",
            Self::High => "Высокая",
        }
    }

    /// The suffix of the CSS class of the badge.
    pub fn css_class(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccessPointView {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub adm_area: String,
    pub district: String,
    pub nearest_transport: TransportType,
    pub distance_to_stop_m: i32,
    pub estimated_load: f64,
    pub load_level: LoadLevel,
    pub latitude: f64,
    pub longitude: f64,
}

/// Catalog search conditions; an absent value does not restrict the search.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogFilter {
    pub adm_area: Option<String>,
    pub district: Option<String>,
    /// Part of the name or address.
    pub query: Option<String>,
    pub transport_type: Option<TransportType>,
    pub distance_from: Option<i32>,
    pub distance_to: Option<i32>,
    pub load_from: Option<f64>,
    pub load_to: Option<f64>,
    pub status: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortField {
    Name,
    District,
    DistanceToStop,
    EstimatedLoad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRequest {
    /// Zero-based.
    pub number: u64,
    pub size: u64,
    pub sort: SortField,
    pub descending: bool,
}

impl PageRequest {
    /// A page in the default order, by name.
    pub fn new(number: u64, size: u64) -> Self {
        Self {
            number,
            size,
            sort: SortField::Name,
            descending: false,
        }
    }

    pub fn offset(self) -> u64 {
        self.number.saturating_mul(self.size)
    }
}

#[derive(Clone, Debug)]
pub struct Page<T> {
    pub content: Vec<T>,
    pub number: u64,
    pub size: u64,
    pub total_elements: u64,
}

impl<T> Page<T> {
    pub fn total_pages(&self) -> u64 {
        self.total_elements.div_ceil(self.size.max(1))
    }

    pub fn has_previous(&self) -> bool {
        self.number > 0
    }

    pub fn has_next(&self) -> bool {
        self.number.saturating_add(1) < self.total_pages()
    }
}

#[derive(Clone, Debug)]
pub struct NearestStop {
    pub transport_type: TransportType,
    pub name: String,
    pub distance_m: i32,
    pub rank: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct HourlyLoad {
    pub hour: u32,
    pub estimated_load: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPoint {
    pub id: i64,
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    pub estimated_load: f64,
    pub load_level: LoadLevel,
}

#[derive(Clone, Debug)]
pub struct AdmAreaCount {
    pub adm_area: String,
    pub count: i64,
}

#[derive(Clone, Debug)]
pub struct DistrictCount {
    pub district: String,
    pub count: i64,
}

#[derive(Clone, Debug)]
pub struct DistanceBucket {
    pub label: String,
    pub count: i64,
}

#[derive(Clone, Debug)]
pub struct DistrictLoad {
    pub adm_area: String,
    pub district: String,
    pub count: i64,
    pub average_load: f64,
}

#[derive(Clone, Debug)]
pub struct UserAccount {
    pub id: Uuid,
    pub email: String,
    pub role: Role,
}

#[derive(Clone, Debug)]
pub struct Credentials {
    pub id: Uuid,
    pub email: String,
    pub password_hash: String,
    pub role: Role,
    pub enabled: bool,
}

#[derive(Clone, Debug)]
pub struct ModelParam {
    pub key: String,
    pub value: String,
    pub version: i32,
    pub changed_by: String,
    pub changed_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct ImportJob {
    pub id: i64,
    pub dataset: String,
    pub status: String,
    pub accepted: i32,
    pub rejected: i32,
    pub author: String,
    pub started_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub at: DateTime<Utc>,
    pub actor: String,
    pub action: String,
    pub target: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UsageSummary {
    pub users: i64,
    pub web_requests: i64,
    pub api_requests: i64,
    pub bot_requests: i64,
    pub chat_requests: i64,
    pub errors: i64,
}

#[async_trait]
pub trait AccessPoints: Send + Sync {
    async fn search(
        &self,
        filter: &CatalogFilter,
        page: PageRequest,
    ) -> PortResult<Page<AccessPointView>>;
    async fn find_by_id(&self, id: i64) -> PortResult<Option<AccessPointView>>;
    async fn nearest_stops(&self, id: i64) -> PortResult<Vec<NearestStop>>;
    /// Twenty-four values, one for every hour of the day.
    async fn load_profile(&self, id: i64, day: DayType) -> PortResult<Vec<HourlyLoad>>;
    async fn map_points(&self, filter: &CatalogFilter, limit: usize) -> PortResult<Vec<MapPoint>>;
}

#[async_trait]
pub trait Stats: Send + Sync {
    async fn by_adm_area(&self) -> PortResult<Vec<AdmAreaCount>>;
    async fn by_district(&self, adm_area: &str) -> PortResult<Vec<DistrictCount>>;
    /// Distribution by distance to the nearest stop; `None` counts all transport types.
    async fn by_stop_distance(
        &self,
        transport_type: Option<TransportType>,
    ) -> PortResult<Vec<DistanceBucket>>;
    async fn top_by_load(&self, limit: usize) -> PortResult<Vec<AccessPointView>>;
    async fn top_districts_by_load(&self, limit: usize) -> PortResult<Vec<DistrictLoad>>;
}

#[async_trait]
pub trait UserAccounts: Send + Sync {
    async fn find_all(&self) -> PortResult<Vec<UserAccount>>;
    async fn change_role(&self, id: Uuid, role: Role, actor: &str) -> PortResult<()>;
    async fn register(&self, email: &str, raw_password: &str) -> PortResult<UserAccount>;
    async fn find_credentials(&self, email: &str) -> PortResult<Option<Credentials>>;
}

#[async_trait]
pub trait ModelParams: Send + Sync {
    async fn find_all(&self) -> PortResult<Vec<ModelParam>>;
    async fn update(&self, key: &str, value: &str, actor: &str) -> PortResult<()>;
}

#[async_trait]
pub trait ImportJobs: Send + Sync {
    async fn recent(&self, limit: usize) -> PortResult<Vec<ImportJob>>;
}

#[async_trait]
pub trait AuditLog: Send + Sync {
    async fn recent(&self, limit: usize) -> PortResult<Vec<AuditEntry>>;
}

#[async_trait]
pub trait UsageEvents: Send + Sync {
    async fn summary(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> PortResult<UsageSummary>;
}

#[async_trait]
pub trait Chat: Send + Sync {
    async fn reply(&self, user_email: &str, message: &str) -> PortResult<String>;
}

/// The implementations the running application uses.
#[derive(Clone)]
pub struct Ports {
    /// True while some data is made up; the pages then show a notice.
    pub demo: bool,
    pub access_points: Arc<dyn AccessPoints>,
    pub stats: Arc<dyn Stats>,
    pub accounts: Arc<dyn UserAccounts>,
    pub model_params: Arc<dyn ModelParams>,
    pub imports: Arc<dyn ImportJobs>,
    pub audit: Arc<dyn AuditLog>,
    pub usage: Arc<dyn UsageEvents>,
    pub chat: Arc<dyn Chat>,
}

impl Ports {
    /// Demo implementations of every port.
    pub fn demo() -> Self {
        let access_points = Arc::new(demo::DemoAccessPoints::new());
        Self {
            demo: true,
            stats: Arc::new(demo::DemoStats::new(access_points.clone())),
            access_points,
            accounts: Arc::new(demo::DemoAccounts),
            model_params: Arc::new(demo::DemoModelParams),
            imports: Arc::new(demo::DemoImports),
            audit: Arc::new(demo::DemoAuditLog),
            usage: Arc::new(demo::DemoUsage),
            chat: Arc::new(demo::DemoChat),
        }
    }
}
