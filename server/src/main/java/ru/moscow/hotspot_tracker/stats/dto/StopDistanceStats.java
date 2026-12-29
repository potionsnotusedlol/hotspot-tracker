package ru.moscow.hotspot_tracker.stats.dto;

import java.util.List;

/**
 * Points grouped by the distance to the nearest stop (FR-STAT-02, FR-STAT-03).
 *
 * @param anyType the five buckets for the nearest stop of any type
 * @param byTransportType a series per type that has stops, in the order of {@code TransportType}
 */
public record StopDistanceStats(List<StopDistanceBucket> anyType, List<TransportTypeStopDistances> byTransportType) {}
