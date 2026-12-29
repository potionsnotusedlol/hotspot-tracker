//! Access point catalog (FR-CAT-01..06), the only way clients read access points.
//!
//! The rules are those of the `access-points` and `dictionaries` operations of `docs/openapi.yaml`.
//! Errors: 401 when a guest asks for what a guest may not (checked before the arguments), 400 for
//! invalid arguments, 404 for an unknown access point.

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;

use crate::domain::{AccessPointStatus, LoadLevel, TransportType};
use crate::error::ApiResult;
use crate::users::Role;

/// WGS 84 coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct GeoPoint {
    pub lat: f64,
    pub lon: f64,
}

/// Administrative area of Moscow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmArea {
    pub id: i32,
    pub name: String,
    pub short_name: String,
}

/// District of Moscow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct District {
    pub id: i32,
    pub name: String,
}

/// One branch of the area dictionary, districts sorted by name.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmAreaWithDistricts {
    pub id: i32,
    pub name: String,
    pub short_name: String,
    pub districts: Vec<District>,
}

/// A ground transport stop or a rail station around an access point.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearestStop {
    pub id: i64,
    pub name: String,
    pub types: Vec<TransportType>,
    /// Meters, to the nearest exit that is not closed for rail.
    pub distance_m: i32,
    pub location: GeoPoint,
    pub routes: Vec<String>,
    /// Rail line.
    pub line: Option<String>,
    /// The nearest exit of a rail station.
    pub exit_name: Option<String>,
}

/// A stop or a station found by name.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stop {
    pub id: i64,
    pub name: String,
    pub types: Vec<TransportType>,
    pub location: GeoPoint,
    pub line: Option<String>,
}

/// What only USER and above see. A value is absent when there is nothing to show: no stops in the
/// data, or the load is not calculated.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtendedInfo {
    pub nearest_stop: Option<NearestStop>,
    /// Estimated people per device at the busiest hour of a weekday.
    pub peak_load: Option<f64>,
    pub load_level: Option<LoadLevel>,
}

/// A point in lists.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessPointSummary {
    pub id: i64,
    pub name: String,
    pub address: String,
    /// Absent for points outside every border, like the district.
    pub adm_area: Option<AdmArea>,
    pub district: Option<District>,
    pub location: GeoPoint,
    pub status: AccessPointStatus,
    /// Physical devices at the location.
    pub access_point_count: i32,
    pub coverage_radius_m: i32,
    /// Absent for a guest: its fields are then missing from the response, not null.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub extended: Option<ExtendedInfo>,
}

/// Card of an access point (FR-CAT-04).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessPoint {
    #[serde(flatten)]
    pub summary: AccessPointSummary,
    pub external_id: String,
    pub network_name: String,
    pub access_type: String,
    pub source_updated_at: Option<NaiveDate>,
    /// Absent for a guest and when the load is not calculated.
    pub load_calculated_at: Option<DateTime<Utc>>,
}

/// One page of the catalog. In keyset mode the page number and the totals are absent.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessPointPage {
    pub content: Vec<AccessPointSummary>,
    pub page: Option<u32>,
    pub size: u32,
    pub total_elements: Option<u64>,
    pub total_pages: Option<u64>,
    /// Absent on the last page and for a guest.
    pub next_cursor: Option<String>,
}

/// An access point found around a coordinate (FR-CAT-05).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearbyAccessPoint {
    pub distance_m: i32,
    pub access_point: AccessPointSummary,
}

/// A marker of the web map. The load is absent for a guest.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPoint {
    pub id: i64,
    pub name: String,
    pub location: GeoPoint,
    pub status: AccessPointStatus,
    pub peak_load: Option<f64>,
    pub load_level: Option<LoadLevel>,
}

