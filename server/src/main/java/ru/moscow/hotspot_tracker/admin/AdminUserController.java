package ru.moscow.hotspot_tracker.admin;

import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import org.springframework.http.ResponseEntity;
import org.springframework.security.access.prepost.PreAuthorize;
import org.springframework.security.core.annotation.AuthenticationPrincipal;
import org.springframework.transaction.annotation.Transactional;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PatchMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.admin.dto.RoleChangeRequest;
import ru.moscow.hotspot_tracker.audit.AuditAction;
import ru.moscow.hotspot_tracker.audit.AuditService;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.auth.dto.AuthResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * User and role administration (FR-AUTH-04).
 *
 * <p>Access is restricted twice: by the URL rule {@code /api/v1/admin/**}
 * and by {@code @PreAuthorize("hasRole('ADMIN')")} on every method.
 */
@RestController
@RequestMapping("/api/v1/admin/users")
public class AdminUserController {

    private final AppUserRepository users;
    private final AuditService audit;

    public AdminUserController(AppUserRepository users, AuditService audit) {
        this.users = users;
        this.audit = audit;
    }

    /**
     * Returns all users without password hashes.
     */
    @GetMapping
    @PreAuthorize("hasRole('ADMIN')")
    public List<AuthResponse> list() {
        return users.findAll().stream().map(AdminUserController::toResponse).toList();
    }

    /**
     * Changes the user's role. Incrementing token_version immediately
     * revokes the user's old access tokens, so the new role takes effect
     * without waiting for the token to expire.
     */
    @PatchMapping("/{id}/role")
    @PreAuthorize("hasRole('ADMIN')")
    @Transactional
    public ResponseEntity<AuthResponse> changeRole(
            @PathVariable UUID id,
            @RequestBody RoleChangeRequest body,
            @AuthenticationPrincipal AuthenticatedUser actor) {
        Role role = parseRole(body == null ? null : body.role());
        AppUser user = users.findForUpdate(id)
                .orElseThrow(() -> new ApiException(404, ErrorCode.NOT_FOUND, "User not found."));
        Role previous = user.getRole();

        user.setRole(role);
        user.setTokenVersion(user.getTokenVersion() + 1);
        AppUser saved = users.save(user);
        audit.record(
                actor == null ? null : actor.id(),
                AuditAction.ROLE_CHANGED,
                "USER",
                id.toString(),
                Map.of("from", previous.name(), "to", role.name()));
        return ResponseEntity.ok(toResponse(saved));
    }

    /** Accepts a role regardless of case and rejects unknown values. */
    private static Role parseRole(String rawRole) {
        String value = rawRole == null ? "" : rawRole.trim().toUpperCase(Locale.ROOT);
        try {
            return Role.valueOf(value);
        } catch (IllegalArgumentException ex) {
            throw new ApiException(
                    400,
                    ErrorCode.VALIDATION_FAILED,
                    "Role is invalid.",
                    Map.of("role", "must be one of GUEST, USER, ANALYST, ADMIN"),
                    ex);
        }
    }

    /** Profile without the password hash and internal fields. */
    private static AuthResponse toResponse(AppUser user) {
        return new AuthResponse(user.getId(), user.getEmail(), user.getRole());
    }
}
