package ru.moscow.hotspot_tracker.user;

import org.springframework.data.jpa.repository.JpaRepository;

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
     * Looks up a user by the normalized email.
     */
    Optional<AppUser> findByEmailNormalized(String emailNormalized);

    /**
     * Checks whether an email is already taken during registration.
     */
    boolean existsByEmailNormalized(String emailNormalized);
}
