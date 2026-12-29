package ru.moscow.hotspot_tracker.user;

import jakarta.persistence.LockModeType;
import java.util.Optional;
import java.util.UUID;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;
import org.springframework.transaction.annotation.Transactional;

/**
 * Access to the app_user table (FR-AUTH-01).
 *
 * <p>Inherits the standard Spring Data JPA operations: {@code save},
 * {@code findById}, {@code saveAndFlush} and others.
 */
public interface AppUserRepository extends JpaRepository<AppUser, UUID> {

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select u from AppUser u where u.id = :userId")
    Optional<AppUser> findForUpdate(@Param("userId") UUID userId);

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select u from AppUser u where u.emailNormalized = :email")
    Optional<AppUser> findByEmailForUpdate(@Param("email") String emailNormalized);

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
