package ru.moscow.hotspot_tracker.load;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.assertj.core.api.Assertions.within;

import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;
import java.util.stream.IntStream;
import java.util.stream.LongStream;
import org.junit.jupiter.api.Test;
import ru.moscow.hotspot_tracker.domain.AccessPointStatus;
import ru.moscow.hotspot_tracker.domain.LoadLevel;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.load.dto.DayShares;
import ru.moscow.hotspot_tracker.load.dto.HourLoad;
import ru.moscow.hotspot_tracker.load.dto.LoadThresholds;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;

class LoadCalculatorTest {

    private static final DayShares TENTH = flat(0.1);

    @Test
    void sharesAHouseInInverseProportionToTheDistance() {
        LoadCalculation result =
                calculate(List.of(active(1), active(2)), List.of(house(100, Map.of(1L, 100.0, 2L, 200.0))), List.of());

        assertThat(load(result, 1)).isEqualTo(6.7);
        assertThat(load(result, 2)).isEqualTo(3.3);
        assertThat(result.modelVersion()).isEqualTo("7");
        assertThat(result.skippedHouses()).isZero();
    }

    @Test
    void theDevicesOfALocationShareItsPeople() {
        LoadCalculation result = calculate(
                List.of(new LoadInput.Location(1, 2, AccessPointStatus.ACTIVE), active(2)),
                List.of(house(100, Map.of(1L, 100.0, 2L, 200.0))),
                List.of());

        assertThat(load(result, 1)).isEqualTo(3.3);
        assertThat(load(result, 2)).isEqualTo(3.3);
    }

    @Test
    void aDistanceBelowTheMinimumCountsAsTheMinimum() {
        LoadCalculation result =
                calculate(List.of(active(1), active(2)), List.of(house(100, Map.of(1L, 0.0, 2L, 10.0))), List.of());

        assertThat(load(result, 1)).isEqualTo(5.0);
        assertThat(load(result, 2)).isEqualTo(5.0);
    }

    @Test
    void theRadiusIsIncluded() {
        LoadCalculation result = calculate(
                List.of(active(1), active(2)),
                List.of(house(100, Map.of(1L, 300.0)), house(100, Map.of(2L, 300.1))),
                List.of());

        assertThat(load(result, 1)).isEqualTo(10.0);
        assertThat(load(result, 2)).isZero();
        assertThat(result.skippedHouses()).isEqualTo(1);
    }

    @Test
    void countsSourcesWithoutALocationNearby() {
        LoadCalculation result = calculate(
                List.of(active(1)),
                List.of(house(100, Map.of())),
                List.of(new LoadInput.Stop(TransportType.METRO, 4, Map.of(1L, 900.0))));

        assertThat(load(result, 1)).isZero();
        assertThat(result.skippedHouses()).isEqualTo(1);
        assertThat(result.skippedStops()).isEqualTo(1);
    }

    @Test
    void takesTheDailyFlowOfAStopForEveryRouteOrExit() {
        LoadCalculation result = calculate(
                List.of(active(1), active(2)),
                List.of(),
                List.of(
                        new LoadInput.Stop(TransportType.METRO, 4, Map.of(1L, 50.0)),
                        new LoadInput.Stop(TransportType.BUS, 3, Map.of(2L, 50.0))));

        assertThat(load(result, 1)).isEqualTo(2000.0);
        assertThat(load(result, 2)).isEqualTo(90.0);
    }

    @Test
    void givesAHouseWithoutPopulationTheMedianOfTheKnownOnes() {
        LoadCalculation result = calculate(
                List.of(active(1), active(2)),
                List.of(
                        house(100, Map.of(1L, 20.0)),
                        house(200, Map.of(1L, 20.0)),
                        house(600, Map.of(1L, 20.0)),
                        house(null, Map.of(2L, 20.0))),
                List.of());

        assertThat(load(result, 2)).isEqualTo(20.0);
        assertThat(result.estimatedHouses()).isEqualTo(1);
    }

    @Test
    void theMedianOfAnEvenNumberOfHousesIsBetweenTheMiddleOnes() {
        LoadCalculation result = calculate(
                List.of(active(1), active(2)),
                List.of(house(100, Map.of(1L, 20.0)), house(200, Map.of(1L, 20.0)), house(null, Map.of(2L, 20.0))),
                List.of());

        assertThat(load(result, 2)).isEqualTo(15.0);
    }

