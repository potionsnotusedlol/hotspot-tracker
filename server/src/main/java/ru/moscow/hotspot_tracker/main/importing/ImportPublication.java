package ru.moscow.hotspot_tracker.main.importing;

import java.util.UUID;
import org.springframework.beans.factory.ObjectProvider;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

/** Downstream adapters participate in the publication transaction and must tolerate retries. */
@Service
public class ImportPublication {
    public interface Calculations {
        void rebuildLinks(UUID job);

        void rebuildProfiles(UUID job);

        void invalidateCaches(UUID job);
    }

    private final ObjectProvider<Calculations> calculations;
    private final WifiStatistics statistics;
    private final ImportJobJournal journal;
    private final JdbcTemplate db;

    public ImportPublication(
            ObjectProvider<Calculations> calculations,
            WifiStatistics statistics,
            ImportJobJournal journal,
            JdbcTemplate db) {
        this.calculations = calculations;
        this.statistics = statistics;
        this.journal = journal;
        this.db = db;
    }

    @Transactional
    public void publish(UUID id, long generation) {
        db.queryForObject("""
            SELECT id FROM import_job WHERE id=? AND worker_generation=? AND status='RUNNING'
            AND stage='RECALCULATING' AND lease_until>clock_timestamp() FOR UPDATE
            """, UUID.class, id, generation);
        var adapter = calculations.getObject();
        adapter.rebuildLinks(id);
        adapter.rebuildProfiles(id);
        statistics.refresh();
        adapter.invalidateCaches(id);
        journal.complete(id, generation);
    }
}
