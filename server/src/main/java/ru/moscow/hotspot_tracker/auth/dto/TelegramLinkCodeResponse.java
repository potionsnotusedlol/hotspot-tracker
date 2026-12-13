package ru.moscow.hotspot_tracker.auth.dto;

/**
 * One-time code shown to the user (FR-AUTH-05).
 */
public record TelegramLinkCodeResponse(String code, long expiresIn) {
}
