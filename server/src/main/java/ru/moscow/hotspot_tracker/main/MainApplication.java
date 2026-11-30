package ru.moscow.hotspot_tracker.main;

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;
import org.springframework.boot.persistence.autoconfigure.EntityScan;
import org.springframework.data.jpa.repository.config.EnableJpaRepositories;

/**
 * Точка входа приложения.
 *
 * <p>Класс лежит в подпакете {@code main}, поэтому стандартное сканирование
 * ограничилось бы только им. Явно расширяем его на весь корневой пакет:
 * иначе бины auth, user и common не попадут в контекст.
 */
@SpringBootApplication(scanBasePackages = "ru.moscow.hotspot_tracker")
@EntityScan(basePackages = "ru.moscow.hotspot_tracker")
@EnableJpaRepositories(basePackages = "ru.moscow.hotspot_tracker")
public class MainApplication {
    public static void main(String[] args) {
        SpringApplication.run(MainApplication.class, args);
    }
}