    @Test
    void addsNothingWhenNoHouseHasAKnownPopulation() {
        LoadCalculation result = calculate(List.of(active(1)), List.of(house(null, Map.of(1L, 20.0))), List.of());

        assertThat(load(result, 1)).isZero();
        assertThat(result.estimatedHouses()).isEqualTo(1);
    }

    @Test
    void anInactiveLocationTakesNobody() {
        LoadCalculation result = calculate(
                List.of(new LoadInput.Location(1, 1, AccessPointStatus.INACTIVE), active(2)),
                List.of(house(100, Map.of(1L, 50.0, 2L, 200.0))),
                List.of());

        assertThat(load(result, 2)).isEqualTo(10.0);
        assertThat(result.profiles()).containsOnlyKeys(2L);
    }

    @Test
    void anUnknownLocationHasALoadButDoesNotMoveTheThresholds() {
        LoadInput.House near = house(100, Map.of(1L, 20.0));
        LoadCalculation without = calculate(List.of(active(1)), List.of(near), List.of());
        LoadCalculation with = calculate(
                List.of(active(1), new LoadInput.Location(2, 1, AccessPointStatus.UNKNOWN)),
                List.of(near, house(100_000, Map.of(2L, 20.0))),
                List.of());

        assertThat(with.thresholds()).isEqualTo(without.thresholds());
        assertThat(with.profiles().get(2L).weekday().getFirst()).isEqualTo(new HourLoad(0, 10_000.0, LoadLevel.HIGH));
    }

    @Test
    void theSharesOfASourceAddUpToOne() {
        List<Long> ids = LongStream.rangeClosed(1, 7).boxed().toList();
        List<LoadInput.Location> locations =
                ids.stream().map(LoadCalculatorTest::active).toList();
        Map<Long, Double> distances = ids.stream().collect(Collectors.toMap(id -> id, id -> 37.0 * id));

        LoadCalculation result = calculate(locations, List.of(house(1_000_000, distances)), List.of());

        double total = ids.stream().mapToDouble(id -> load(result, id)).sum();
        assertThat(total).isCloseTo(100_000.0, within(0.5));
    }

    @Test
    void thresholdsAreQuantilesOfAllHoursOfBothDayTypes() {
        // 100 residents, so the load of an hour equals the number of the hour
        DayShares growing = growing();

        LoadCalculation result = LoadCalculator.calculate(
                input(List.of(active(1)), List.of(house(100, Map.of(1L, 20.0))), List.of(), params(growing, TENTH)));

        assertThat(result.thresholds()).isEqualTo(new LoadThresholds(7.51, 15.02));
        List<HourLoad> weekday = result.profiles().get(1L).weekday();
        assertThat(weekday)
                .extracting(HourLoad::hour)
                .containsExactlyElementsOf(IntStream.range(0, 24).boxed().toList());
        assertThat(weekday.get(7).level()).isEqualTo(LoadLevel.LOW);
        assertThat(weekday.get(8).level()).isEqualTo(LoadLevel.MEDIUM);
        assertThat(weekday.get(15).level()).isEqualTo(LoadLevel.MEDIUM);
        assertThat(weekday.get(16).level()).isEqualTo(LoadLevel.HIGH);
    }

    @Test
    void weekdaysAndWeekendsHaveTheirOwnShares() {
        ModelParamValues params = params(new DayShares(share(0.1), share(0.2)), TENTH);

        LoadCalculation result = LoadCalculator.calculate(
                input(List.of(active(1)), List.of(house(100, Map.of(1L, 20.0))), List.of(), params));

        assertThat(result.profiles().get(1L).weekday().get(12).load()).isEqualTo(10.0);
        assertThat(result.profiles().get(1L).weekend().get(12).load()).isEqualTo(20.0);
    }

    @Test
    void withoutActiveLocationsBothThresholdsAreZero() {
        LoadCalculation result = calculate(
                List.of(new LoadInput.Location(1, 1, AccessPointStatus.UNKNOWN)),
                List.of(house(100, Map.of(1L, 20.0))),
                List.of());

        assertThat(result.thresholds()).isEqualTo(new LoadThresholds(0, 0));
        assertThat(result.profiles().get(1L).weekday().getFirst().level()).isEqualTo(LoadLevel.HIGH);
    }

