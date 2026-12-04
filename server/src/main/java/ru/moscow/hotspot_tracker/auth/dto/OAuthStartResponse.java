package ru.moscow.hotspot_tracker.auth.dto;

public record OAuthStartResponse(String authorizationUrl, String state) {
}
