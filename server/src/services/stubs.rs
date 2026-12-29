//! Stand-ins for the services while there are no real ones: four made-up access points in three
//! districts and three stops.
//!
//! Filters, page mode and what a guest sees work; sorting, cursors, the limits of a guest on page
//! and size, the validation of bounds and version conflicts of the parameters do not.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, TimeZone as _, Utc};

use crate::auth::jwt::Principal;
use crate::domain::{AccessPointStatus, LoadLevel, TransportType};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::services::catalog::{
    AccessPoint, AccessPointPage, AccessPointService, AccessPointSummary, AdmArea,
    AdmAreaWithDistricts, CatalogFilter, District, ExtendedInfo, GeoPoint, MapPoint,
    NearbyAccessPoint, NearestStop, PageRequest, Sort, Stop,
};
use crate::services::load::{
    DayShares, HourLoad, LoadProfile, LoadService, LoadThresholds, ModelParamValues, ModelParams,
};
use crate::services::stats::{
    AdmAreaStats, DistrictStats, StatsService, StopDistanceBucket, StopDistanceStats,
    TransportTypeStopDistances,
};
use crate::users::Role;

const METERS_PER_DEGREE: f64 = 111_320.0;
const THRESHOLDS: LoadThresholds = LoadThresholds {
    low_max: 20.0,
    medium_max: 60.0,
};
const PEAK_HOUR: u32 = 18;
const WEEKEND_FACTOR: f64 = 0.75;

/// When the made-up loads were "calculated".
fn calculated_at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0)
        .single()
        .unwrap_or_default()
}

fn central() -> AdmArea {
    AdmArea {
        id: 1,
        name: "Центральный административный округ".into(),
        short_name: "ЦАО".into(),
    }
}

fn northern() -> AdmArea {
    AdmArea {
        id: 2,
        name: "Северный административный округ".into(),
        short_name: "САО".into(),
    }
}

fn district(id: i32) -> District {
    let name = match id {
        1 => "Тверской",
        2 => "Арбат",
        _ => "Савёловский",
    };
    District {
        id,
        name: name.into(),
    }
}

fn stop(id: i64) -> Stop {
    let (name, kind, lat, lon, line) = match id {
        1 => (
            "Тверская",
            TransportType::Metro,
            55.7652,
            37.6037,
            Some("Замоскворецкая линия"),
        ),
        2 => (
            "Арбатская площадь",
            TransportType::Bus,
            55.7522,
            37.6010,
            None,
        ),
        _ => (
            "Савёловская",
            TransportType::Mcd,
            55.7944,
            37.5875,
            Some("МЦД-1"),
        ),
    };
    Stop {
        id,
        name: name.into(),
        types: vec![kind],
        location: GeoPoint { lat, lon },
        line: line.map(str::to_owned),
    }
}

fn near(id: i64, distance_m: i32) -> NearestStop {
    let stop = stop(id);
    NearestStop {
        id: stop.id,
        name: stop.name,
        types: stop.types,
        distance_m,
        location: stop.location,
        routes: Vec::new(),
        exit_name: stop.line.as_ref().map(|_| "Выход 1".to_owned()),
        line: stop.line,
    }
}

fn point(
    id: i64,
    address: &str,
    (lat, lon): (f64, f64),
    district_id: i32,
    status: AccessPointStatus,
    devices: i32,
    extended: ExtendedInfo,
) -> AccessPointSummary {
    AccessPointSummary {
        id,
        name: format!("Точка {id}"),
        address: address.into(),
        adm_area: Some(if district_id == 3 {
            northern()
        } else {
            central()
        }),
        district: Some(district(district_id)),
        location: GeoPoint { lat, lon },
        status,
        access_point_count: devices,
        coverage_radius_m: 50,
        extended: Some(extended),
    }
}

fn info(
    nearest_stop: NearestStop,
    peak_load: Option<f64>,
    level: Option<LoadLevel>,
) -> ExtendedInfo {
    ExtendedInfo {
        nearest_stop: Some(nearest_stop),
        peak_load,
        load_level: level,
    }
}

