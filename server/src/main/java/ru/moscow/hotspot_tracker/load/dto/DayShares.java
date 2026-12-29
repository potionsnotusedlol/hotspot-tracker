package ru.moscow.hotspot_tracker.load.dto;

import java.util.List;

/** 24 shares from 0 to 1 for each day type, index is the hour. */
public record DayShares(List<Double> weekday, List<Double> weekend) {}
