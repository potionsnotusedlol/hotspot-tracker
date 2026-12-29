package ru.moscow.hotspot_tracker.auth;

/**
 * Delivers a confirmation or reset message (FR-AUTH-07).
 * The token must not be written to logs.
 */
@FunctionalInterface
public interface EmailSender {

    void send(String email, String subject, String text);
}
