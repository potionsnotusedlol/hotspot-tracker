package ru.moscow.hotspot_tracker.load.dto;

/** Upper bounds of the low and the medium level, the same for every point. */
public record LoadThresholds(double lowMax, double mediumMax) {}
