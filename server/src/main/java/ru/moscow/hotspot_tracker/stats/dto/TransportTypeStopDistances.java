package ru.moscow.hotspot_tracker.stats.dto;

import java.util.List;
import ru.moscow.hotspot_tracker.domain.TransportType;

/** The five buckets by the distance to the nearest stop of one transport type. */
public record TransportTypeStopDistances(TransportType transportType, List<StopDistanceBucket> buckets) {}
