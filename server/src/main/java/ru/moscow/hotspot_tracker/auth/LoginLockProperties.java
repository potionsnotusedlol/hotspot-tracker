package ru.moscow.hotspot_tracker.auth;

import java.time.Duration;
import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.stereotype.Component;

/**
 * Brute-force limits for login (FR-AUTH-06).
 */
@Component
@ConfigurationProperties(prefix = "app.auth.lockout")
public class LoginLockProperties {

    private int maxAttempts = 5;
    private Duration lockDuration = Duration.ofMinutes(15);

    public int getMaxAttempts() {
        return maxAttempts;
    }

    public void setMaxAttempts(int maxAttempts) {
        this.maxAttempts = maxAttempts;
    }

    public Duration getLockDuration() {
        return lockDuration;
    }

    public void setLockDuration(Duration lockDuration) {
        this.lockDuration = lockDuration;
    }
}
