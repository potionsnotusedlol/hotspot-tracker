package ru.moscow.hotspot_tracker.auth;

import java.time.Instant;
import java.util.concurrent.TimeUnit;
import org.springframework.context.annotation.Configuration;
import org.springframework.scheduling.annotation.EnableScheduling;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.transaction.annotation.Transactional;

/** Removes unused states once their authorization window closes. */
@Configuration(proxyBeanMethods = false)
@EnableScheduling
public class OAuthStateCleanup {

    private final OAuthStateRepository states;

    public OAuthStateCleanup(OAuthStateRepository states) {
        this.states = states;
    }

    @Scheduled(fixedDelay = 10, initialDelay = 10, timeUnit = TimeUnit.MINUTES)
    @Transactional
    public void deleteExpired() {
        states.deleteExpired(Instant.now());
    }
}
