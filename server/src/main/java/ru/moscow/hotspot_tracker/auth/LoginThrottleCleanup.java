package ru.moscow.hotspot_tracker.auth;

import java.time.Duration;
import java.time.Instant;
import org.springframework.context.annotation.Configuration;
import org.springframework.scheduling.annotation.EnableScheduling;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.transaction.annotation.Transactional;

/** Removes idle counters without deleting an active lock (FR-AUTH-06). */
@Configuration(proxyBeanMethods = false)
@EnableScheduling
public class LoginThrottleCleanup {

    private static final Duration RETENTION = Duration.ofHours(24);

    private final LoginThrottleRepository throttles;

    public LoginThrottleCleanup(LoginThrottleRepository throttles) {
        this.throttles = throttles;
    }

    @Scheduled(fixedDelayString = "PT1H")
    @Transactional
    public void deleteInactiveCounters() {
        Instant now = Instant.now();
        throttles.deleteInactive(now.minus(RETENTION), now);
    }
}
