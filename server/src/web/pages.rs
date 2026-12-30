//! Home, catalog, access point card, map, statistics, profile and chat widget (FR-WEB-01..05).

use askama::Template;
use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::{get, post};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

use super::{Chrome, Fields, Visit, WebError, WebResult, render};
use crate::ports::{
    AccessPointView, CatalogFilter, DayType, HourlyLoad, MapPoint, Page, PageRequest, SortField,
    TransportType,
};
use crate::state::AppState;

const MAP_LIMIT: usize = 2000;
const TOP_LIMIT: usize = 10;
const MAX_CHAT_MESSAGE: usize = 500;
const DEFAULT_PAGE_SIZE: i32 = 20;
const MAX_PAGE_SIZE: i32 = 100;
const DEFAULT_SORT: &str = "name,asc";

/// Everything but the unreserved characters of RFC 3986 is encoded.
const QUERY_VALUE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(home))
        .route("/catalog", get(catalog))
        .route("/catalog/rows", get(catalog_rows))
        .route("/catalog/districts", get(catalog_districts))
        .route("/access-points/{id}", get(card))
        .route("/map", get(map))
        .route("/map/points", get(map_points))
        .route("/stats", get(stats))
        .route("/profile", get(profile))
        .route("/chat/widget", post(chat))
}

/// One option of a drop-down list.
pub(super) struct Choice {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>, selected: bool) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            selected,
        }
    }
}

fn encode(value: &str) -> String {
    utf8_percent_encode(value, QUERY_VALUE).to_string()
}

/// Load figures are shown in whole people.
fn whole(load: f64) -> String {
    format!("{load:.0}")
}

struct Count {
    name: String,
    count: i64,
}

#[derive(Template)]
#[template(path = "pages/home.html")]
struct HomePage {
    chrome: Chrome,
    total: i64,
    areas: Vec<Count>,
}

async fn home(State(state): State<AppState>, visit: Visit) -> WebResult<Html<String>> {
    let areas: Vec<_> = state
        .ports
        .stats
        .by_adm_area()
        .await?
        .into_iter()
        .map(|area| Count {
            name: area.adm_area,
            count: area.count,
        })
        .collect();
    render(&HomePage {
        chrome: visit.chrome,
        total: areas.iter().map(|area| area.count).sum(),
        areas,
    })
}

/// The catalog parameters as they came in the address.
struct CatalogQuery {
    adm_area: Option<String>,
    district: Option<String>,
    q: Option<String>,
    transport_type: Option<TransportType>,
    distance_from: Option<i32>,
    distance_to: Option<i32>,
    load_from: Option<f64>,
    load_to: Option<f64>,
    status: Option<String>,
    page: Option<i32>,
    size: Option<i32>,
    sort: Option<String>,
}

impl CatalogQuery {
    fn parse(query: Option<&str>) -> WebResult<Self> {
        let fields = Fields::parse(query.unwrap_or_default().as_bytes());
        let text = |name| fields.get(name).map(str::to_owned);
        let integer = |name| fields.parsed(name, |value| value.parse::<i32>().ok());
        let number = |name| fields.parsed(name, |value| value.parse::<f64>().ok());
        Ok(Self {
            adm_area: text("admArea"),
            district: text("district"),
            q: text("q"),
            transport_type: fields.parsed("transportType", TransportType::parse)?,
            distance_from: integer("distanceFrom")?,
            distance_to: integer("distanceTo")?,
            load_from: number("loadFrom")?,
            load_to: number("loadTo")?,
            status: text("status"),
            page: integer("page")?,
            size: integer("size")?,
            sort: text("sort"),
        })
    }

    /// Blank values do not filter and the others are trimmed.
    fn filter(&self) -> CatalogFilter {
        let trimmed = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        CatalogFilter {
            adm_area: trimmed(&self.adm_area),
            district: trimmed(&self.district),
            query: trimmed(&self.q),
            transport_type: self.transport_type,
            distance_from: self.distance_from,
            distance_to: self.distance_to,
            load_from: self.load_from,
            load_to: self.load_to,
            status: trimmed(&self.status),
        }
    }