    @Test
    void theSameInputGivesTheSameResult() {
        LoadInput input = input(
                List.of(active(1), active(2)),
                List.of(house(137, Map.of(1L, 71.0, 2L, 113.0)), house(null, Map.of(2L, 9.0))),
                List.of(new LoadInput.Stop(TransportType.TRAM, 5, Map.of(1L, 80.0, 2L, 240.0))),
                params(growing(), TENTH));

        assertThat(LoadCalculator.calculate(input)).isEqualTo(LoadCalculator.calculate(input));
    }

    @Test
    void anEmptyInputGivesAnEmptyResult() {
        LoadCalculation result = calculate(List.of(), List.of(), List.of());

        assertThat(result.profiles()).isEmpty();
        assertThat(result.thresholds()).isEqualTo(new LoadThresholds(0, 0));
    }

    @Test
    void refusesParametersOutOfBounds() {
        LoadInput input = input(
                List.of(), List.of(), List.of(), new ModelParamValues(5, 300, 1, TENTH, TENTH, flows(), 0.33, 0.66));

        assertThatThrownBy(() -> LoadCalculator.calculate(input))
                .isInstanceOf(IllegalArgumentException.class)
                .hasMessageContaining("houseRadius");
    }

    @Test
    void refusesAContradictingInput() {
        assertRefused(List.of(active(1), active(1)), List.of(), List.of(), "listed twice");
        assertRefused(
                List.of(new LoadInput.Location(1, 0, AccessPointStatus.ACTIVE)),
                List.of(),
                List.of(),
                "no access points");
        assertRefused(List.of(active(1)), List.of(house(10, Map.of(2L, 20.0))), List.of(), "not listed");
        assertRefused(List.of(active(1)), List.of(house(10, Map.of(1L, -1.0))), List.of(), "distance");
        assertRefused(List.of(active(1)), List.of(house(10, Map.of(1L, Double.NaN))), List.of(), "distance");
        assertRefused(List.of(active(1)), List.of(house(-10, Map.of(1L, 20.0))), List.of(), "population");
        assertRefused(
                List.of(active(1)),
                List.of(),
                List.of(new LoadInput.Stop(TransportType.BUS, -1, Map.of(1L, 20.0))),
                "routes or exits");
    }

    private static void assertRefused(
            List<LoadInput.Location> locations,
            List<LoadInput.House> houses,
            List<LoadInput.Stop> stops,
            String reason) {
        assertThatThrownBy(() -> calculate(locations, houses, stops))
                .isInstanceOf(IllegalArgumentException.class)
                .hasMessageContaining(reason);
    }

    // Every source gives a tenth of itself in every hour
    private static LoadCalculation calculate(
            List<LoadInput.Location> locations, List<LoadInput.House> houses, List<LoadInput.Stop> stops) {
        return LoadCalculator.calculate(input(locations, houses, stops, params(TENTH, TENTH)));
    }

    private static LoadInput input(
            List<LoadInput.Location> locations,
            List<LoadInput.House> houses,
            List<LoadInput.Stop> stops,
            ModelParamValues params) {
        return new LoadInput(locations, houses, stops, params, "7");
    }

    private static ModelParamValues params(DayShares residents, DayShares transit) {
        return new ModelParamValues(300, 300, 10, residents, transit, flows(), 0.33, 0.66);
    }

    private static Map<TransportType, Integer> flows() {
        return Map.of(
                TransportType.BUS, 300,
                TransportType.TRAM, 400,
                TransportType.ELECTRIC_BUS, 300,
                TransportType.METRO, 5000,
                TransportType.MCD, 2000,
                TransportType.MCC, 2000);
    }

    private static DayShares flat(double share) {
        return new DayShares(share(share), share(share));
    }

    private static List<Double> share(double share) {
        return Collections.nCopies(24, share);
    }

    private static DayShares growing() {
        List<Double> day = IntStream.range(0, 24).mapToObj(hour -> hour / 100.0).toList();
        return new DayShares(day, day);
    }

    private static LoadInput.Location active(long id) {
        return new LoadInput.Location(id, 1, AccessPointStatus.ACTIVE);
    }

    private static LoadInput.House house(Integer population, Map<Long, Double> distances) {
        return new LoadInput.House(population, distances);
    }

    private static double load(LoadCalculation result, long id) {
        return result.profiles().get(id).weekday().getFirst().load();
    }
}
