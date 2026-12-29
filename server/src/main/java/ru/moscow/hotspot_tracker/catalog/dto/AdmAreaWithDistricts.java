package ru.moscow.hotspot_tracker.catalog.dto;

import java.util.List;

/** One branch of the area dictionary, districts sorted by name. */
public record AdmAreaWithDistricts(int id, String name, String shortName, List<District> districts) {}
