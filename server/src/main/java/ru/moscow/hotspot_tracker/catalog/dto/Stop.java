package ru.moscow.hotspot_tracker.catalog.dto;

import java.util.List;
import ru.moscow.hotspot_tracker.domain.TransportType;

/** A stop or a station found by name. */
public record Stop(long id, String name, List<TransportType> types, GeoPoint location, String line) {}
