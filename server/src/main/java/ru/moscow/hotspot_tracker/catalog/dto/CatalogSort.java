package ru.moscow.hotspot_tracker.catalog.dto;

/**
 * One sort key of the catalog. Points without a value come last in both directions, {@code id} ascending is
 * always applied after the given keys.
 */
public record CatalogSort(Field field, boolean ascending) {

    /** Sortable fields. {@code NEAREST_STOP_DISTANCE} and {@code PEAK_LOAD} are for USER and above. */
    public enum Field {
        ADM_AREA,
        DISTRICT,
        STATUS,
        NEAREST_STOP_DISTANCE,
        PEAK_LOAD
    }
}