/// The four access points with everything a USER sees.
fn points() -> Vec<AccessPointSummary> {
    use AccessPointStatus::{Active, Inactive, Unknown};
    use LoadLevel::{High, Low, Medium};
    vec![
        point(
            1,
            "Тверская улица, 7",
            (55.7641, 37.6037),
            1,
            Active,
            4,
            info(near(1, 120), Some(72.0), Some(High)),
        ),
        point(
            2,
            "Арбат, 12",
            (55.7515, 37.6010),
            2,
            Active,
            2,
            info(near(2, 80), Some(8.0), Some(Low)),
        ),
        point(
            3,
            "Бутырская улица, 4",
            (55.7908, 37.5875),
            3,
            Unknown,
            1,
            info(near(3, 400), Some(45.0), Some(Medium)),
        ),
        point(
            4,
            "Тверская улица, 22",
            (55.7665, 37.6037),
            1,
            Inactive,
            1,
            info(near(1, 150), None, None),
        ),
    ]
}

fn find(id: i64) -> ApiResult<AccessPointSummary> {
    points()
        .into_iter()
        .find(|point| point.id == id)
        .ok_or_else(|| ApiError::new(404, ErrorCode::NotFound, "Access point not found"))
}

/// The point as the viewer sees it: a guest gets no extended information.
fn for_viewer(mut point: AccessPointSummary, viewer: Role) -> AccessPointSummary {
    if viewer == Role::Guest {
        point.extended = None;
    }
    point
}

fn require_user(viewer: Role) -> ApiResult<()> {
    if viewer == Role::Guest {
        return Err(ApiError::new(
            401,
            ErrorCode::Unauthorized,
            "Login required",
        ));
    }
    Ok(())
}

fn require_admin(viewer: Role) -> ApiResult<()> {
    require_user(viewer)?;
    if viewer != Role::Admin {
        return Err(ApiError::new(403, ErrorCode::Forbidden, "Access denied"));
    }
    Ok(())
}

