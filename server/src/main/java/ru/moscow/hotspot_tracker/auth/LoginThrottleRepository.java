package ru.moscow.hotspot_tracker.auth;

import jakarta.persistence.LockModeType;
import java.time.Instant;
import java.util.Optional;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Modifying;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;

/**
 * Access to login_throttle (FR-AUTH-06).
 */
public interface LoginThrottleRepository extends JpaRepository<LoginThrottle, String> {

    @Query("select t.lockedUntil from LoginThrottle t where t.emailNormalized = :email and t.lockedUntil > :now")
    Optional<Instant> findActiveLockUntil(@Param("email") String emailNormalized, @Param("now") Instant now);

    /**
     * Inserts or locks the row, so concurrent attempts and cleanup cannot remove it before the update.
     */
    @Modifying
    @Query(
            value = "insert into login_throttle (email_normalized, failed_count) values (:email, 0) "
                    + "on conflict (email_normalized) do update set failed_count = login_throttle.failed_count",
            nativeQuery = true)
    void ensureLockedRow(@Param("email") String emailNormalized);

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select t from LoginThrottle t where t.emailNormalized = :email")
    Optional<LoginThrottle> findForUpdate(@Param("email") String emailNormalized);

    @Modifying
    @Query("delete from LoginThrottle t where t.emailNormalized = :email")
    void clearByEmail(@Param("email") String emailNormalized);

    @Modifying
    @Query("delete from LoginThrottle t where t.updatedAt <= :cutoff "
            + "and (t.lockedUntil is null or t.lockedUntil <= :now)")
    int deleteInactive(@Param("cutoff") Instant cutoff, @Param("now") Instant now);
}