/// Filters of the catalog (FR-CAT-02), combined with AND. An absent value does not filter.
#[derive(Clone, Debug, Default)]
pub struct CatalogFilter {
    /// Non-exact address search.
    pub query: Option<String>,
    pub adm_area_id: Option<i32>,
    pub district_id: Option<i32>,
    /// Absent keeps active and unknown points only.
    pub status: Option<AccessPointStatus>,
    /// Kind of the nearest stop, USER and above.
    pub transport_type: Option<TransportType>,
    /// Meters to the nearest stop, USER and above.
    pub distance_to: Option<i32>,
    /// Bounds of the peak load in people per device, USER and above.
    pub load_from: Option<f64>,
    pub load_to: Option<f64>,
}

/// Sortable fields. The stop distance and the peak load are for USER and above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortField {
    AdmArea,
    District,
    Status,
    NearestStopDistance,
    PeakLoad,
}

/// One sort key. Points without a value come last in both directions, and the id in ascending
/// order is always applied after the given keys.
#[derive(Clone, Copy, Debug)]
pub struct Sort {
    pub field: SortField,
    pub ascending: bool,
}

/// Page mode (`page`) or keyset mode (`cursor`, FR-CAT-03). Both at once are an error, neither
/// means the first page.
#[derive(Clone, Debug)]
pub struct PageRequest {
    /// Zero-based.
    pub page: Option<u32>,
    /// 1 to 100.
    pub size: u32,
    /// `next_cursor` of the previous page, USER and above.
    pub cursor: Option<String>,
}

impl PageRequest {
    /// Page size when the caller does not choose one.
    pub const DEFAULT_SIZE: u32 = 20;
}

impl Default for PageRequest {
    /// The first page of the default size.
    fn default() -> Self {
        Self {
            page: None,
            size: Self::DEFAULT_SIZE,
            cursor: None,
        }
    }
}

#[async_trait]
pub trait AccessPointService: Send + Sync {
    /// Filtered, sorted and paged list; an empty `sort` means the district in ascending order.
    ///
    /// A guest gets 401 for a page above 4, a size above 20, a cursor, and for the filters and
    /// sort fields marked "USER and above". A cursor that does not match the filter and the sort
    /// is 400.
    async fn search(
        &self,
        viewer: Role,
        filter: &CatalogFilter,
        sort: &[Sort],
        page: &PageRequest,
    ) -> ApiResult<AccessPointPage>;

    /// Card of one access point. An inactive one is returned too.
    async fn get(&self, viewer: Role, id: i64) -> ApiResult<AccessPoint>;

    /// Active and unknown points around a coordinate, by distance. USER and above.
    ///
    /// The coordinate may be where a person is: it must not get into logs. `distance_to` is 10 to
    /// 5000 meters, `limit` 1 to 50.
    async fn nearby(
        &self,
        viewer: Role,
        center: GeoPoint,
        distance_to: i32,
        limit: usize,
    ) -> ApiResult<Vec<NearbyAccessPoint>>;

    /// Stops and stations around an access point, by distance. USER and above.
    ///
    /// No `transport_types` means all of them. `distance_to` is 10 to 5000 meters,
    /// `limit_per_type` 1 to 10.
    async fn nearest_stops(
        &self,
        viewer: Role,
        access_point_id: i64,
        transport_types: &[TransportType],
        distance_to: i32,
        limit_per_type: usize,
    ) -> ApiResult<Vec<NearestStop>>;

    /// The tree of administrative areas and districts, sorted by name. Anyone.
    async fn areas(&self) -> ApiResult<Vec<AdmAreaWithDistricts>>;

    /// Markers for the web map (FR-WEB-03), with the filters and guest rules of `search`. An
    /// implementation may cap `limit`.
    async fn map_points(
        &self,
        viewer: Role,
        filter: &CatalogFilter,
        limit: usize,
    ) -> ApiResult<Vec<MapPoint>>;

    /// Stops and stations by a part of the name, for the chat bot (FR-CHAT-01). USER and above.
    /// The name has at least 3 characters, `limit` is 1 to 50.
    async fn find_stops(&self, viewer: Role, name: &str, limit: usize) -> ApiResult<Vec<Stop>>;
}
