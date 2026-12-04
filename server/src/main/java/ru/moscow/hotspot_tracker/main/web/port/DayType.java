package ru.moscow.hotspot_tracker.main.web.port;

/** Day type for the load profile (FR-LOAD-01). */
public enum DayType {
    WEEKDAY("Будни"),
    WEEKEND("Выходные");

    private final String label;

    DayType(String label) {
        this.label = label;
    }

    public String label() {
        return label;
    }
}
