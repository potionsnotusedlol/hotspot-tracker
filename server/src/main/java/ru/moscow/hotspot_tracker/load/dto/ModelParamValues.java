package ru.moscow.hotspot_tracker.load.dto;

import java.util.Map;
import ru.moscow.hotspot_tracker.domain.TransportType;

/** Parameters of the load model (FR-LOAD-04), meaning and bounds are those of {@code model-params}. */
public record ModelParamValues(
        int houseRadius,
        int stopRadius,
        int minDistance,
        DayShares residentShare,
        DayShares transitShare,
        Map<TransportType, Integer> dailyFlow,
        double lowQuantile,
        double mediumQuantile) {}
