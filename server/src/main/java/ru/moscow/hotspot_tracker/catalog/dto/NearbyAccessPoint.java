package ru.moscow.hotspot_tracker.catalog.dto;

/** An access point found around a coordinate (FR-CAT-05). */
public record NearbyAccessPoint(int distanceM, AccessPointSummary accessPoint) {}
