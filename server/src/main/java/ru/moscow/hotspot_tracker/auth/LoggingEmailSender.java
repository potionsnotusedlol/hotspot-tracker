package ru.moscow.hotspot_tracker.auth;

import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.stereotype.Component;

/**
 * Used when SMTP is not configured. The message body, which contains the token, is not logged.
 */
@Component
public class LoggingEmailSender implements EmailSender {

    private static final Logger LOG = LoggerFactory.getLogger(LoggingEmailSender.class);

    @Override
    public void send(String email, String subject, String text) {
        LOG.info("Mail is not configured; a {} message was not delivered", subject);
    }
}
