package ru.moscow.hotspot_tracker.main.web.port;

import java.util.List;
import java.util.Optional;
import java.util.UUID;
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty;
import org.springframework.stereotype.Service;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * WEB PLACEHOLDER: there are no accounts yet. Sign-in always fails; registration and roles are unavailable.
 * Turned off by the security module.
 */
@ConditionalOnProperty(prefix = "hotspot.web", name = "placeholders", havingValue = "true", matchIfMissing = true)
@Service
class PlaceholderUserAccountService implements UserAccountService {

    @Override
    public List<UserAccount> findAll() {
        return List.of();
    }

    @Override
    public void changeRole(UUID id, Role role, String actor) {
        throw new IllegalArgumentException("Управление ролями появится с модулем безопасности");
    }

    @Override
    public UserAccount register(String email, String rawPassword) {
        throw new IllegalArgumentException("Регистрация пока недоступна");
    }

    @Override
    public Optional<Credentials> findCredentials(String email) {
        return Optional.empty();
    }
}
