//! Controllable implementations of the ports.

// Every test file uses its own part of these helpers.
#![allow(dead_code)]

use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use hotspot_server::ports::{
    AccessPointView, AccessPoints, AdmAreaCount, AuditEntry, AuditLog, CatalogFilter, Chat,
    Credentials, DayType, DistanceBucket, DistrictCount, DistrictLoad, HourlyLoad, ImportJob,
    ImportJobs, LoadLevel, MapPoint, ModelParam, ModelParams, NearestStop, Page, PageRequest,
    PortError, PortResult, Stats, TransportType, UsageEvents, UsageSummary, UserAccount,
    UserAccounts,
};
use hotspot_server::users::Role;
use uuid::Uuid;

/// A catalog entry with the given id and name; the other fields are fixed sample values.
pub fn point(id: i64, name: &str) -> AccessPointView {
    AccessPointView {
        id,
        name: name.to_owned(),
        address: format!("Address {id}"),
        adm_area: "Area A".to_owned(),
        district: "District A".to_owned(),
        nearest_transport: TransportType::Bus,
        distance_to_stop_m: 150,
        estimated_load: 120.6,
        load_level: LoadLevel::Medium,
        latitude: 55.75,
        longitude: 37.61,
    }
}

/// A catalog of "Point 1", "Point 2" and so on that remembers what it was asked.
#[derive(Default)]
pub struct FakeAccessPoints {
    /// The ids run from one to this number.
    pub total: u64,
    /// Listed instead of the numbered points when not empty.
    pub listed: Vec<AccessPointView>,
    /// Makes every request for one point crash.
    pub broken: bool,
    pub stops: Vec<NearestStop>,
    /// Loads of the weekday and weekend profiles by hour.
    pub profiles: Option<(Vec<f64>, Vec<f64>)>,
    pub map: Vec<MapPoint>,
    pub searches: Mutex<Vec<(CatalogFilter, PageRequest)>>,
    pub map_requests: Mutex<Vec<(CatalogFilter, usize)>>,
}

#[async_trait]
impl AccessPoints for FakeAccessPoints {
    async fn search(
        &self,
        filter: &CatalogFilter,
        page: PageRequest,
    ) -> PortResult<Page<AccessPointView>> {
        self.searches.lock().unwrap().push((filter.clone(), page));
        let total = if self.listed.is_empty() {
            self.total
        } else {
            self.listed.len() as u64
        };
        let from = page.offset().min(total);
        let to = from.saturating_add(page.size).min(total);
        let content = (from..to)
            .map(|index| {
                self.listed.get(index as usize).cloned().unwrap_or_else(|| {
                    let id = index as i64 + 1;
                    point(id, &format!("Point {id}"))
                })
            })
            .collect();
        Ok(Page {
            content,
            number: page.number,
            size: page.size,
            total_elements: total,
        })
    }

    async fn find_by_id(&self, id: i64) -> PortResult<Option<AccessPointView>> {
        assert!(!self.broken, "the catalog is broken");
        let exists = (1..=self.total as i64).contains(&id);
        Ok(exists.then(|| point(id, &format!("Point {id}"))))
    }

    async fn nearest_stops(&self, _id: i64) -> PortResult<Vec<NearestStop>> {
        Ok(self.stops.clone())
    }

    async fn load_profile(&self, _id: i64, day: DayType) -> PortResult<Vec<HourlyLoad>> {
        let loads = match (&self.profiles, day) {
            (Some((weekday, _)), DayType::Weekday) => weekday.clone(),
            (Some((_, weekend)), DayType::Weekend) => weekend.clone(),
            (None, _) => vec![10.0; 24],
        };
        Ok((0..)
            .zip(loads)
            .map(|(hour, estimated_load)| HourlyLoad {
                hour,
                estimated_load,
            })
            .collect())
    }

    async fn map_points(&self, filter: &CatalogFilter, limit: usize) -> PortResult<Vec<MapPoint>> {
        self.map_requests
            .lock()
            .unwrap()
            .push((filter.clone(), limit));
        Ok(self.map.clone())
    }
}

