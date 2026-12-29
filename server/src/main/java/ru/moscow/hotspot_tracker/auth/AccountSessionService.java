package ru.moscow.hotspot_tracker.auth;

import java.util.Map;
import java.util.UUID;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.audit.AuditAction;
import ru.moscow.hotspot_tracker.audit.AuditService;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.auth.dto.TokenResponse;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;

/** Issues sessions inside the account lock shared with password reset. */
@Service
public class AccountSessionService {

    private final AppUserRepository users;
    private final RefreshTokenService refreshTokens;
    private final LoginThrottleService throttle;
    private final JwtService jwt;
    private final JwtProperties properties;
    private final AuditService audit;

    public AccountSessionService(
            AppUserRepository users,
            RefreshTokenService refreshTokens,
            LoginThrottleService throttle,
            JwtService jwt,
            JwtProperties properties,
            AuditService audit) {
        this.users = users;
        this.refreshTokens = refreshTokens;
        this.throttle = throttle;
        this.jwt = jwt;
        this.properties = properties;
        this.audit = audit;
    }

    @Transactional
    public LoginResponse login(UUID id, long checkedTokenVersion) {
        AppUser user = requireCurrentAccount(id, checkedTokenVersion);
        throttle.onSuccess(user.getEmailNormalized());
        return issueSession(user);
    }

    /** A provider login uses the same account lock without applying or clearing the password lockout. */
    @Transactional
    public LoginResponse loginWithProvider(UUID id, long checkedTokenVersion) {
        return issueSession(requireCurrentAccount(id, checkedTokenVersion));
    }

    private AppUser requireCurrentAccount(UUID id, long checkedTokenVersion) {
        AppUser user = users.findForUpdate(id)
                .filter(account -> account.getTokenVersion() == checkedTokenVersion)
                .orElseThrow(() -> new ApiException(401, ErrorCode.INVALID_CREDENTIALS, "Invalid email or password."));
        requireEnabled(user);
        return user;
    }

    private LoginResponse issueSession(AppUser user) {
        UUID id = user.getId();
        String refreshToken = refreshTokens.issue(id);
        String accessToken = accessToken(user);
        audit.record(id, AuditAction.LOGIN, null, null, Map.of());
        return new LoginResponse(
                id,
                user.getEmail(),
                user.getRole(),
                accessToken,
                refreshToken,
                "Bearer",
                properties.getAccessTtl().toSeconds(),
                properties.getRefreshTtl().toSeconds());
    }

    // Rotation takes the same account lock; keep it through access-token issuance.
    // Refresh-token reuse must commit the chain revocation before returning its error.
    @Transactional(noRollbackFor = ApiException.class)
    public TokenResponse refresh(String rawRefreshToken) {
        RefreshTokenService.RotatedToken rotated = refreshTokens.rotate(rawRefreshToken);
        AppUser user = users.findById(rotated.userId())
                .orElseThrow(() -> new ApiException(401, ErrorCode.INVALID_REFRESH_TOKEN, "Refresh token is invalid."));
        requireEnabled(user);
        return new TokenResponse(
                accessToken(user),
                rotated.rawToken(),
                "Bearer",
                properties.getAccessTtl().toSeconds(),
                properties.getRefreshTtl().toSeconds());
    }

    private String accessToken(AppUser user) {
        return jwt.issueAccessToken(
                new AuthenticatedUser(user.getId(), user.getEmail(), user.getRole(), user.getTokenVersion()));
    }

    private static void requireEnabled(AppUser user) {
        if (!user.isEnabled()) {
            throw new ApiException(403, ErrorCode.USER_DISABLED, "User is disabled.");
        }
    }
}
