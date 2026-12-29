package ru.moscow.hotspot_tracker.main.importing;

import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Component;

@Component
public class WifiStatistics {
    private final JdbcTemplate jdbc;

    public WifiStatistics(JdbcTemplate jdbc) {
        this.jdbc = jdbc;
    }

    @Scheduled(cron = "${hotspot.statistics.cron:0 0 3 * * *}", zone = "Europe/Moscow")
    public void refresh() {
        jdbc.execute("SELECT public.refresh_wifi_stats()");
    }
}
