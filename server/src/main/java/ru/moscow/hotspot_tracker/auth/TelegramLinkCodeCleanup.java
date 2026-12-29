package ru.moscow.hotspot_tracker.auth;

import java.time.Instant;
import java.util.concurrent.TimeUnit;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Component;
import org.springframework.transaction.annotation.Transactional;

/** Keeps code hashes only while they are needed for confirmation or the hourly issuance limit. */
@Component
public class TelegramLinkCodeCleanup {

    private final TelegramLinkCodeRepository codes;

    public TelegramLinkCodeCleanup(TelegramLinkCodeRepository codes) {
        this.codes = codes;
    }

    @Scheduled(fixedDelay = 1, initialDelay = 1, timeUnit = TimeUnit.HOURS)
    @Transactional
    public void deleteOldCodes() {
        Instant now = Instant.now();
        codes.deleteOld(now.minus(TelegramLinkServiceImpl.ISSUE_WINDOW), now);
    }
}