/// Fixed statistics that remember what they were asked.
#[derive(Default)]
pub struct FakeStats {
    pub adm_areas: Vec<(&'static str, i64)>,
    pub districts: Vec<(&'static str, i64)>,
    pub buckets: Vec<(&'static str, i64)>,
    pub top: Vec<AccessPointView>,
    pub top_districts: Vec<DistrictLoad>,
    /// Names of the calls with their arguments.
    pub calls: Mutex<Vec<String>>,
}

impl FakeStats {
    fn called(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl Stats for FakeStats {
    async fn by_adm_area(&self) -> PortResult<Vec<AdmAreaCount>> {
        self.called("by_adm_area".to_owned());
        Ok(self
            .adm_areas
            .iter()
            .map(|(adm_area, count)| AdmAreaCount {
                adm_area: (*adm_area).to_owned(),
                count: *count,
            })
            .collect())
    }

    async fn by_district(&self, adm_area: &str) -> PortResult<Vec<DistrictCount>> {
        self.called(format!("by_district {adm_area}"));
        Ok(self
            .districts
            .iter()
            .map(|(district, count)| DistrictCount {
                district: (*district).to_owned(),
                count: *count,
            })
            .collect())
    }

    async fn by_stop_distance(
        &self,
        transport_type: Option<TransportType>,
    ) -> PortResult<Vec<DistanceBucket>> {
        let kind = transport_type.map_or("ALL", TransportType::name);
        self.called(format!("by_stop_distance {kind}"));
        Ok(self
            .buckets
            .iter()
            .map(|(label, count)| DistanceBucket {
                label: (*label).to_owned(),
                count: *count,
            })
            .collect())
    }

    async fn top_by_load(&self, limit: usize) -> PortResult<Vec<AccessPointView>> {
        self.called(format!("top_by_load {limit}"));
        Ok(self.top.clone())
    }

    async fn top_districts_by_load(&self, limit: usize) -> PortResult<Vec<DistrictLoad>> {
        self.called(format!("top_districts_by_load {limit}"));
        Ok(self.top_districts.clone())
    }
}

/// Fixed usage counters that remember the requested periods.
#[derive(Default)]
pub struct FakeUsage {
    pub summary: UsageSummary,
    pub periods: Mutex<Vec<TimeDelta>>,
    /// Makes every request fail with a message that must not reach the user.
    pub failing: bool,
}

#[async_trait]
impl UsageEvents for FakeUsage {
    async fn summary(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> PortResult<UsageSummary> {
        self.periods.lock().unwrap().push(to - from);
        if self.failing {
            return Err(PortError::Failed(anyhow::anyhow!(
                "no space left on /srv/secret"
            )));
        }
        Ok(self.summary)
    }
}

/// Accounts that exist from the start and a record of the requested changes.
#[derive(Default)]
pub struct FakeAccounts {
    pub accounts: Vec<Credentials>,
    /// The text of the refusal of registrations and role changes.
    pub refusal: Option<&'static str>,
    pub registered: Mutex<Vec<(String, String)>>,
    pub role_changes: Mutex<Vec<(Uuid, Role, String)>>,
}

impl FakeAccounts {
    fn refuse(&self) -> PortResult<()> {
        match self.refusal {
            Some(reason) => Err(PortError::Rejected(reason.to_owned())),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl UserAccounts for FakeAccounts {
    async fn find_all(&self) -> PortResult<Vec<UserAccount>> {
        Ok(self
            .accounts
            .iter()
            .map(|account| UserAccount {
                id: account.id,
                email: account.email.clone(),
                role: account.role,
            })
            .collect())
    }

    async fn change_role(&self, id: Uuid, role: Role, actor: &str) -> PortResult<()> {
        self.refuse()?;
        self.role_changes
            .lock()
            .unwrap()
            .push((id, role, actor.to_owned()));
        Ok(())
    }

    async fn register(&self, email: &str, raw_password: &str) -> PortResult<UserAccount> {
        self.refuse()?;
        self.registered
            .lock()
            .unwrap()
            .push((email.to_owned(), raw_password.to_owned()));
        Ok(UserAccount {
            id: Uuid::new_v4(),
            email: email.to_owned(),
            role: Role::User,
        })
    }

    async fn find_credentials(&self, email: &str) -> PortResult<Option<Credentials>> {
        Ok(self
            .accounts
            .iter()
            .find(|account| account.email == email)
            .cloned())
    }
}

#[derive(Default)]
pub struct FakeModelParams {
    pub parameters: Vec<ModelParam>,
    pub refusal: Option<&'static str>,
    pub updates: Mutex<Vec<(String, String, String)>>,
}

#[async_trait]
impl ModelParams for FakeModelParams {
    async fn find_all(&self) -> PortResult<Vec<ModelParam>> {
        Ok(self.parameters.clone())
    }

    async fn update(&self, key: &str, value: &str, actor: &str) -> PortResult<()> {
        if let Some(reason) = self.refusal {
            return Err(PortError::Rejected(reason.to_owned()));
        }
        self.updates
            .lock()
            .unwrap()
            .push((key.to_owned(), value.to_owned(), actor.to_owned()));
        Ok(())
    }
}

/// The import and audit logs with a record of how many entries were asked for.
#[derive(Default)]
pub struct FakeLogs {
    pub imports: Vec<ImportJob>,
    pub audit: Vec<AuditEntry>,
    pub limits: Mutex<Vec<(&'static str, usize)>>,
}

#[async_trait]
impl ImportJobs for FakeLogs {
    async fn recent(&self, limit: usize) -> PortResult<Vec<ImportJob>> {
        self.limits.lock().unwrap().push(("imports", limit));
        Ok(self.imports.clone())
    }
}

#[async_trait]
impl AuditLog for FakeLogs {
    async fn recent(&self, limit: usize) -> PortResult<Vec<AuditEntry>> {
        self.limits.lock().unwrap().push(("audit", limit));
        Ok(self.audit.clone())
    }
}

#[derive(Default)]
pub struct FakeChat {
    pub answer: &'static str,
    /// Who asked what.
    pub questions: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl Chat for FakeChat {
    async fn reply(&self, user_email: &str, message: &str) -> PortResult<String> {
        self.questions
            .lock()
            .unwrap()
            .push((user_email.to_owned(), message.to_owned()));
        Ok(self.answer.to_owned())
    }
}
