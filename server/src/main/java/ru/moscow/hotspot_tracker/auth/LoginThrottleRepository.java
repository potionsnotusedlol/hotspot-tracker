package ru.moscow.hotspot_tracker.auth;

import jakarta.persistence.LockModeType;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Modifying;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;

import java.util.Optional;

/**
 * Access to login_throttle (FR-AUTH-06).
 */
public interface LoginThrottleRepository extends JpaRepository<LoginThrottle, String> {

    /**
     * Creates the row if this is the first failure. A concurrent insert does not fail.
     */
    @Modifying
    @Query(value = "insert into login_throttle (email_normalized, failed_count) values (:email, 0) "
            + "on conflict (email_normalized) do nothing", nativeQuery = true)
    void insertIfAbsent(@Param("email") String emailNormalized);

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select t from LoginThrottle t where t.emailNormalized = :email")
    Optional<LoginThrottle> findForUpdate(@Param("email") String emailNormalized);
}
