//! The stand-ins for the catalog, statistics and load services.

use hotspot_server::auth::jwt::Principal;
use hotspot_server::domain::{AccessPointStatus, TransportType};
use hotspot_server::services::catalog::{AccessPointService, CatalogFilter, GeoPoint, PageRequest};
use hotspot_server::services::load::{LoadService, ModelParamValues};
use hotspot_server::services::stats::StatsService;
use hotspot_server::services::stubs::{StubAccessPoints, StubLoad, StubStats};
use hotspot_server::users::Role;
use uuid::Uuid;

async fn ids(viewer: Role, filter: CatalogFilter, size: u32) -> Vec<i64> {
    let page = PageRequest {
        size,
        ..PageRequest::default()
    };
    let found = StubAccessPoints
        .search(viewer, &filter, &[], &page)
        .await
        .unwrap();
    found.content.iter().map(|point| point.id).collect()
}

#[tokio::test]
async fn the_list_hides_inactive_points_and_extended_info_from_a_guest() {
    let page = StubAccessPoints
        .search(
            Role::Guest,
            &CatalogFilter::default(),
            &[],
            &PageRequest::default(),
        )
        .await
        .unwrap();
    assert_eq!(page.total_elements, Some(3));
    assert_eq!(page.total_pages, Some(1));
    assert!(page.content.iter().all(|point| point.extended.is_none()));
    let json = serde_json::to_value(&page.content[0]).unwrap();
    assert!(json.get("peakLoad").is_none() && json.get("nearestStop").is_none());
    assert_eq!(
        ids(Role::Guest, CatalogFilter::default(), 20).await,
        [1, 2, 3]
    );
}

#[tokio::test]
async fn the_list_filters_and_pages() {
    let filter = CatalogFilter {
        query: Some("твер".into()),
        adm_area_id: Some(1),
        district_id: Some(1),
        transport_type: Some(TransportType::Metro),
        distance_to: Some(200),
        load_from: Some(50.0),
        load_to: Some(80.0),
        ..CatalogFilter::default()
    };
    assert_eq!(ids(Role::User, filter, 1).await, [1]);
    let inactive = CatalogFilter {
        status: Some(AccessPointStatus::Inactive),
        ..CatalogFilter::default()
    };
    assert_eq!(ids(Role::User, inactive, 20).await, [4]);
}

#[tokio::test]
async fn a_guest_may_not_filter_by_extended_info() {
    let filter = CatalogFilter {
        distance_to: Some(200),
        ..CatalogFilter::default()
    };
    let error = StubAccessPoints
        .map_points(Role::Guest, &filter, 10)
        .await
        .unwrap_err();
    assert_eq!(error.status, 401);
}

#[tokio::test]
async fn the_card_and_the_map_follow_the_role() {
    let card = |viewer, id| async move { StubAccessPoints.get(viewer, id).await };
    assert!(
        card(Role::Guest, 1)
            .await
            .unwrap()
            .load_calculated_at
            .is_none()
    );
    assert!(
        card(Role::User, 1)
            .await
            .unwrap()
            .load_calculated_at
            .is_some()
    );
    assert!(
        card(Role::User, 4)
            .await
            .unwrap()
            .load_calculated_at
            .is_none()
    );
    assert_eq!(card(Role::User, 99).await.unwrap_err().status, 404);

    let all = CatalogFilter::default();
    let guest = StubAccessPoints
        .map_points(Role::Guest, &all, 10)
        .await
        .unwrap();
    assert!(guest.iter().all(|point| point.peak_load.is_none()));
    let limited = StubAccessPoints
        .map_points(Role::User, &all, 2)
        .await
        .unwrap();
    assert_eq!(limited.len(), 2);
}

#[tokio::test]
async fn a_user_finds_points_and_stops_around() {
    let center = GeoPoint {
        lat: 55.7652,
        lon: 37.6037,
    };
    let found = StubAccessPoints
        .nearby(Role::User, center, 500, 10)
        .await
        .unwrap();
    assert_eq!(
        found.iter().map(|f| f.access_point.id).collect::<Vec<_>>(),
        [1]
    );
    let stops = |types: Vec<TransportType>| async move {
        StubAccessPoints
            .nearest_stops(Role::User, 1, &types, 500, 3)
            .await
            .unwrap()
    };
    assert_eq!(stops(Vec::new()).await.len(), 1);
    assert!(stops(vec![TransportType::Bus]).await.is_empty());
    let by_name = StubAccessPoints.find_stops(Role::User, "арбат", 5).await;
    assert_eq!(by_name.unwrap().len(), 1);
    assert_eq!(StubAccessPoints.areas().await.unwrap().len(), 2);
    let guest = StubAccessPoints.find_stops(Role::Guest, "арбат", 5).await;
    assert_eq!(guest.unwrap_err().status, 401);
}

#[tokio::test]
async fn districts_add_up_to_their_area_and_a_guest_sees_no_load() {
    let central = StubStats.by_district(Role::Guest, Some(1)).await.unwrap();
    assert!(central.iter().all(|row| row.avg_peak_load.is_none()));
    let devices: i64 = central.iter().map(|row| row.access_point_count).sum();
    assert_eq!(
        devices,
        StubStats.by_adm_area().await.unwrap()[1].access_point_count
    );
    assert_eq!(
        StubStats.by_district(Role::User, None).await.unwrap().len(),
        3
    );

    let stats = StubStats.by_stop_distance(Role::User).await.unwrap();
    assert_eq!(stats.any_type.len(), 5);
    assert!(
        stats
            .by_transport_type
            .iter()
            .all(|series| series.buckets.len() == 5)
    );
    let guest = StubStats.by_stop_distance(Role::Guest).await;
    assert_eq!(guest.unwrap_err().status, 401);
}

#[tokio::test]
async fn the_load_profile_has_both_day_types_and_its_peak_matches_the_catalog() {
    let load = StubLoad::default();
    let profile = load.profile(Role::User, 1).await.unwrap();
    let weekday = profile.weekday.unwrap();
    assert_eq!((weekday.len(), profile.weekend.unwrap().len()), (24, 24));
    let peak = weekday.iter().map(|hour| hour.load).fold(0.0, f64::max);
    assert!((peak - 72.0).abs() < f64::EPSILON);
    assert!(load.profile(Role::User, 4).await.unwrap().weekday.is_none());
    assert_eq!(load.profile(Role::Guest, 1).await.unwrap_err().status, 401);
}

#[tokio::test]
async fn only_an_administrator_reads_and_changes_the_parameters() {
    let load = StubLoad::default();
    let admin = Principal {
        id: Uuid::new_v4(),
        email: "admin@example.com".into(),
        role: Role::Admin,
        token_version: 0,
    };
    let before = load.params(Role::Admin).await.unwrap();
    let same = load
        .update_params(&admin, &before.version, before.values.clone())
        .await
        .unwrap();
    assert_eq!(same, before);
    let changed = ModelParamValues {
        house_radius: 300,
        ..before.values
    };
    let after = load
        .update_params(&admin, &before.version, changed)
        .await
        .unwrap();
    assert_eq!(after.version, "2");
    assert_eq!(after.updated_by.as_deref(), Some("admin@example.com"));
    load.recalculate().await.unwrap();
    assert_eq!(load.params(Role::Analyst).await.unwrap_err().status, 403);
}
