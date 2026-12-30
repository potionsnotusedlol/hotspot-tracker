//! Report parameters, checked before queueing and stored with the job as a query string.

use std::collections::HashMap;

use super::ReportType;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportParams {
    pub access_point_id: Option<i64>,
    pub adm_area: Option<String>,
    pub district: Option<String>,
    pub days: Option<i32>,
}

fn has_text(value: &Option<String>) -> bool {
    value
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
}

impl ReportParams {
    /// The error text is written for the user.
    pub fn validate(&self, kind: ReportType) -> Result<(), &'static str> {
        match kind {
            ReportType::AccessPoint if self.access_point_id.is_none() => {
                Err("Укажите идентификатор точки")
            }
            ReportType::District if !has_text(&self.adm_area) => Err("Выберите округ"),
            ReportType::Usage if self.days.is_some_and(|days| !(1..=365).contains(&days)) => {
                Err("Период задаётся от 1 до 365 дней")
            }
            _ => Ok(()),
        }
    }

    /// Empty when there are no parameters, for example for the Moscow summary.
    pub fn to_query(&self) -> String {
        let mut query = form_urlencoded::Serializer::new(String::new());
        if let Some(id) = self.access_point_id {
            query.append_pair("accessPointId", &id.to_string());
        }
        if has_text(&self.adm_area) {
            query.append_pair("admArea", self.adm_area.as_deref().unwrap_or_default());
        }
        if has_text(&self.district) {
            query.append_pair("district", self.district.as_deref().unwrap_or_default());
        }
        if let Some(days) = self.days {
            query.append_pair("days", &days.to_string());
        }
        query.finish()
    }

    /// Reads a string written by [`Self::to_query`]; fails when a stored number is damaged.
    pub fn from_query(query: &str) -> Result<Self, std::num::ParseIntError> {
        let mut values: HashMap<String, String> = form_urlencoded::parse(query.as_bytes())
            .into_owned()
            .collect();
        Ok(Self {
            access_point_id: values
                .remove("accessPointId")
                .map(|value| value.parse())
                .transpose()?,
            adm_area: values.remove("admArea"),
            district: values.remove("district"),
            days: values
                .remove("days")
                .map(|value| value.parse())
                .transpose()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(
        access_point_id: Option<i64>,
        adm_area: Option<&str>,
        district: Option<&str>,
        days: Option<i32>,
    ) -> ReportParams {
        ReportParams {
            access_point_id,
            adm_area: adm_area.map(str::to_owned),
            district: district.map(str::to_owned),
            days,
        }
    }

    #[test]
    fn each_report_type_requires_its_own_parameters() {
        let empty = ReportParams::default();
        assert!(empty.validate(ReportType::AccessPoint).is_err());
        assert!(empty.validate(ReportType::District).is_err());
        assert!(empty.validate(ReportType::Moscow).is_ok());
        assert!(empty.validate(ReportType::Usage).is_ok());
        assert!(
            params(Some(5), None, None, None)
                .validate(ReportType::AccessPoint)
                .is_ok()
        );
        for blank in ["", "   "] {
            let blank = params(None, Some(blank), Some("District"), None);
            assert!(blank.validate(ReportType::District).is_err());
        }
        assert!(
            params(None, Some("Area"), None, None)
                .validate(ReportType::District)
                .is_ok()
        );
    }

    #[test]
    fn the_usage_period_is_one_to_365_days() {
        for (days, valid) in [
            (-1, false),
            (0, false),
            (1, true),
            (30, true),
            (365, true),
            (366, false),
        ] {
            let checked = params(None, None, None, Some(days)).validate(ReportType::Usage);
            assert_eq!(checked.is_ok(), valid, "{days} days");
        }
    }

    #[test]
    fn parameters_survive_the_query_string() {
        for area in [
            "Центральный административный округ",
            "A&accessPointId=7",
            "A=B",
            "A+B",
            "100%",
            "A#B",
        ] {
            let stored = params(Some(5), Some(area), Some("D"), Some(30));
            assert_eq!(ReportParams::from_query(&stored.to_query()), Ok(stored));
        }
    }

    #[test]
    fn no_parameters_are_an_empty_string() {
        assert_eq!(ReportParams::default().to_query(), "");
        assert_eq!(ReportParams::from_query(""), Ok(ReportParams::default()));
    }
}
