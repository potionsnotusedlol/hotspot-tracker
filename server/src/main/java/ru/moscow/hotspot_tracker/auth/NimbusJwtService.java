package ru.moscow.hotspot_tracker.auth;

import com.nimbusds.jose.JOSEException;
import com.nimbusds.jose.JOSEObjectType;
import com.nimbusds.jose.JWSAlgorithm;
import com.nimbusds.jose.JWSHeader;
import com.nimbusds.jose.crypto.RSASSASigner;
import com.nimbusds.jose.crypto.RSASSAVerifier;
import com.nimbusds.jwt.JWTClaimsSet;
import com.nimbusds.jwt.SignedJWT;
import java.security.interfaces.RSAPrivateKey;
import java.security.interfaces.RSAPublicKey;
import java.text.ParseException;
import java.time.Instant;
import java.util.Date;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import org.springframework.stereotype.Service;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Issuing and validation of access tokens in JWT format (FR-AUTH-02).
 *
 * <p>The token is signed with RS256 and lives for 15 minutes. It carries the
 * user identifier, email, role and token version. The version allows revoking
 * all previously issued access tokens by incrementing the value in app_user.
 */
@Service
public class NimbusJwtService implements JwtService {

    private static final String CLAIM_EMAIL = "email";
    private static final String CLAIM_ROLES = "roles";
    private static final String CLAIM_VERSION = "ver";
    private static final String CLAIM_TOKEN_TYPE = "typ";
    private static final String ACCESS_TOKEN_TYPE = "access";

    private final JwtKeyProvider keys;
    private final JwtProperties properties;
    private final AppUserRepository users;

    public NimbusJwtService(JwtKeyProvider keys, JwtProperties properties, AppUserRepository users) {
        this.keys = keys;
        this.properties = properties;
        this.users = users;
    }

    /**
     * Signs an access token with the private key.
     */
    @Override
    public String issueAccessToken(AuthenticatedUser user) {
        Instant now = Instant.now();
        JWTClaimsSet claims = new JWTClaimsSet.Builder()
                .subject(user.id().toString())
                .issuer(properties.getIssuer())
                .audience(properties.getAudience())
                .issueTime(Date.from(now))
                .expirationTime(Date.from(now.plus(properties.getAccessTtl())))
                .jwtID(UUID.randomUUID().toString())
                .claim(CLAIM_EMAIL, user.email())
                .claim(CLAIM_ROLES, List.of(user.role().name()))
                .claim(CLAIM_VERSION, user.tokenVersion())
                .claim(CLAIM_TOKEN_TYPE, ACCESS_TOKEN_TYPE)
                .build();

        SignedJWT jwt = new SignedJWT(
                new JWSHeader.Builder(JWSAlgorithm.RS256)
                        .type(JOSEObjectType.JWT)
                        .build(),
                claims);
        try {
            jwt.sign(new RSASSASigner((RSAPrivateKey) keys.privateKey()));
            return jwt.serialize();
        } catch (JOSEException ex) {
            throw new IllegalStateException("Could not sign access token", ex);
        }
    }

    /**
     * Validates the signature, issuer, audience, expiry and token type.
     */
    @Override
    public AuthenticatedUser decode(String accessToken) {
        if (accessToken == null || accessToken.isBlank()) {
            throw invalidToken();
        }
        try {
            SignedJWT jwt = SignedJWT.parse(accessToken);
            if (!jwt.verify(new RSASSAVerifier((RSAPublicKey) keys.publicKey()))) {
                throw invalidToken();
            }

            JWTClaimsSet claims = jwt.getJWTClaimsSet();
            if (!properties.getIssuer().equals(claims.getIssuer())) {
                throw invalidToken();
            }
            if (claims.getAudience() == null || !claims.getAudience().contains(properties.getAudience())) {
                throw invalidToken();
            }
            if (claims.getExpirationTime() == null) {
                throw invalidToken();
            }
            if (claims.getExpirationTime().toInstant().isBefore(Instant.now())) {
                throw new ApiException(401, ErrorCode.TOKEN_EXPIRED, "Access token is expired.");
            }
            if (!ACCESS_TOKEN_TYPE.equals(claims.getStringClaim(CLAIM_TOKEN_TYPE))) {
                throw invalidToken();
            }

            Long tokenVersion = claims.getLongClaim(CLAIM_VERSION);
            String email = claims.getStringClaim(CLAIM_EMAIL);
            List<String> roles = claims.getStringListClaim(CLAIM_ROLES);
            String subject = claims.getSubject();
            if (tokenVersion == null || email == null || roles == null || roles.isEmpty() || subject == null) {
                throw invalidToken();
            }

            return new AuthenticatedUser(UUID.fromString(subject), email, Role.valueOf(roles.get(0)), tokenVersion);
        } catch (ParseException | JOSEException | IllegalArgumentException ex) {
            throw invalidToken(ex);
        }
    }

    /**
     * Compares the token version with the user's current version.
     * A mismatch means all older access tokens have been revoked.
     */
    @Override
    public boolean verifyTokenVersion(AuthenticatedUser user) {
        return users.findById(user.id())
                .filter(AppUser::isEnabled)
                .map(AppUser::getTokenVersion)
                .map(current -> current == user.tokenVersion())
                .orElse(false);
    }

    /** Single response for a forged or corrupted token. */
    private static ApiException invalidToken() {
        return invalidToken(null);
    }

    /** Same as {@link #invalidToken()}, keeping the parsing or verification error as the cause for debugging. */
    private static ApiException invalidToken(Throwable cause) {
        return new ApiException(401, ErrorCode.INVALID_TOKEN, "Access token is invalid.", Map.of(), cause);
    }
}
