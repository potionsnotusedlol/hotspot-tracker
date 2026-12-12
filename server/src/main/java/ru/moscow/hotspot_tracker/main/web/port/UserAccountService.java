package ru.moscow.hotspot_tracker.main.web.port;

import java.util.List;
import java.util.UUID;
import java.util.Optional;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * User accounts (FR-AUTH). Owner: security module (#3). The web uses it for sign-in,
 * registration and role management.
 */
public interface UserAccountService {

    List<UserAccount> findAll();

    /** Changes the role and records who did it in the audit log. */
    void changeRole(UUID id, Role role, String actor);

    /** Registration by email and password; the password is stored only as a hash (FR-AUTH-01). */
    UserAccount register(String email, String rawPassword);

    /** Sign-in data looked up by email. The password is a hash. */
    Optional<Credentials> findCredentials(String email);

    record UserAccount(UUID id, String email, Role role) {}

    /** Disabled accounts ({@code enabled = false}) must not be able to sign in. */
    record Credentials(UUID id, String email, String passwordHash, Role role, boolean enabled) {}
}
