package ru.moscow.hotspot_tracker.load;

import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.load.dto.LoadProfile;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;
import ru.moscow.hotspot_tracker.load.dto.ModelParams;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Load model (FR-LOAD): reading the calculated values, the parameters and the recalculation. The rules are
 * those of the {@code load} and {@code model-params} operations of {@code docs/openapi.yaml}. Errors are
 * {@code ApiException}.
 */
public interface LoadService {

    /** Load of one access point, both day types. USER and above: 401 for a guest, 404 for an unknown id. */
    LoadProfile profile(Role viewer, long accessPointId);

    /** The current parameters. ADMIN only. */
    ModelParams params(Role viewer);

    /**
     * Replaces the parameters and starts a recalculation in the background. ADMIN only, the change is audited.
     *
     * <p>Values equal to the current ones change nothing, except that a failed recalculation starts again.
     *
     * @param actor who changes the parameters
     * @param version the version that was edited, 409 if the parameters have been changed since
     */
    ModelParams updateParams(AuthenticatedUser actor, String version, ModelParamValues values);

    /**
     * Schedules a recalculation with the current parameters. The import calls it after the data have changed.
     * The previous result is read as a whole until the new one replaces it at once.
     */
    void recalculate();
}
