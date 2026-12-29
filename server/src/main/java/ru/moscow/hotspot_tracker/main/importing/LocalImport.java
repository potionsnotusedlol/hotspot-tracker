package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.boot.ApplicationArguments;
import org.springframework.boot.ApplicationRunner;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.stereotype.Component;
import ru.moscow.hotspot_tracker.common.error.ApiException;

@Component
public class LocalImport implements ApplicationRunner {
    private final FileImportLauncher launcher;
    private final String scheduledFile;
    private final String dataset;

    public LocalImport(
            FileImportLauncher launcher,
            @Value("${hotspot.imports.file:}") String scheduledFile,
            @Value("${hotspot.imports.dataset:ACCESS_POINTS}") String dataset) {
        this.launcher = launcher;
        this.scheduledFile = scheduledFile;
        this.dataset = dataset;
    }

    @Override
    public void run(ApplicationArguments args) throws IOException {
        if (args.containsOption("import-csv"))
            submit(
                    Path.of(java.util.Objects.requireNonNull(args.getOptionValues("import-csv"))
                            .getFirst()),
                    false);
    }

    @Scheduled(cron = "${hotspot.imports.cron:-}", zone = "Europe/Moscow")
    public void scheduled() throws IOException {
        try {
            submit(Path.of(scheduledFile), true);
        } catch (ApiException failure) {
            if (failure.getStatus() != 409) throw failure;
        }
    }

    private void submit(Path file, boolean scheduled) throws IOException {
        try (var input = Files.newInputStream(file)) {
            var submission = new ImportLauncher.Submission(
                    dataset,
                    java.util.Objects.requireNonNull(file.getFileName()).toString(),
                    input,
                    null,
                    null);
            var receipt = scheduled ? launcher.submitScheduled(submission) : launcher.submitCli(submission);
            var logger = org.slf4j.LoggerFactory.getLogger(LocalImport.class);
            if (logger.isInfoEnabled()) logger.info("Accepted import {}", receipt.id());
        }
    }
}
