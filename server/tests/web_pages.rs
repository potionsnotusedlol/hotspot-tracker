//! Home, catalog, access point card, map and statistics (FR-WEB-01..03, FR-CAT, FR-STAT-01..04).
//!
//! The web shows what the ports return without recalculating it, load is labelled as an estimate
//! and values from the request and from the data are escaped.

mod browser;
mod common;
mod fakes;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use browser::Browser;
use fakes::{FakeAccessPoints, FakeStats, point};
use hotspot_server::ports::{
    CatalogFilter, DistrictLoad, LoadLevel, MapPoint, NearestStop, PageRequest, Ports, SortField,
    TransportType,
};
use hotspot_server::users::Role;

const ADM_AREA: &str = "Центральный";
/// Every load figure is marked as a model estimate.
const ESTIMATE: &str = "расчётная оценка";

async fn site(
    catalog: FakeAccessPoints,
    stats: FakeStats,
) -> (Browser, Arc<FakeAccessPoints>, Arc<FakeStats>) {
    let catalog = Arc::new(catalog);
    let stats = Arc::new(stats);
    let browser = Browser::with_ports(Ports {
        access_points: catalog.clone(),
        stats: stats.clone(),
        ..Ports::demo()
    })
    .await;
    (browser, catalog, stats)
}

fn catalog_of(total: u64) -> FakeAccessPoints {
    FakeAccessPoints {
        total,
        ..FakeAccessPoints::default()
    }
}

/// Runs one catalog request and returns what the service was asked for.
async fn searched(path: &str) -> (CatalogFilter, PageRequest) {
    let (mut browser, catalog, _) = site(catalog_of(45), FakeStats::default()).await;
    browser.get(path).await.assert_shows(&[]);
    let searches = catalog.searches.lock().unwrap();
    assert_eq!(searches.len(), 1);
    searches[0].clone()
}

#[tokio::test]
async fn the_demo_site_renders_every_public_page() {
    let mut browser = Browser::open().await;
    for path in [
        "/",
        "/catalog",
        "/catalog/rows",
        "/catalog/districts",
        "/catalog?admArea=%D0%A6%D0%B5%D0%BD%D1%82%D1%80%D0%B0%D0%BB%D1%8C%D0%BD%D1%8B%D0%B9+%D0%BE%D0%BA%D1%80%D1%83%D0%B3",
        "/access-points/5",
        "/map",
        "/map/points",
        "/stats",
        "/login",
        "/register",
    ] {
        let shown = browser.get(path).await;
        assert_eq!(shown.status, StatusCode::OK, "{path}: {}", shown.body);
    }
    browser
        .get("/")
        .await
        .assert_shows(&["Часть данных демонстрационная", "<strong>60</strong>"]);
}

#[tokio::test]
async fn the_home_page_adds_up_the_areas() {
    let stats = FakeStats {
        adm_areas: vec![("A", 3), ("B", 4)],
        ..FakeStats::default()
    };
    let (mut browser, _, _) = site(FakeAccessPoints::default(), stats).await;
    browser
        .get("/")
        .await
        .assert_shows(&["Точек доступа: <strong>7</strong>", "<td>A</td>"]);
}

