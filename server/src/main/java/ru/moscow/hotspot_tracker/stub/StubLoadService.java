package ru.moscow.hotspot_tracker.stub;

import java.time.Instant;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicReference;
import java.util.stream.Collectors;
import java.util.stream.IntStream;
import java.util.stream.Stream;
import org.springframework.context.annotation.Primary;
import org.springframework.context.annotation.Profile;
import org.springframework.stereotype.Service;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.domain.LoadLevel;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.load.LoadService;
import ru.moscow.hotspot_tracker.load.dto.DayShares;
import ru.moscow.hotspot_tracker.load.dto.HourLoad;
import ru.moscow.hotspot_tracker.load.dto.LoadProfile;
import ru.moscow.hotspot_tracker.load.dto.LoadThresholds;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;
import ru.moscow.hotspot_tracker.load.dto.ModelParams;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Stand-in for the load model while there is no real one. The numbers are made up, nothing is calculated and
 * version conflicts of the parameters are not reported.
 */
@Service
@Primary
@Profile(StubData.PROFILE)
public class StubLoadService implements LoadService {

    private static final LoadThresholds THRESHOLDS = new LoadThresholds(20, 60);
    private static final int PEAK_HOUR = 18;
    private static final double WEEKEND_FACTOR = 0.75;

    private final AtomicReference<ModelParams> current =
            new AtomicReference<>(new ModelParams(defaults(), "1", null, null, "1", StubData.CALCULATED_AT));

    @Override
    public LoadProfile profile(Role viewer, long accessPointId) {
        StubData.requireUser(viewer);
        Double peak = StubData.find(accessPointId).extended().peakLoad();
        String version = current.get().calculatedVersion();
        if (peak == null) {
            return new LoadProfile(null, null, null, version, null);
        }
        return new LoadProfile(day(peak), day(peak * WEEKEND_FACTOR), THRESHOLDS, version, StubData.CALCULATED_AT);
    }

    @Override
    public ModelParams params(Role viewer) {
        StubData.requireAdmin(viewer);
        return current.get();
    }

    @Override
    public ModelParams updateParams(AuthenticatedUser actor, String version, ModelParamValues values) {
        StubData.requireAdmin(actor.role());
        return current.updateAndGet(old -> {
            if (old.values().equals(values)) {
                return old;
            }
            String next = Integer.toString(Integer.parseInt(old.version()) + 1);
            Instant now = Instant.now();
            return new ModelParams(values, next, now, actor.email(), next, now);
        });
    }

    @Override
    public void recalculate() {
        // Nothing to calculate: the profiles of the stub are fixed
    }

    private static List<HourLoad> day(double peak) {
        return IntStream.range(0, 24)
                .mapToObj(hour -> {
                    double load = Math.round(peak * (24 - Math.abs(hour - PEAK_HOUR)) / 24 * 10) / 10.0;
                    return new HourLoad(hour, load, level(load));
                })
                .toList();
    }

    private static LoadLevel level(double load) {
        if (load <= THRESHOLDS.lowMax()) {
            return LoadLevel.LOW;
        }
        return load <= THRESHOLDS.mediumMax() ? LoadLevel.MEDIUM : LoadLevel.HIGH;
    }

    private static ModelParamValues defaults() {
        DayShares residents = shares(0.05);
        DayShares transit = shares(0.02);
        Map<TransportType, Integer> flow =
                Stream.of(TransportType.values()).collect(Collectors.toUnmodifiableMap(type -> type, type -> 1000));
        return new ModelParamValues(200, 150, 10, residents, transit, flow, 0.33, 0.66);
    }

    private static DayShares shares(double share) {
        List<Double> day = Collections.nCopies(24, share);
        return new DayShares(day, day);
    }
}
