package ru.moscow.hotspot_tracker.stats.dto;

/** Points with a stop between {@code fromM} and {@code toM} meters, {@code toM} is {@code null} in the last one. */
public record StopDistanceBucket(int fromM, Integer toM, int locationCount, int accessPointCount) {}