    /// The page size is limited so that one request cannot unload the whole catalog; only known
    /// sort fields reach the service.
    fn page_request(&self) -> PageRequest {
        let size = self
            .size
            .unwrap_or(DEFAULT_PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);
        let number = self.page.unwrap_or(0).max(0);
        let mut parts = self.sort.as_deref().unwrap_or(DEFAULT_SORT).split(',');
        let sort = match parts.next() {
            Some("district") => SortField::District,
            Some("distanceToStopM") => SortField::DistanceToStop,
            Some("estimatedLoad") => SortField::EstimatedLoad,
            _ => SortField::Name,
        };
        PageRequest {
            number: u64::from(number.unsigned_abs()),
            size: u64::from(size.unsigned_abs()),
            sort,
            descending: parts
                .next()
                .is_some_and(|direction| direction.eq_ignore_ascii_case("desc")),
        }
    }

    /// An address with the same filters. Encoded, so that it can go into a header.
    fn url(&self, path: &str, page: Option<u64>) -> String {
        let parameters = [
            ("admArea", self.adm_area.clone()),
            ("district", self.district.clone()),
            ("q", self.q.clone()),
            (
                "transportType",
                self.transport_type.map(|kind| kind.name().to_owned()),
            ),
            (
                "distanceFrom",
                self.distance_from.map(|value| value.to_string()),
            ),
            (
                "distanceTo",
                self.distance_to.map(|value| value.to_string()),
            ),
            ("loadFrom", self.load_from.map(|value| value.to_string())),
            ("loadTo", self.load_to.map(|value| value.to_string())),
            ("status", self.status.clone()),
            ("size", self.size.map(|value| value.to_string())),
            ("sort", self.sort.clone()),
            ("page", page.map(|value| value.to_string())),
        ];
        let query: Vec<_> = parameters
            .into_iter()
            .filter_map(|(name, value)| {
                let value = value.filter(|value| !value.trim().is_empty())?;
                Some(format!("{name}={}", encode(&value)))
            })
            .collect();
        if query.is_empty() {
            path.to_owned()
        } else {
            format!("{path}?{}", query.join("&"))
        }
    }
}

struct CatalogRow {
    id: i64,
    name: String,
    adm_area: String,
    district: String,
    transport: &'static str,
    distance: i32,
    load: String,
    level: &'static str,
    level_class: &'static str,
}

impl From<AccessPointView> for CatalogRow {
    fn from(point: AccessPointView) -> Self {
        Self {
            id: point.id,
            name: point.name,
            adm_area: point.adm_area,
            district: point.district,
            transport: point.nearest_transport.label(),
            distance: point.distance_to_stop_m,
            load: whole(point.estimated_load),
            level: point.load_level.label(),
            level_class: point.load_level.css_class(),
        }
    }
}

/// A link to another page of the table, as a plain address and as an htmx request.
struct PageLink {
    href: String,
    fragment: String,
}

struct Table {
    total: u64,
    rows: Vec<CatalogRow>,
    previous: Option<PageLink>,
    next: Option<PageLink>,
    number: u64,
    pages: u64,
}

impl Table {
    fn new(query: &CatalogQuery, page: Page<AccessPointView>) -> Self {
        let link = |number| PageLink {
            href: query.url("/catalog", Some(number)),
            fragment: query.url("/catalog/rows", Some(number)),
        };
        Self {
            total: page.total_elements,
            previous: page.has_previous().then(|| link(page.number - 1)),
            next: page.has_next().then(|| link(page.number + 1)),
            number: page.number + 1,
            pages: page.total_pages(),
            rows: page.content.into_iter().map(CatalogRow::from).collect(),
        }
    }
}

/// The values of the filter form.
struct Filters {
    q: String,
    areas: Vec<Choice>,
    transports: Vec<Choice>,
    distance_from: String,
    distance_to: String,
    load_from: String,
    load_to: String,
    sorts: Vec<Choice>,
    status: String,
    sizes: Vec<Choice>,
}

#[derive(Template)]
#[template(path = "catalog/index.html")]
struct CatalogPage {
    chrome: Chrome,
    filters: Filters,
    districts: Vec<Choice>,
    table: Table,
}

#[derive(Template)]
#[template(path = "catalog/rows.html")]
struct RowsFragment {
    table: Table,
}

#[derive(Template)]
#[template(path = "catalog/filters.html")]
struct DistrictsFragment {
    districts: Vec<Choice>,
}

