package ru.moscow.hotspot_tracker.load;

import java.math.BigDecimal;
import java.math.RoundingMode;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.stream.DoubleStream;
import java.util.stream.IntStream;
import ru.moscow.hotspot_tracker.domain.AccessPointStatus;
import ru.moscow.hotspot_tracker.domain.LoadLevel;
import ru.moscow.hotspot_tracker.load.dto.DayShares;
import ru.moscow.hotspot_tracker.load.dto.HourLoad;
import ru.moscow.hotspot_tracker.load.dto.LoadThresholds;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;

/**
 * The load model (FR-LOAD-01 to FR-LOAD-03): spreads the residents of houses and the passengers of stops
 * between the locations nearby and gives the result in people per physical access point by hour. A pure
 * function of its input, so a scenario with other parameters (FR-LOAD-05) is the same call whose result is
 * not stored.
 *
 * <p>A house or a stop is shared by the locations within its radius, the radius included, in inverse
 * proportion to the distance, which counts as not less than {@code minDistance}. The shares of one source
 * add up to one. {@code INACTIVE} locations get nothing. A location with several devices attracts no more
 * people than a location with one, its devices only share them.
 *
 * <p>Loads are rounded to one decimal place. The thresholds are the quantiles of the rounded loads of both
 * day types of all {@code ACTIVE} locations, with linear interpolation, rounded to two decimal places.
 * {@code UNKNOWN} locations get loads and levels but do not move the thresholds. Without any {@code ACTIVE}
 * location both thresholds are zero.
 */
public final class LoadCalculator {

    private static final int HOURS = 24;
    private static final double MEDIAN = 0.5;

    private LoadCalculator() {}

    /**
     * Calculates the loads of all locations.
     *
     * @throws IllegalArgumentException if the input contradicts itself or a parameter is out of bounds
     */
    public static LoadCalculation calculate(LoadInput input) {
        ModelParamValues params = input.params();
        Map<String, String> violations = ModelParamRules.violations(params);
        if (!violations.isEmpty()) {
            throw new IllegalArgumentException("Unusable model parameters: " + violations);
        }
        Map<Long, Place> places = places(input.locations());

        double median = medianPopulation(input.houses());
        int skippedHouses = 0;
        int estimatedHouses = 0;
        for (LoadInput.House house : input.houses()) {
            if (house.population() == null) {
                estimatedHouses++;
            }
            double people = house.population() == null ? median : house.population();
            List<Share> shares = shares(house.distances(), params.houseRadius(), params.minDistance(), places);
            if (shares.isEmpty()) {
                skippedHouses++;
            }
            spread(people, params.residentShare(), shares);
        }

        int skippedStops = 0;
        for (LoadInput.Stop stop : input.stops()) {
            if (stop.units() < 0) {
                throw new IllegalArgumentException("A stop cannot have " + stop.units() + " routes or exits");
            }
            double flow = (double) params.dailyFlow().get(stop.type()) * stop.units();
            List<Share> shares = shares(stop.distances(), params.stopRadius(), params.minDistance(), places);
            if (shares.isEmpty()) {
                skippedStops++;
            }
            spread(flow, params.transitShare(), shares);
        }

        places.values().forEach(Place::perDevice);
        LoadThresholds thresholds = thresholds(places, params);
        Map<Long, LoadCalculation.Profile> profiles = new LinkedHashMap<>();
        places.forEach((id, place) -> {
            if (place.location.status() != AccessPointStatus.INACTIVE) {
                profiles.put(
                        id,
                        new LoadCalculation.Profile(
                                hours(place.weekday, thresholds), hours(place.weekend, thresholds)));
            }
        });
        return new LoadCalculation(profiles, thresholds, input.version(), skippedHouses, skippedStops, estimatedHouses);
    }

    private static Map<Long, Place> places(List<LoadInput.Location> locations) {
        Map<Long, Place> places = new LinkedHashMap<>();
        for (LoadInput.Location location : locations) {
            if (location.accessPointCount() < 1) {
                throw new IllegalArgumentException("Location " + location.id() + " has no access points");
            }
            if (places.put(location.id(), new Place(location)) != null) {
                throw new IllegalArgumentException("Location " + location.id() + " is listed twice");
            }
        }
        return places;
    }

