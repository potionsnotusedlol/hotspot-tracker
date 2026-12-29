package ru.moscow.hotspot_tracker.catalog.dto;

import ru.moscow.hotspot_tracker.domain.AccessPointStatus;
import ru.moscow.hotspot_tracker.domain.LoadLevel;

/** A marker of the web map. {@code peakLoad} and {@code loadLevel} are {@code null} for a guest. */
public record MapPoint(
        long id, String name, GeoPoint location, AccessPointStatus status, Double peakLoad, LoadLevel loadLevel) {}
