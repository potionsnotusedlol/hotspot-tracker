package ru.moscow.hotspot_tracker.user;

import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.transaction.annotation.Transactional;

import java.util.Optional;
import java.util.UUID;

/**
 * Access to the app_user table (FR-AUTH-01).
 *
 * <p>Inherits the standard Spring Data JPA operations: {@code save},
 * {@code findById}, {@code saveAndFlush} and others.
 */
public interface AppUserRepository extends JpaRepository<AppUser, UUID> {

    /**
     * Finds a user by normalized email.
     */
    @Transactional(readOnly = true)
    Optional<AppUser> findByEmailNormalized(String emailNormalized);

    /**
     * Checks whether the email is already taken during registration.
     */
    boolean existsByEmailNormalized(String emailNormalized);
}