    // Zero if no house has a known population: there is nothing to take the median of
    private static double medianPopulation(List<LoadInput.House> houses) {
        double[] known = houses.stream()
                .map(LoadInput.House::population)
                .filter(Objects::nonNull)
                .mapToDouble(Integer::doubleValue)
                .sorted()
                .toArray();
        if (known.length > 0 && known[0] < 0) {
            throw new IllegalArgumentException("A house cannot have a negative population");
        }
        return known.length == 0 ? 0 : quantile(known, MEDIAN);
    }

    private static List<Share> shares(
            Map<Long, Double> distances, int radius, int minDistance, Map<Long, Place> places) {
        List<Share> near = new ArrayList<>();
        double total = 0;
        for (Map.Entry<Long, Double> entry : distances.entrySet()) {
            Place place = places.get(entry.getKey());
            double distance = entry.getValue();
            if (place == null) {
                throw new IllegalArgumentException("Location " + entry.getKey() + " is not listed");
            }
            if (Double.isNaN(distance) || distance < 0) {
                throw new IllegalArgumentException("A distance cannot be " + distance);
            }
            if (place.location.status() != AccessPointStatus.INACTIVE && distance <= radius) {
                double pull = 1 / Math.max(distance, minDistance);
                near.add(new Share(place, pull));
                total += pull;
            }
        }
        double sum = total;
        return near.stream()
                .map(share -> new Share(share.place(), share.weight() / sum))
                .toList();
    }

    private static void spread(double people, DayShares byHour, List<Share> shares) {
        for (Share share : shares) {
            for (int hour = 0; hour < HOURS; hour++) {
                share.place().weekday[hour] += people * byHour.weekday().get(hour) * share.weight();
                share.place().weekend[hour] += people * byHour.weekend().get(hour) * share.weight();
            }
        }
    }

    private static LoadThresholds thresholds(Map<Long, Place> places, ModelParamValues params) {
        double[] values = places.values().stream()
                .filter(place -> place.location.status() == AccessPointStatus.ACTIVE)
                .flatMapToDouble(
                        place -> DoubleStream.concat(Arrays.stream(place.weekday), Arrays.stream(place.weekend)))
                .sorted()
                .toArray();
        if (values.length == 0) {
            return new LoadThresholds(0, 0);
        }
        return new LoadThresholds(
                round(quantile(values, params.lowQuantile()), 2), round(quantile(values, params.mediumQuantile()), 2));
    }

    // Linear interpolation between the two nearest values, as percentile_cont of PostgreSQL does
    private static double quantile(double[] sorted, double share) {
        double position = share * (sorted.length - 1);
        int below = (int) position;
        int above = Math.min(below + 1, sorted.length - 1);
        return sorted[below] + (position - below) * (sorted[above] - sorted[below]);
    }

    private static List<HourLoad> hours(double[] loads, LoadThresholds thresholds) {
        return IntStream.range(0, HOURS)
                .mapToObj(hour -> new HourLoad(hour, loads[hour], level(loads[hour], thresholds)))
                .toList();
    }

    private static LoadLevel level(double load, LoadThresholds thresholds) {
        if (load <= thresholds.lowMax()) {
            return LoadLevel.LOW;
        }
        return load <= thresholds.mediumMax() ? LoadLevel.MEDIUM : LoadLevel.HIGH;
    }

    private static double round(double value, int places) {
        return BigDecimal.valueOf(value).setScale(places, RoundingMode.HALF_UP).doubleValue();
    }

    private record Share(Place place, double weight) {}

    private static final class Place {

        private final LoadInput.Location location;
        private final double[] weekday = new double[HOURS];
        private final double[] weekend = new double[HOURS];

        private Place(LoadInput.Location location) {
            this.location = location;
        }

        private void perDevice() {
            for (int hour = 0; hour < HOURS; hour++) {
                weekday[hour] = round(weekday[hour] / location.accessPointCount(), 1);
                weekend[hour] = round(weekend[hour] / location.accessPointCount(), 1);
            }
        }
    }
}
