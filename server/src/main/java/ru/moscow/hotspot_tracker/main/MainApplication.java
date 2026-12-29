package ru.moscow.hotspot_tracker.main;

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;
import org.springframework.boot.persistence.autoconfigure.EntityScan;
import org.springframework.data.jpa.repository.config.EnableJpaRepositories;

/**
 * Application entry point.
 *
 * <p>The class lives in the {@code main} subpackage, so the default scan
 * would be limited to it. We explicitly widen it to the whole root package:
 * otherwise the auth, user and common beans would not enter the context.
 */
@SpringBootApplication(scanBasePackages = "ru.moscow.hotspot_tracker")
@EntityScan(basePackages = "ru.moscow.hotspot_tracker")
@EnableJpaRepositories(basePackages = "ru.moscow.hotspot_tracker")
public class MainApplication {
    public static void main(String[] args) {
        if (new org.springframework.boot.DefaultApplicationArguments(args).containsOption("import-csv")) {
            SpringApplication.run(MainApplication.class, args).close();
        } else {
            SpringApplication.run(MainApplication.class, args);
        }
    }
}