async fn search(state: &AppState, query: &CatalogQuery) -> WebResult<Table> {
    let page = state
        .ports
        .access_points
        .search(&query.filter(), query.page_request())
        .await?;
    Ok(Table::new(query, page))
}

async fn district_choices(
    state: &AppState,
    adm_area: Option<&str>,
    selected: Option<&str>,
) -> WebResult<Vec<Choice>> {
    let Some(adm_area) = adm_area.filter(|area| !area.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    Ok(state
        .ports
        .stats
        .by_district(adm_area)
        .await?
        .into_iter()
        .map(|item| {
            let label = format!("{} ({})", item.district, item.count);
            let chosen = selected == Some(item.district.as_str());
            Choice::new(item.district, label, chosen)
        })
        .collect())
}

async fn catalog(
    State(state): State<AppState>,
    visit: Visit,
    RawQuery(query): RawQuery,
) -> WebResult<Html<String>> {
    let query = CatalogQuery::parse(query.as_deref())?;
    let table = search(&state, &query).await?;
    let areas = state
        .ports
        .stats
        .by_adm_area()
        .await?
        .into_iter()
        .map(|area| {
            let label = format!("{} ({})", area.adm_area, area.count);
            let selected = query.adm_area.as_deref() == Some(area.adm_area.as_str());
            Choice::new(area.adm_area, label, selected)
        })
        .collect();
    let districts =
        district_choices(&state, query.adm_area.as_deref(), query.district.as_deref()).await?;
    let sorts = [
        ("name,asc", "Название, А–Я"),
        ("name,desc", "Название, Я–А"),
        ("distanceToStopM,asc", "Ближе к остановке"),
        ("estimatedLoad,desc", "Выше нагрузка"),
    ]
    .map(|(value, label)| {
        let selected = query.sort.as_deref().unwrap_or(DEFAULT_SORT) == value;
        Choice::new(value, label, selected)
    });
    let sizes = [10, 20, 50].map(|size| {
        let selected = query.size.unwrap_or(DEFAULT_PAGE_SIZE) == size;
        Choice::new(size.to_string(), size.to_string(), selected)
    });
    let shown = |value: Option<String>| value.unwrap_or_default();
    let filters = Filters {
        q: shown(query.q.clone()),
        areas,
        transports: transport_choices(query.transport_type),
        distance_from: shown(query.distance_from.map(|value| value.to_string())),
        distance_to: shown(query.distance_to.map(|value| value.to_string())),
        load_from: shown(query.load_from.map(|value| value.to_string())),
        load_to: shown(query.load_to.map(|value| value.to_string())),
        sorts: sorts.into(),
        status: shown(query.status.clone()),
        sizes: sizes.into(),
    };
    render(&CatalogPage {
        chrome: visit.chrome,
        filters,
        districts,
        table,
    })
}

fn transport_choices(selected: Option<TransportType>) -> Vec<Choice> {
    TransportType::ALL
        .into_iter()
        .map(|kind| Choice::new(kind.name(), kind.label(), selected == Some(kind)))
        .collect()
}

/// Only the table. The browser shows the address of the catalog page, not of this fragment.
async fn catalog_rows(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> WebResult<Response> {
    let query = CatalogQuery::parse(query.as_deref())?;
    let table = search(&state, &query).await?;
    let address =
        HeaderValue::from_str(&query.url("/catalog", None)).map_err(WebError::internal)?;
    let html = render(&RowsFragment { table })?;
    Ok(([("HX-Push-Url", address)], html).into_response())
}

async fn catalog_districts(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> WebResult<Html<String>> {
    let fields = Fields::parse(query.unwrap_or_default().as_bytes());
    let districts = district_choices(&state, fields.text("admArea"), None).await?;
    render(&DistrictsFragment { districts })
}

struct Stop {
    transport: &'static str,
    name: String,
    distance: i32,
}

#[derive(Template)]
#[template(path = "access-points/card.html")]
struct CardPage {
    chrome: Chrome,
    point: CatalogRow,
    address: String,
    latitude: f64,
    longitude: f64,
    stops: Vec<Stop>,
    hour_labels: String,
    weekday_values: String,
    weekend_values: String,
    weekday_peak: String,
    weekend_peak: String,
}

fn chart_values(hours: &[HourlyLoad]) -> String {
    let values: Vec<_> = hours
        .iter()
        .map(|hour| ((hour.estimated_load + 0.5).floor() as i64).to_string())
        .collect();
    values.join(",")
}

fn peak(hours: &[HourlyLoad]) -> String {
    hours
        .iter()
        .reduce(|best, hour| {
            if hour.estimated_load > best.estimated_load {
                hour
            } else {
                best
            }
        })
        .map_or_else(
            || "нет данных".to_owned(),
            |hour| {
                let load = (hour.estimated_load + 0.5).floor() as i64;
                format!("{}:00, около {load} чел. (оценка)", hour.hour)
            },
        )
}

async fn card(
    State(state): State<AppState>,
    visit: Visit,
    Path(id): Path<String>,
) -> WebResult<Html<String>> {
    let id: i64 = id.parse().map_err(|_| WebError::bad_request())?;
    let access_points = &state.ports.access_points;
    let point = access_points
        .find_by_id(id)
        .await?
        .ok_or_else(WebError::not_found)?;
    let weekday = access_points.load_profile(id, DayType::Weekday).await?;
    let weekend = access_points.load_profile(id, DayType::Weekend).await?;
    let mut stops: Vec<_> = access_points
        .nearest_stops(id)
        .await?
        .into_iter()
        .map(|stop| Stop {
            transport: stop.transport_type.label(),
            name: stop.name,
            distance: stop.distance_m,
        })
        .collect();
    stops.sort_by_key(|stop| stop.transport);
    let hour_labels: Vec<_> = (0..24).map(|hour| format!("{hour}:00")).collect();
    render(&CardPage {
        chrome: visit.chrome,
        address: point.address.clone(),
        latitude: point.latitude,
        longitude: point.longitude,
        point: point.into(),
        stops,
        hour_labels: hour_labels.join("|"),
        weekday_values: chart_values(&weekday),
        weekend_values: chart_values(&weekend),
        weekday_peak: peak(&weekday),
        weekend_peak: peak(&weekend),
    })
}

#[derive(Template)]
#[template(path = "map/index.html")]
struct MapPage {
    chrome: Chrome,
    areas: Vec<Choice>,
    /// Where the script loads the points from.
    source: String,
}

async fn map(
    State(state): State<AppState>,
    visit: Visit,
    RawQuery(query): RawQuery,
) -> WebResult<Html<String>> {
    let fields = Fields::parse(query.unwrap_or_default().as_bytes());
    let selected = fields.text("admArea");
    let source = selected.map_or_else(
        || "/map/points".to_owned(),
        |area| format!("/map/points?admArea={}", encode(area)),
    );
    let areas = state
        .ports
        .stats
        .by_adm_area()
        .await?
        .into_iter()
        .map(|area| {
            let label = format!("{} ({})", area.adm_area, area.count);
            let chosen = selected == Some(area.adm_area.as_str());
            Choice::new(area.adm_area, label, chosen)
        })
        .collect();
    render(&MapPage {
        chrome: visit.chrome,
        areas,
        source,
    })
}

async fn map_points(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> WebResult<Json<Vec<MapPoint>>> {
    let fields = Fields::parse(query.unwrap_or_default().as_bytes());
    let filter = CatalogFilter {
        adm_area: fields.text("admArea").map(str::to_owned),
        ..CatalogFilter::default()
    };
    let points = state
        .ports
        .access_points
        .map_points(&filter, MAP_LIMIT)
        .await?;
    Ok(Json(points))
}

/// The labels and values of one chart, in the format charts.js reads.
struct Chart {
    labels: String,
    values: String,
}

impl Chart {
    fn new<'a>(bars: impl Iterator<Item = (&'a str, String)>) -> Self {
        let (labels, values): (Vec<_>, Vec<_>) = bars.unzip();
        Self {
            labels: labels.join("|"),
            values: values.join(","),
        }
    }

    fn of_counts(counts: &[Count]) -> Self {
        Self::new(
            counts
                .iter()
                .map(|item| (item.name.as_str(), item.count.to_string())),
        )
    }
}

struct TopPoint {
    id: i64,
    name: String,
    adm_area: String,
    load: String,
}

struct TopDistrict {
    district: String,
    adm_area: String,
    count: i64,
    average: String,
}

#[derive(Template)]
#[template(path = "stats/index.html")]
struct StatsPage {
    chrome: Chrome,
    total: i64,
    area_choices: Vec<Choice>,
    transports: Vec<Choice>,
    areas: Vec<Count>,
    area_chart: Chart,
    selected_area: Option<String>,
    districts: Vec<Count>,
    district_chart: Chart,
    buckets: Vec<Count>,
    bucket_chart: Chart,
    top: Vec<TopPoint>,
    top_districts: Vec<TopDistrict>,
    top_district_chart: Chart,
}

/// Whether the browser asks for Russian, which writes a comma before the fraction.
fn prefers_russian(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim_start().to_ascii_lowercase().starts_with("ru"))
}

async fn stats(
    State(state): State<AppState>,
    visit: Visit,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> WebResult<Html<String>> {
    let fields = Fields::parse(query.unwrap_or_default().as_bytes());
    let selected_area = fields.text("admArea").map(str::to_owned);
    let transport = fields.parsed("transportType", TransportType::parse)?;
    let stats = &state.ports.stats;

    let areas: Vec<_> = stats
        .by_adm_area()
        .await?
        .into_iter()
        .map(|area| Count {
            name: area.adm_area,
            count: area.count,
        })
        .collect();
    let districts: Vec<_> = match &selected_area {
        Some(area) => stats
            .by_district(area)
            .await?
            .into_iter()
            .map(|item| Count {
                name: item.district,
                count: item.count,
            })
            .collect(),
        None => Vec::new(),
    };
    let buckets: Vec<_> = stats
        .by_stop_distance(transport)
        .await?
        .into_iter()
        .map(|bucket| Count {
            name: bucket.label,
            count: bucket.count,
        })
        .collect();
    let top = stats
        .top_by_load(TOP_LIMIT)
        .await?
        .into_iter()
        .map(|point| TopPoint {
            id: point.id,
            name: point.name,
            adm_area: point.adm_area,
            load: whole(point.estimated_load),
        })
        .collect();

    let top_districts = stats.top_districts_by_load(TOP_LIMIT).await?;
    // The chart reads numbers, so its values keep a dot in every locale.
    let labels: Vec<_> = top_districts
        .iter()
        .map(|item| format!("{} ({})", item.district, item.adm_area))
        .collect();
    let top_district_chart = Chart::new(
        labels
            .iter()
            .map(String::as_str)
            .zip(&top_districts)
            .map(|(label, item)| (label, format!("{:.1}", item.average_load))),
    );
    let russian = prefers_russian(&headers);
    let top_districts = top_districts
        .into_iter()
        .map(|item| {
            let average = format!("{:.1}", item.average_load);
            TopDistrict {
                district: item.district,
                adm_area: item.adm_area,
                count: item.count,
                average: if russian {
                    average.replace('.', ",")
                } else {
                    average
                },
            }
        })
        .collect();

    render(&StatsPage {
        chrome: visit.chrome,
        total: areas.iter().map(|area| area.count).sum(),
        area_choices: areas
            .iter()
            .map(|area| {
                let selected = selected_area.as_deref() == Some(area.name.as_str());
                Choice::new(area.name.clone(), area.name.clone(), selected)
            })
            .collect(),
        transports: transport_choices(transport),
        area_chart: Chart::of_counts(&areas),
        district_chart: Chart::of_counts(&districts),
        bucket_chart: Chart::of_counts(&buckets),
        areas,
        selected_area,
        districts,
        buckets,
        top,
        top_districts,
        top_district_chart,
    })
}

#[derive(Template)]
#[template(path = "profile/index.html")]
struct ProfilePage {
    chrome: Chrome,
    role: &'static str,
}

async fn profile(visit: Visit) -> WebResult<Html<String>> {
    let role = visit.user()?.role.as_str();
    render(&ProfilePage {
        chrome: visit.chrome,
        role,
    })
}

#[derive(Template)]
#[template(path = "chat/messages.html")]
struct Exchange<'a> {
    question: &'a str,
    answer: &'a str,
}

async fn chat(
    State(state): State<AppState>,
    visit: Visit,
    form: Fields,
) -> WebResult<Html<String>> {
    let question = form.get("message").unwrap_or_default().trim();
    if question.is_empty() || question.encode_utf16().count() > MAX_CHAT_MESSAGE {
        return Err(WebError::bad_request());
    }
    let answer = state
        .ports
        .chat
        .reply(&visit.user()?.email, question)
        .await?;
    render(&Exchange {
        question,
        answer: &answer,
    })
}
