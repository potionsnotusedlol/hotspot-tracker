package ru.moscow.hotspot_tracker.load;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.load.dto.DayShares;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;

/** Bounds of the parameters of the load model, those of {@code model-params} in the REST contract. */
public final class ModelParamRules {

    private static final int HOURS = 24;
    private static final int MIN_RADIUS = 10;
    private static final int MAX_RADIUS = 1000;
    private static final int MAX_DAILY_FLOW = 100_000;

    private ModelParamRules() {}

    /**
     * Checks the values.
     *
     * @return what is wrong, by the name of the field in the contract; empty if the values can be used
     */
    public static Map<String, String> violations(ModelParamValues values) {
        Map<String, String> violations = new LinkedHashMap<>();
        between(violations, "houseRadius", values.houseRadius(), MIN_RADIUS, MAX_RADIUS);
        between(violations, "stopRadius", values.stopRadius(), MIN_RADIUS, MAX_RADIUS);
        between(
                violations,
                "minDistance",
                values.minDistance(),
                1,
                Math.min(values.houseRadius(), values.stopRadius()));
        shares(violations, "residentShare", values.residentShare());
        shares(violations, "transitShare", values.transitShare());
        for (TransportType type : TransportType.values()) {
            Integer flow =
                    values.dailyFlow() == null ? null : values.dailyFlow().get(type);
            if (flow == null) {
                violations.put("dailyFlow." + type, "is required");
            } else {
                between(violations, "dailyFlow." + type, flow, 0, MAX_DAILY_FLOW);
            }
        }
        double low = values.lowQuantile();
        double medium = values.mediumQuantile();
        // Written as negations so that NaN is refused too
        if (!(low > 0 && low < 1)) {
            violations.put("lowQuantile", "must be above 0 and below 1");
        }
        if (!(medium > low && medium < 1)) {
            violations.put("mediumQuantile", "must be above lowQuantile and below 1");
        }
        return violations;
    }

    private static void between(Map<String, String> violations, String field, int value, int min, int max) {
        if (value < min || value > max) {
            violations.put(field, "must be between " + min + " and " + max);
        }
    }

    private static void shares(Map<String, String> violations, String field, DayShares shares) {
        if (shares == null) {
            violations.put(field, "is required");
            return;
        }
        day(violations, field + ".weekday", shares.weekday());
        day(violations, field + ".weekend", shares.weekend());
    }

    private static void day(Map<String, String> violations, String field, List<Double> shares) {
        boolean usable = shares != null
                && shares.size() == HOURS
                && shares.stream().allMatch(share -> share != null && share >= 0 && share <= 1);
        if (!usable) {
            violations.put(field, "must be 24 numbers from 0 to 1");
        }
    }
}
