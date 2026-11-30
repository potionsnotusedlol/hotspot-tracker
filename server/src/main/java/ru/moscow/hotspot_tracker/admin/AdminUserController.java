package ru.moscow.hotspot_tracker.admin;

import org.springframework.http.ResponseEntity;
import org.springframework.security.access.prepost.PreAuthorize;
import org.springframework.transaction.annotation.Transactional;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PatchMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.admin.dto.RoleChangeRequest;
import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;

/**
 * Администрирование пользователей и ролей (FR-AUTH-04).
 *
 * <p>Доступ закрыт дважды: правилом URL {@code /api/v1/admin/**}
 * и {@code @PreAuthorize("hasRole('ADMIN')")} на каждом методе.
 */
@RestController
@RequestMapping("/api/v1/admin/users")
public class AdminUserController {

    private final AppUserRepository users;

    public AdminUserController(AppUserRepository users) {
        this.users = users;
    }

    /**
     * Возвращает всех пользователей без хэшей паролей.
     */
    @GetMapping
    @PreAuthorize("hasRole('ADMIN')")
    public List<AuthResponse> list() {
        return users.findAll().stream()
                .map(AdminUserController::toResponse)
                .toList();
    }

    /**
     * Меняет роль пользователя. Увеличение token_version сразу
     * отзывает его старые access-токены, чтобы новая роль применялась
     * без ожидания истечения токена.
     */
    @PatchMapping("/{id}/role")
    @PreAuthorize("hasRole('ADMIN')")
    @Transactional
    public ResponseEntity<AuthResponse> changeRole(@PathVariable UUID id,
                                                   @RequestBody RoleChangeRequest body) {
        Role role = parseRole(body == null ? null : body.role());
        AppUser user = users.findById(id)
                .orElseThrow(() -> new ApiException(404, ErrorCode.NOT_FOUND, "User not found."));

        user.setRole(role);
        user.setTokenVersion(user.getTokenVersion() + 1);
        return ResponseEntity.ok(toResponse(users.save(user)));
    }

    /** Принимает роль без учёта регистра и отвергает неизвестные значения. */
    private static Role parseRole(String rawRole) {
        String value = rawRole == null ? "" : rawRole.trim().toUpperCase(Locale.ROOT);
        try {
            return Role.valueOf(value);
        } catch (IllegalArgumentException ex) {
            throw new ApiException(400, ErrorCode.VALIDATION_FAILED,
                    "Role is invalid.",
                    Map.of("role", "must be one of GUEST, USER, ANALYST, ADMIN"));
        }
    }

    /** Профиль без пароля и служебных полей. */
    private static AuthResponse toResponse(AppUser user) {
        return new AuthResponse(user.getId(), user.getEmail(), user.getRole());
    }
}
