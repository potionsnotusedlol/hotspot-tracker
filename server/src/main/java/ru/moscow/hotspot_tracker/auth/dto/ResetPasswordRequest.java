package ru.moscow.hotspot_tracker.auth.dto;

public record ResetPasswordRequest(String token, String password) {
}