fn contains_ignoring_case(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

fn distance(from: GeoPoint, to: GeoPoint) -> i32 {
    let north = (to.lat - from.lat) * METERS_PER_DEGREE;
    let east = (to.lon - from.lon) * METERS_PER_DEGREE * from.lat.to_radians().cos();
    north.hypot(east).round() as i32
}

fn matches(point: &AccessPointSummary, filter: &CatalogFilter) -> bool {
    let status = filter
        .status
        .map_or(point.status != AccessPointStatus::Inactive, |status| {
            point.status == status
        });
    let place = status
        && filter
            .query
            .as_deref()
            .is_none_or(|query| contains_ignoring_case(&point.address, query))
        && filter
            .adm_area_id
            .is_none_or(|id| point.adm_area.as_ref().is_some_and(|area| area.id == id))
        && filter.district_id.is_none_or(|id| {
            point
                .district
                .as_ref()
                .is_some_and(|district| district.id == id)
        });
    let stop = point
        .extended
        .as_ref()
        .and_then(|info| info.nearest_stop.as_ref());
    let load = point.extended.as_ref().and_then(|info| info.peak_load);
    place
        && filter
            .transport_type
            .is_none_or(|kind| stop.is_some_and(|stop| stop.types.contains(&kind)))
        && filter
            .distance_to
            .is_none_or(|to| stop.is_some_and(|stop| stop.distance_m <= to))
        && filter
            .load_from
            .is_none_or(|from| load.is_some_and(|load| load >= from))
        && filter
            .load_to
            .is_none_or(|to| load.is_some_and(|load| load <= to))
}

fn matching(viewer: Role, filter: &CatalogFilter) -> ApiResult<Vec<AccessPointSummary>> {
    if filter.transport_type.is_some()
        || filter.distance_to.is_some()
        || filter.load_from.is_some()
        || filter.load_to.is_some()
    {
        require_user(viewer)?;
    }
    Ok(points()
        .into_iter()
        .filter(|point| matches(point, filter))
        .map(|point| for_viewer(point, viewer))
        .collect())
}

/// Catalog over the made-up points.
pub struct StubAccessPoints;

#[async_trait]
impl AccessPointService for StubAccessPoints {
    async fn search(
        &self,
        viewer: Role,
        filter: &CatalogFilter,
        _sort: &[Sort],
        page: &PageRequest,
    ) -> ApiResult<AccessPointPage> {
        let found = matching(viewer, filter)?;
        let total = found.len() as u64;
        let number = page.page.unwrap_or(0);
        let size = page.size.max(1);
        let content = found
            .into_iter()
            .skip(number as usize * size as usize)
            .take(size as usize)
            .collect();
        Ok(AccessPointPage {
            content,
            page: Some(number),
            size,
            total_elements: Some(total),
            total_pages: Some(total.div_ceil(u64::from(size))),
            next_cursor: None,
        })
    }

    async fn get(&self, viewer: Role, id: i64) -> ApiResult<AccessPoint> {
        let point = find(id)?;
        let calculated = viewer != Role::Guest
            && point
                .extended
                .as_ref()
                .is_some_and(|info| info.peak_load.is_some());
        Ok(AccessPoint {
            summary: for_viewer(point, viewer),
            external_id: format!("stub-{id}"),
            network_name: "Moscow_WiFi_Free".into(),
            access_type: "Открытая сеть".into(),
            source_updated_at: NaiveDate::from_ymd_opt(2026, 11, 1),
            load_calculated_at: calculated.then(calculated_at),
        })
    }

    async fn nearby(
        &self,
        viewer: Role,
        center: GeoPoint,
        distance_to: i32,
        limit: usize,
    ) -> ApiResult<Vec<NearbyAccessPoint>> {
        require_user(viewer)?;
        let mut found: Vec<_> = points()
            .into_iter()
            .filter(|point| point.status != AccessPointStatus::Inactive)
            .map(|point| NearbyAccessPoint {
                distance_m: distance(center, point.location),
                access_point: point,
            })
            .filter(|nearby| nearby.distance_m <= distance_to)
            .collect();
        found.sort_by_key(|nearby| nearby.distance_m);
        found.truncate(limit);
        Ok(found)
    }

    async fn nearest_stops(
        &self,
        viewer: Role,
        access_point_id: i64,
        transport_types: &[TransportType],
        distance_to: i32,
        _limit_per_type: usize,
    ) -> ApiResult<Vec<NearestStop>> {
        require_user(viewer)?;
        let stop = find(access_point_id)?
            .extended
            .and_then(|info| info.nearest_stop);
        Ok(stop
            .into_iter()
            .filter(|stop| {
                transport_types.is_empty()
                    || stop.types.iter().any(|kind| transport_types.contains(kind))
            })
            .filter(|stop| stop.distance_m <= distance_to)
            .collect())
    }

    async fn areas(&self) -> ApiResult<Vec<AdmAreaWithDistricts>> {
        let branch = |area: AdmArea, districts: &[i32]| AdmAreaWithDistricts {
            id: area.id,
            name: area.name,
            short_name: area.short_name,
            districts: districts.iter().copied().map(district).collect(),
        };
        Ok(vec![branch(northern(), &[3]), branch(central(), &[2, 1])])
    }

    async fn map_points(
        &self,
        viewer: Role,
        filter: &CatalogFilter,
        limit: usize,
    ) -> ApiResult<Vec<MapPoint>> {
        Ok(matching(viewer, filter)?
            .into_iter()
            .take(limit)
            .map(|point| MapPoint {
                id: point.id,
                name: point.name,
                location: point.location,
                status: point.status,
                peak_load: point.extended.as_ref().and_then(|info| info.peak_load),
                load_level: point.extended.as_ref().and_then(|info| info.load_level),
            })
            .collect())
    }

    async fn find_stops(&self, viewer: Role, name: &str, limit: usize) -> ApiResult<Vec<Stop>> {
        require_user(viewer)?;
        Ok((1..=3)
            .map(stop)
            .filter(|stop| contains_ignoring_case(&stop.name, name))
            .take(limit)
            .collect())
    }
}

/// Statistics that agree with the made-up catalog.
pub struct StubStats;

fn buckets(locations: [i64; 5], devices: [i64; 5]) -> Vec<StopDistanceBucket> {
    let bounds = [
        (0, Some(100)),
        (100, Some(250)),
        (250, Some(500)),
        (500, Some(1000)),
        (1000, None),
    ];
    bounds
        .into_iter()
        .zip(locations.into_iter().zip(devices))
        .map(
            |((from_m, to_m), (location_count, access_point_count))| StopDistanceBucket {
                from_m,
                to_m,
                location_count,
                access_point_count,
            },
        )
        .collect()
}

#[async_trait]
impl StatsService for StubStats {
    async fn by_adm_area(&self) -> ApiResult<Vec<AdmAreaStats>> {
        let row = |area, location_count, access_point_count| AdmAreaStats {
            adm_area: Some(area),
            location_count,
            access_point_count,
        };
        Ok(vec![row(northern(), 1, 1), row(central(), 2, 6)])
    }

    async fn by_district(
        &self,
        viewer: Role,
        adm_area_id: Option<i32>,
    ) -> ApiResult<Vec<DistrictStats>> {
        let row = |id, adm_area, access_point_count, load| DistrictStats {
            district: district(id),
            adm_area,
            location_count: 1,
            access_point_count,
            avg_peak_load: (viewer != Role::Guest).then_some(load),
        };
        let rows = [
            row(2, central(), 2, 8.0),
            row(3, northern(), 1, 45.0),
            row(1, central(), 4, 72.0),
        ];
        Ok(rows
            .into_iter()
            .filter(|row| adm_area_id.is_none_or(|id| row.adm_area.id == id))
            .collect())
    }

    async fn by_stop_distance(&self, viewer: Role) -> ApiResult<StopDistanceStats> {
        require_user(viewer)?;
        let series = |transport_type, locations, devices| TransportTypeStopDistances {
            transport_type,
            buckets: buckets(locations, devices),
        };
        // Points 1, 2 and 3 are 120, 80 and 400 meters from their stops and have 4, 2 and 1 devices.
        Ok(StopDistanceStats {
            any_type: buckets([1, 1, 1, 0, 0], [2, 4, 1, 0, 0]),
            by_transport_type: vec![
                series(TransportType::Bus, [1, 0, 0, 0, 2], [2, 0, 0, 0, 5]),
                series(TransportType::Mcd, [0, 0, 1, 0, 2], [0, 0, 1, 0, 6]),
                series(TransportType::Metro, [0, 1, 0, 0, 2], [0, 4, 0, 0, 3]),
            ],
        })
    }
}

/// Load model with fixed made-up numbers: nothing is calculated.
pub struct StubLoad {
    current: Mutex<ModelParams>,
}

impl Default for StubLoad {
    fn default() -> Self {
        let shares = |share| DayShares {
            weekday: vec![share; 24],
            weekend: vec![share; 24],
        };
        let values = ModelParamValues {
            house_radius: 200,
            stop_radius: 150,
            min_distance: 10,
            resident_share: shares(0.05),
            transit_share: shares(0.02),
            daily_flow: TransportType::ALL
                .into_iter()
                .map(|kind| (kind, 1000))
                .collect::<BTreeMap<_, _>>(),
            low_quantile: 0.33,
            medium_quantile: 0.66,
        };
        Self {
            current: Mutex::new(ModelParams {
                values,
                version: "1".into(),
                updated_at: None,
                updated_by: None,
                calculated_version: Some("1".into()),
                calculated_at: Some(calculated_at()),
            }),
        }
    }
}

impl StubLoad {
    fn current(&self) -> std::sync::MutexGuard<'_, ModelParams> {
        self.current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A day with the peak in the evening.
fn day(peak: f64) -> Vec<HourLoad> {
    (0..24)
        .map(|hour: u32| {
            let weight = f64::from(24 - hour.abs_diff(PEAK_HOUR));
            let load = (peak * weight / 24.0 * 10.0).round() / 10.0;
            let level = if load <= THRESHOLDS.low_max {
                LoadLevel::Low
            } else if load <= THRESHOLDS.medium_max {
                LoadLevel::Medium
            } else {
                LoadLevel::High
            };
            HourLoad { hour, load, level }
        })
        .collect()
}

#[async_trait]
impl LoadService for StubLoad {
    async fn profile(&self, viewer: Role, access_point_id: i64) -> ApiResult<LoadProfile> {
        require_user(viewer)?;
        let peak = find(access_point_id)?
            .extended
            .and_then(|info| info.peak_load);
        let model_version = self.current().calculated_version.clone();
        Ok(LoadProfile {
            weekday: peak.map(day),
            weekend: peak.map(|peak| day(peak * WEEKEND_FACTOR)),
            thresholds: peak.map(|_| THRESHOLDS),
            model_version,
            calculated_at: peak.map(|_| calculated_at()),
        })
    }

    async fn params(&self, viewer: Role) -> ApiResult<ModelParams> {
        require_admin(viewer)?;
        Ok(self.current().clone())
    }

    async fn update_params(
        &self,
        actor: &Principal,
        _version: &str,
        values: ModelParamValues,
    ) -> ApiResult<ModelParams> {
        require_admin(actor.role)?;
        let mut current = self.current();
        if current.values != values {
            let next = current.version.parse::<u64>().unwrap_or_default() + 1;
            let now = Utc::now();
            *current = ModelParams {
                values,
                version: next.to_string(),
                updated_at: Some(now),
                updated_by: Some(actor.email.clone()),
                calculated_version: Some(next.to_string()),
                calculated_at: Some(now),
            };
        }
        Ok(current.clone())
    }

    async fn recalculate(&self) -> ApiResult<()> {
        // Nothing to calculate: the profiles of the stub are fixed.
        Ok(())
    }
}
