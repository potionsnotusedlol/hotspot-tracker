package ru.moscow.hotspot_tracker.auth;

import jakarta.persistence.LockModeType;
import java.time.Instant;
import java.util.Optional;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Lock;
import org.springframework.data.jpa.repository.Modifying;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;

public interface OAuthStateRepository extends JpaRepository<OAuthState, String> {

    @Lock(LockModeType.PESSIMISTIC_WRITE)
    @Query("select s from OAuthState s where s.state = :state and s.provider = :provider")
    Optional<OAuthState> findForConsumption(@Param("state") String state, @Param("provider") String provider);

    @Modifying
    @Query("delete from OAuthState s where s.expiresAt <= :now")
    void deleteExpired(@Param("now") Instant now);
}
