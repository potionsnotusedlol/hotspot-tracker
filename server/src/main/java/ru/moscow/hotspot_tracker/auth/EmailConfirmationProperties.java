package ru.moscow.hotspot_tracker.auth;

import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.stereotype.Component;

/**
 * Whether login requires a confirmed email (FR-AUTH-07).
 * Off by default so existing clients and tests keep working until the stand turns it on.
 */
@Component
@ConfigurationProperties(prefix = "app.auth.email")
public class EmailConfirmationProperties {

    private boolean requireVerification = false;

    public boolean isRequireVerification() {
        return requireVerification;
    }

    public void setRequireVerification(boolean requireVerification) {
        this.requireVerification = requireVerification;
    }
}
