package ru.moscow.hotspot_tracker.auth.dto;

/** The current password required for sensitive account changes. */
public record PasswordConfirmation(String password) {}
