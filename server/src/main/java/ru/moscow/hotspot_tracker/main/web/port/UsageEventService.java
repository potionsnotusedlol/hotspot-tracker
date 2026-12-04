package ru.moscow.hotspot_tracker.main.web.port;

import java.time.Instant;

/** Usage tracking per channel: web / android / telegram / chat (FR-REP-05). Owner: #3. */
public interface UsageEventService {

    UsageSummary summary(Instant from, Instant to);

    record UsageSummary(long users, long webRequests, long apiRequests, long botRequests,
                        long chatRequests, long errors) {}
}
