package ru.moscow.hotspot_tracker.load;

import static org.assertj.core.api.Assertions.assertThat;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;
import java.util.stream.Stream;
import org.junit.jupiter.api.Test;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.load.dto.DayShares;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;

class ModelParamRulesTest {

    private static final List<Double> HALF = Collections.nCopies(24, 0.5);
    private static final DayShares SHARES = new DayShares(HALF, HALF);

    @Test
    void theBoundsThemselvesAreAllowed() {
        ModelParamValues lowest = new ModelParamValues(10, 10, 1, SHARES, SHARES, flows(0), 0.01, 0.02);
        ModelParamValues highest = new ModelParamValues(1000, 1000, 1000, SHARES, SHARES, flows(100_000), 0.98, 0.99);

        assertThat(ModelParamRules.violations(lowest)).isEmpty();
        assertThat(ModelParamRules.violations(highest)).isEmpty();
    }

    @Test
    void namesEveryFieldOutOfBounds() {
        ModelParamValues values = new ModelParamValues(9, 1001, 10, null, null, null, 0, 1);

        assertThat(ModelParamRules.violations(values))
                .containsOnlyKeys(
                        "houseRadius",
                        "stopRadius",
                        "minDistance",
                        "residentShare",
                        "transitShare",
                        "dailyFlow.BUS",
                        "dailyFlow.TRAM",
                        "dailyFlow.ELECTRIC_BUS",
                        "dailyFlow.MCC",
                        "dailyFlow.MCD",
                        "dailyFlow.METRO",
                        "lowQuantile",
                        "mediumQuantile");
    }

    @Test
    void theMinimumDistanceIsNotAboveTheSmallerRadius() {
        ModelParamValues values = new ModelParamValues(300, 100, 101, SHARES, SHARES, flows(1), 0.33, 0.66);

        assertThat(ModelParamRules.violations(values))
                .containsExactly(Map.entry("minDistance", "must be between 1 and 100"));
    }

    @Test
    void aDayIsTwentyFourNumbersFromZeroToOne() {
        List<Double> withGap = Arrays.asList(new Double[24]);
        DayShares shortAndAbove = new DayShares(Collections.nCopies(23, 0.5), Collections.nCopies(24, 1.5));
        DayShares absentAndGap = new DayShares(null, withGap);
        ModelParamValues values = new ModelParamValues(300, 300, 10, shortAndAbove, absentAndGap, flows(1), 0.33, 0.66);

        assertThat(ModelParamRules.violations(values))
                .containsOnlyKeys(
                        "residentShare.weekday",
                        "residentShare.weekend",
                        "transitShare.weekday",
                        "transitShare.weekend");
    }

    @Test
    void theQuantilesGoUp() {
        ModelParamValues equal = new ModelParamValues(300, 300, 10, SHARES, SHARES, flows(1), 0.5, 0.5);
        ModelParamValues notNumbers =
                new ModelParamValues(300, 300, 10, SHARES, SHARES, flows(1), Double.NaN, Double.NaN);

        assertThat(ModelParamRules.violations(equal)).containsOnlyKeys("mediumQuantile");
        assertThat(ModelParamRules.violations(notNumbers)).containsOnlyKeys("lowQuantile", "mediumQuantile");
    }

    private static Map<TransportType, Integer> flows(int flow) {
        return Stream.of(TransportType.values()).collect(Collectors.toMap(type -> type, type -> flow));
    }
}
