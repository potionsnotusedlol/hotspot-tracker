package ru.moscow.hotspot_tracker.catalog.dto;

import ru.moscow.hotspot_tracker.domain.LoadLevel;

/**
 * What only USER and above see. The components are {@code null} when there is nothing to show: no stops in the
 * data, or the load is not calculated.
 *
 * @param peakLoad estimated people per device at the busiest hour of a weekday
 */
public record ExtendedInfo(NearestStop nearestStop, Double peakLoad, LoadLevel loadLevel) {}
