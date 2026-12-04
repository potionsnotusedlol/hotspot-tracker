package ru.moscow.hotspot_tracker.auth.dto;

/**
 * Body presented by the bot (FR-AUTH-05).
 */
public record TelegramLinkRequest(String code, Long telegramId) {
}