#[tokio::test]
async fn unknown_pages_and_points_show_the_error_page() {
    let mut browser = Browser::open().await;
    let missing = browser.get("/access-points/404").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert!(missing.body.contains("Страница не найдена"));
    assert!(missing.body.contains("<html"));

    let broken = browser.get("/access-points/five").await;
    assert_eq!(broken.status, StatusCode::BAD_REQUEST);
    assert!(broken.body.contains("Что-то пошло не так"));

    // A guest is not told whether an unlisted path exists.
    assert_eq!(browser.get("/no-such-page").await.location(), "/login");
    browser.sign_in("user@example.com", Role::User);
    assert_eq!(
        browser.get("/no-such-page").await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn the_card_shows_both_day_profiles_and_the_stops() {
    let loads = |peak_hour: usize, peak: f64| {
        let mut loads = vec![10.0; 24];
        loads[peak_hour] = peak;
        loads
    };
    let stop = |transport_type, name: &str, distance_m| NearestStop {
        transport_type,
        name: name.to_owned(),
        distance_m,
        rank: 1,
    };
    let catalog = FakeAccessPoints {
        total: 9,
        profiles: Some((loads(18, 300.0), loads(13, 120.0))),
        stops: vec![
            stop(TransportType::Tram, "Stop T", 300),
            stop(TransportType::Bus, "Stop B", 100),
        ],
        ..FakeAccessPoints::default()
    };
    let (mut browser, _, _) = site(catalog, FakeStats::default()).await;
    let card = browser.get("/access-points/5").await;

    let hours: Vec<_> = (0..24).map(|hour| format!("{hour}:00")).collect();
    let weekday: Vec<_> = (0..24)
        .map(|hour| if hour == 18 { "300" } else { "10" })
        .collect();
    card.assert_shows(&[
        ESTIMATE,
        &format!("data-labels=\"{}\"", hours.join("|")),
        &format!("data-values=\"{}\"", weekday.join(",")),
        "18:00, около 300 чел. (оценка)",
        "13:00, около 120 чел. (оценка)",
        "<span>121</span> чел.",
        "data-lat=\"55.75\"",
        "<title>Point 5 · Wi-Fi Москвы</title>",
    ]);
    // Stops are listed by the name of the transport.
    assert!(card.body.find("Stop B").unwrap() < card.body.find("Stop T").unwrap());
    assert!(card.body.contains("чтобы скачать отчёт по точке"));
}

#[tokio::test]
async fn map_points_are_json_and_limited_to_2000() {
    let catalog = FakeAccessPoints {
        map: vec![MapPoint {
            id: 7,
            name: "Point 7".to_owned(),
            latitude: 55.7,
            longitude: 37.6,
            estimated_load: 150.0,
            load_level: LoadLevel::High,
        }],
        ..FakeAccessPoints::default()
    };
    let (mut browser, catalog, _) = site(catalog, FakeStats::default()).await;

    let shown = browser.get("/map/points?admArea=Area+A").await;
    let points: serde_json::Value = serde_json::from_str(&shown.body).unwrap();
    assert_eq!(
        points,
        serde_json::json!([{
            "id": 7,
            "name": "Point 7",
            "latitude": 55.7,
            "longitude": 37.6,
            "estimatedLoad": 150.0,
            "loadLevel": "HIGH"
        }])
    );
    browser.get("/map/points?admArea=+").await.assert_shows(&[]);

    let requests = catalog.map_requests.lock().unwrap();
    let area = |name: &str| CatalogFilter {
        adm_area: Some(name.to_owned()),
        ..CatalogFilter::default()
    };
    assert_eq!(
        *requests,
        [(area("Area A"), 2000), (CatalogFilter::default(), 2000)]
    );
}

#[tokio::test]
async fn the_map_page_loads_the_points_of_the_area_by_an_encoded_address() {
    let mut browser = Browser::open().await;
    let shown = browser
        .get("/map?admArea=%D0%A6%D0%B5%D0%BD%D1%82%D1%80%D0%B0%D0%BB%D1%8C%D0%BD%D1%8B%D0%B9")
        .await;
    assert!(
        shown
            .attribute("data-source")
            .starts_with("/map/points?admArea=%D0%A6")
    );
    let everything = browser.get("/map").await;
    assert_eq!(everything.attribute("data-source"), "/map/points");
}

#[tokio::test]
async fn statistics_ask_for_districts_only_of_a_chosen_area() {
    let stats = FakeStats {
        adm_areas: vec![("A", 3), ("B", 4)],
        ..FakeStats::default()
    };
    let (mut browser, _, stats) = site(FakeAccessPoints::default(), stats).await;
    let shown = browser.get("/stats").await;

    shown.assert_shows(&[
        "Всего точек: <strong>7</strong>",
        "data-labels=\"A|B\" data-values=\"3,4\"",
        "Топ-10 районов по средней нагрузке",
    ]);
    assert!(!shown.body.contains("Районы округа"));
    assert_eq!(
        stats.calls(),
        [
            "by_adm_area",
            "by_stop_distance ALL",
            "top_by_load 10",
            "top_districts_by_load 10"
        ]
    );
}

#[tokio::test]
async fn statistics_of_an_area_show_districts_and_transport_distances() {
    let stats = FakeStats {
        districts: vec![("D1", 2), ("D2", 1)],
        buckets: vec![("0-100", 5), ("100-250", 6)],
        ..FakeStats::default()
    };
    let (mut browser, _, stats) = site(FakeAccessPoints::default(), stats).await;
    let shown = browser.get("/stats?admArea=A&transportType=METRO").await;

    shown.assert_shows(&[
        "Районы округа «<span>A</span>»",
        "data-labels=\"D1|D2\" data-values=\"2,1\"",
        "data-labels=\"0-100|100-250\" data-values=\"5,6\"",
        "<option value=\"METRO\" selected>Метро</option>",
    ]);
    assert!(stats.calls().contains(&"by_stop_distance METRO".to_owned()));
    let unknown = browser.get("/stats?transportType=PLANE").await;
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn top_districts_are_escaped_and_their_chart_values_keep_a_dot() {
    let district = |adm_area: &str, district: &str, average_load| DistrictLoad {
        adm_area: adm_area.to_owned(),
        district: district.to_owned(),
        count: 1,
        average_load,
    };
    let stats = FakeStats {
        top_districts: vec![
            district("<b>Area</b>", "<img src=x onerror=alert(1)>", 1234.56),
            district("A", "D2", 120.0),
        ],
        ..FakeStats::default()
    };
    let (mut browser, _, _) = site(FakeAccessPoints::default(), stats).await;

    let russian = browser
        .send(
            Method::GET,
            "/stats",
            &[("accept-language", "ru-RU,ru;q=0.9")],
            String::new(),
        )
        .await;
    russian.assert_shows(&[
        "data-values=\"1234.6,120.0\"",
        "<td>1234,6</td>",
        "&#60;img src=x onerror=alert(1)&#62;",
    ]);
    assert!(!russian.body.contains("<img src=x onerror=alert(1)>"));
    assert!(!russian.body.contains("<b>Area</b>"));
    browser
        .get("/stats")
        .await
        .assert_shows(&["<td>1234.6</td>"]);
}

#[tokio::test]
async fn the_catalog_starts_with_twenty_points_by_name() {
    let (filter, page) = searched("/catalog").await;
    assert_eq!(filter, CatalogFilter::default());
    assert_eq!(page, PageRequest::new(0, 20));
}

#[tokio::test]
async fn page_size_and_number_are_limited() {
    assert_eq!(searched("/catalog/rows?size=100000").await.1.size, 100);
    let (_, page) = searched("/catalog/rows?size=-5&page=-3").await;
    assert_eq!((page.size, page.number), (1, 0));
}

#[tokio::test]
async fn only_known_sort_fields_reach_the_service() {
    let (_, page) = searched("/catalog/rows?sort=estimatedLoad,desc").await;
    assert_eq!(
        (page.sort, page.descending),
        (SortField::EstimatedLoad, true)
    );
    let (_, page) = searched("/catalog/rows?sort=passwordHash,desc").await;
    assert_eq!((page.sort, page.descending), (SortField::Name, true));
}

#[tokio::test]
async fn blank_filters_are_not_applied_and_the_others_are_trimmed() {
    let (filter, _) = searched("/catalog?admArea=&district=+++&q=&status=+&distanceFrom=").await;
    assert_eq!(filter, CatalogFilter::default());

    let (filter, _) = searched(
        "/catalog?admArea=++Area+A+&district=District+A&q=++library++&transportType=TRAM\
         &distanceFrom=100&distanceTo=500&loadFrom=10.5&loadTo=99.5&status=active",
    )
    .await;
    assert_eq!(
        filter,
        CatalogFilter {
            adm_area: Some("Area A".to_owned()),
            district: Some("District A".to_owned()),
            query: Some("library".to_owned()),
            transport_type: Some(TransportType::Tram),
            distance_from: Some(100),
            distance_to: Some(500),
            load_from: Some(10.5),
            load_to: Some(99.5),
            status: Some("active".to_owned()),
        }
    );
}

#[tokio::test]
async fn unreadable_filters_are_a_bad_request() {
    let mut browser = Browser::open().await;
    for path in [
        "/catalog?distanceFrom=near",
        "/catalog/rows?transportType=tram",
        "/catalog?page=1.5",
    ] {
        assert_eq!(
            browser.get(path).await.status,
            StatusCode::BAD_REQUEST,
            "{path}"
        );
    }
}

#[tokio::test]
async fn the_table_fragment_pushes_the_catalog_address_with_the_filters() {
    let mut browser = Browser::open().await;
    let shown = browser
        .get(
            "/catalog/rows?admArea=%D0%A6%D0%B5%D0%BD%D1%82%D1%80%D0%B0%D0%BB%D1%8C%D0%BD%D1%8B%D0%B9\
             &q=&size=50&sort=name,asc&status=ACTIVE",
        )
        .await;
    shown.assert_shows(&[]);
    assert!(!shown.body.contains("<html"));

    let pushed = shown.header("hx-push-url");
    assert!(pushed.starts_with("/catalog?"), "{pushed}");
    assert!(pushed.contains("size=50") && pushed.contains("status=ACTIVE"));
    assert!(!pushed.contains("q=") && pushed.is_ascii());
    let decoded = percent_encoding::percent_decode_str(pushed)
        .decode_utf8()
        .unwrap();
    assert!(
        decoded.contains(&format!("admArea={ADM_AREA}")),
        "{decoded}"
    );
}

#[tokio::test]
async fn page_links_keep_the_filters() {
    let (mut browser, _, _) = site(catalog_of(45), FakeStats::default()).await;

    let first = browser.get("/catalog?admArea=Area+A").await;
    first.assert_shows(&[
        "Найдено точек: <strong>45</strong>",
        "href=\"/catalog?admArea=Area%20A&#38;page=1\"",
        "hx-get=\"/catalog/rows?admArea=Area%20A&#38;page=1\"",
        "Вперёд",
    ]);
    assert!(!first.body.contains("Назад"));

    let last = browser.get("/catalog?page=2").await;
    last.assert_shows(&["href=\"/catalog?page=1\"", "Назад", "<span>3</span> из"]);
    assert!(!last.body.contains("Вперёд"));
}

#[tokio::test]
async fn an_empty_result_is_explained() {
    let (mut browser, _, _) = site(FakeAccessPoints::default(), FakeStats::default()).await;
    let shown = browser.get("/catalog").await;
    shown.assert_shows(&["По этим условиям точек не нашлось"]);
    assert!(!shown.body.contains("class=\"pagination\""));
}

#[tokio::test]
async fn districts_are_listed_only_for_a_chosen_area() {
    let stats = FakeStats {
        districts: vec![("District A", 3)],
        ..FakeStats::default()
    };
    let (mut browser, _, stats) = site(FakeAccessPoints::default(), stats).await;

    let none = browser.get("/catalog/districts?admArea=+").await;
    none.assert_shows(&["Все районы"]);
    assert!(!none.body.contains("District A"));
    assert!(stats.calls().is_empty());

    let some = browser.get("/catalog/districts?admArea=Area+A").await;
    some.assert_shows(&["<option value=\"District A\">District A (3)</option>"]);
    assert_eq!(stats.calls(), ["by_district Area A"]);
}

#[tokio::test]
async fn values_from_the_request_and_the_data_are_escaped() {
    let catalog = FakeAccessPoints {
        listed: vec![point(1, "<img src=x onerror=alert(1)>")],
        ..FakeAccessPoints::default()
    };
    let (mut browser, _, _) = site(catalog, FakeStats::default()).await;
    let shown = browser
        .get("/catalog?q=%22%3E%3Cscript%3Ealert(1)%3C/script%3E&status=%22%3E%3Cscript%3Ealert(2)%3C/script%3E")
        .await;

    shown.assert_shows(&[
        "&#60;script&#62;alert(1)&#60;/script&#62;",
        "&#60;script&#62;alert(2)&#60;/script&#62;",
        "&#60;img src=x onerror=alert(1)&#62;",
    ]);
    for raw in ["<script>alert", "<img src=x onerror=alert(1)>"] {
        assert!(!shown.body.contains(raw), "{raw}");
    }
}

#[tokio::test]
async fn styles_scripts_and_libraries_come_from_the_application() {
    let mut browser = Browser::open().await;
    let home = browser.get("/").await;
    let mut addresses: Vec<String> = home
        .body
        .split(['"'])
        .filter(|part| {
            ["/css/", "/js/", "/webjars/"]
                .iter()
                .any(|prefix| part.starts_with(prefix))
        })
        .map(str::to_owned)
        .collect();
    addresses.push("/webjars/leaflet/1.9.4/images/marker-icon.png".to_owned());
    assert_eq!(addresses.len(), 15, "{addresses:?}");

    for address in addresses {
        let shown = browser.get(&address).await;
        assert_eq!(shown.status, StatusCode::OK, "{address}");
        assert!(!shown.bytes.is_empty(), "{address}");
        let content_type = shown.header("content-type");
        assert!(
            content_type.starts_with("text/") || content_type == "image/png",
            "{address}: {content_type}"
        );
    }
    for path in ["/css/missing.css", "/js/../../server/Cargo.toml"] {
        assert_eq!(
            browser.get(path).await.status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
}
