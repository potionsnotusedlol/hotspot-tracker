package ru.moscow.hotspot_tracker.load.dto;

import ru.moscow.hotspot_tracker.domain.LoadLevel;

/**
 * Estimated load of one hour, Moscow time.
 *
 * @param hour 0 to 23
 * @param load people per physical access point, an estimate of the model and not measured traffic
 */
public record HourLoad(int hour, double load, LoadLevel level) {}
