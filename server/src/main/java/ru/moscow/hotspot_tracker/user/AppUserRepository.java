package ru.moscow.hotspot_tracker.user;

import org.springframework.data.jpa.repository.JpaRepository;

import java.util.Optional;
import java.util.UUID;

/**
 * Доступ к таблице app_user (FR-AUTH-01).
 *
 * <p>Наследует стандартные операции Spring Data JPA: {@code save},
 * {@code findById}, {@code saveAndFlush} и другие.
 */
public interface AppUserRepository extends JpaRepository<AppUser, UUID> {

    /**
     * Ищет пользователя по нормализованному email.
     */
    Optional<AppUser> findByEmailNormalized(String emailNormalized);

    /**
     * Проверяет, занят ли email при регистрации.
     */
    boolean existsByEmailNormalized(String emailNormalized);
}
