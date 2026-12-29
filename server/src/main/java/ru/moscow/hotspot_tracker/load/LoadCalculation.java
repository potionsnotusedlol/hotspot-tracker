package ru.moscow.hotspot_tracker.load;

import java.util.List;
import java.util.Map;
import ru.moscow.hotspot_tracker.load.dto.HourLoad;
import ru.moscow.hotspot_tracker.load.dto.LoadThresholds;

/**
 * Result of one calculation of the load model. When it was made is known to the caller.
 *
 * @param profiles load by the id of the location, {@code INACTIVE} locations are absent
 * @param thresholds boundaries of the levels, the same for every location
 * @param modelVersion version of the parameters the values were calculated with
 * @param skippedHouses houses with no location within {@code houseRadius}
 * @param skippedStops stops with no location within {@code stopRadius}
 * @param estimatedHouses houses without a population, the median of the known ones was taken for them
 */
public record LoadCalculation(
        Map<Long, Profile> profiles,
        LoadThresholds thresholds,
        String modelVersion,
        int skippedHouses,
        int skippedStops,
        int estimatedHouses) {

    /** 24 hours of each day type in ascending order. */
    public record Profile(List<HourLoad> weekday, List<HourLoad> weekend) {}
}
