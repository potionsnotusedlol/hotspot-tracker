//! Statistics (FR-STAT-01..04), the rules of the `stats` operations of `docs/openapi.yaml`. Only
//! active and unknown points are counted.
//!
//! The top of access points by load (FR-STAT-04) is the catalog search sorted by peak load; the top
//! of districts is sorted by the caller from [`StatsService::by_district`].

use async_trait::async_trait;
use serde::Serialize;

use crate::domain::TransportType;
use crate::error::ApiResult;
use crate::services::catalog::{AdmArea, District};
use crate::users::Role;

/// Counts of one administrative area, or of the points without one.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmAreaStats {
    pub adm_area: Option<AdmArea>,
    pub location_count: i64,
    pub access_point_count: i64,
}

/// Counts of one district.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DistrictStats {
    pub district: District,
    pub adm_area: AdmArea,
    pub location_count: i64,
    pub access_point_count: i64,
    /// Absent for a guest and when nothing is calculated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_peak_load: Option<f64>,
}

/// Points with a stop between `from_m` and `to_m` meters; the last bucket has no upper bound.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopDistanceBucket {
    pub from_m: i32,
    pub to_m: Option<i32>,
    pub location_count: i64,
    pub access_point_count: i64,
}

/// The five buckets by the distance to the nearest stop of one transport type.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransportTypeStopDistances {
    pub transport_type: TransportType,
    pub buckets: Vec<StopDistanceBucket>,
}

/// Points grouped by the distance to the nearest stop (FR-STAT-02, FR-STAT-03).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopDistanceStats {
    /// The five buckets for the nearest stop of any type.
    pub any_type: Vec<StopDistanceBucket>,
    /// A series per type that has stops, in the order of [`TransportType`].
    pub by_transport_type: Vec<TransportTypeStopDistances>,
}

#[async_trait]
pub trait StatsService: Send + Sync {
    /// Every administrative area sorted by name, also with zero counts. The same for every role.
    async fn by_adm_area(&self) -> ApiResult<Vec<AdmAreaStats>>;

    /// Every district sorted by name, also with zero counts. `adm_area_id` keeps the districts of
    /// one area; an unknown id gives an empty list.
    async fn by_district(
        &self,
        viewer: Role,
        adm_area_id: Option<i32>,
    ) -> ApiResult<Vec<DistrictStats>>;

    /// Distribution by the distance to the nearest stop. USER and above, 401 for a guest.
    async fn by_stop_distance(&self, viewer: Role) -> ApiResult<StopDistanceStats>;
}
