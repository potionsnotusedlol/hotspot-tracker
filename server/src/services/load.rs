//! Load model (FR-LOAD): reading the calculated values, the parameters and the recalculation. The
//! rules are those of the `load` and `model-params` operations of `docs/openapi.yaml`.

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::jwt::Principal;
use crate::domain::{LoadLevel, TransportType};
use crate::error::ApiResult;
use crate::users::Role;

/// Estimated load of one hour, Moscow time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct HourLoad {
    /// 0 to 23.
    pub hour: u32,
    /// People per physical access point, an estimate of the model and not measured traffic.
    pub load: f64,
    pub level: LoadLevel,
}

/// Upper bounds of the low and the medium level, the same for every point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadThresholds {
    pub low_max: f64,
    pub medium_max: f64,
}

/// Load of one access point by hours (FR-LOAD-01). For an inactive or not yet calculated point the
/// days, the thresholds and the calculation time are absent.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadProfile {
    pub weekday: Option<Vec<HourLoad>>,
    pub weekend: Option<Vec<HourLoad>>,
    pub thresholds: Option<LoadThresholds>,
    /// Version of the parameters the values were calculated with.
    pub model_version: Option<String>,
    pub calculated_at: Option<DateTime<Utc>>,
}

/// 24 shares from 0 to 1 for each day type, the index is the hour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayShares {
    pub weekday: Vec<f64>,
    pub weekend: Vec<f64>,
}

/// Parameters of the load model (FR-LOAD-04), meaning and bounds are those of `model-params`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelParamValues {
    pub house_radius: i32,
    pub stop_radius: i32,
    pub min_distance: i32,
    pub resident_share: DayShares,
    pub transit_share: DayShares,
    pub daily_flow: BTreeMap<TransportType, i32>,
    pub low_quantile: f64,
    pub medium_quantile: f64,
}

/// The current parameters and what the loads shown now were calculated with (FR-LOAD-06).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelParams {
    pub values: ModelParamValues,
    pub version: String,
    /// Absent while the values come from the server configuration, like the author.
    pub updated_at: Option<DateTime<Utc>>,
    pub updated_by: Option<String>,
    /// Absent before the first calculation, like its time.
    pub calculated_version: Option<String>,
    pub calculated_at: Option<DateTime<Utc>>,
}

#[async_trait]
pub trait LoadService: Send + Sync {
    /// Load of one access point, both day types. USER and above: 401 for a guest, 404 for an
    /// unknown id.
    async fn profile(&self, viewer: Role, access_point_id: i64) -> ApiResult<LoadProfile>;

    /// The current parameters. ADMIN only.
    async fn params(&self, viewer: Role) -> ApiResult<ModelParams>;

    /// Replaces the parameters and starts a recalculation in the background. ADMIN only, the
    /// change is audited.
    ///
    /// Values equal to the current ones change nothing, except that a failed recalculation starts
    /// again. `version` is the version that was edited: 409 if the parameters have been changed
    /// since.
    async fn update_params(
        &self,
        actor: &Principal,
        version: &str,
        values: ModelParamValues,
    ) -> ApiResult<ModelParams>;

    /// Schedules a recalculation with the current parameters. The import calls it after the data
    /// have changed. The previous result is read as a whole until the new one replaces it at once.
    async fn recalculate(&self) -> ApiResult<()>;
}
