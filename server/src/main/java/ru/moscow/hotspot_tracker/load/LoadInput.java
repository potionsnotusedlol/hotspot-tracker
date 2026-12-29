package ru.moscow.hotspot_tracker.load;

import java.util.List;
import java.util.Map;
import ru.moscow.hotspot_tracker.domain.AccessPointStatus;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;

/**
 * Everything one calculation of the load model reads (FR-LOAD-02). Distances are straight-line meters to
 * locations, keyed by the id of the location. A location that is not a key is farther than the radius.
 *
 * @param locations every location a distance refers to, each id once
 * @param houses all houses, also those without a known population
 * @param stops public transport stops and stations
 * @param params values of the model
 * @param version version of those values, returned with the result
 */
public record LoadInput(
        List<Location> locations, List<House> houses, List<Stop> stops, ModelParamValues params, String version) {

    /**
     * A location with one or more physical access points.
     *
     * @param accessPointCount number of devices, at least 1
     */
    public record Location(long id, int accessPointCount, AccessPointStatus status) {}

    /**
     * A residential house.
     *
     * @param population residents, {@code null} if the data has none
     */
    public record House(Integer population, Map<Long, Double> distances) {}

    /**
     * A stop or a station.
     *
     * @param units routes of a bus, tram or electric bus stop, exits of a metro, MCD or MCC station
     */
    public record Stop(TransportType type, int units, Map<Long, Double> distances) {}
}
