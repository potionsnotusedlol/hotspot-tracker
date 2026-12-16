package ru.moscow.hotspot_tracker.auth;

import org.springframework.data.jpa.repository.JpaRepository;

public interface OAuthStateRepository extends JpaRepository<OAuthState, String> {
}
