package ru.moscow.hotspot_tracker.main.web.port;

import java.time.Instant;
import java.util.List;

/** Load model parameters that an administrator changes without a rebuild (FR-LOAD-04, FR-ADM-02). */
public interface ModelParamService {

    List<ModelParam> findAll();

    /** Changes the value and records who made the change and when. */
    void update(String key, String value, String actor);

    record ModelParam(String key, String value, int version, String changedBy, Instant changedAt) {}
}
