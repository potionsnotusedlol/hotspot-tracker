package ru.moscow.hotspot_tracker.auth;

import com.nimbusds.jose.JOSEException;
import com.nimbusds.jose.JOSEObjectType;
import com.nimbusds.jose.JWSAlgorithm;
import com.nimbusds.jose.JWSHeader;
import com.nimbusds.jose.crypto.RSASSASigner;
import com.nimbusds.jose.crypto.RSASSAVerifier;
import com.nimbusds.jwt.JWTClaimsSet;
import com.nimbusds.jwt.SignedJWT;
import org.springframework.stereotype.Service;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

import java.security.interfaces.RSAPrivateKey;
import java.security.interfaces.RSAPublicKey;
import java.time.Instant;
import java.util.Date;
import java.util.List;
import java.util.UUID;

/**
 * Выпуск и проверка access-токенов в формате JWT (FR-AUTH-02).
 *
 * <p>Токен подписывается RS256 и живёт 15 минут. В нём есть идентификатор
 * пользователя, email, роль и версия токена. Версия позволяет отозвать
 * все ранее выданные access-токены, увеличив значение в app_user.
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
     * Подписывает access-токен закрытым ключом.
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
                new JWSHeader.Builder(JWSAlgorithm.RS256).type(JOSEObjectType.JWT).build(),
                claims);
        try {
            jwt.sign(new RSASSASigner((RSAPrivateKey) keys.privateKey()));
            return jwt.serialize();
        } catch (JOSEException ex) {
            throw new IllegalStateException("Could not sign access token", ex);
        }
    }

    /**
     * Проверяет подпись, издателя, аудиторию, срок и тип токена.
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

            return new AuthenticatedUser(
                    UUID.fromString(subject),
                    email,
                    Role.valueOf(roles.get(0)),
                    tokenVersion);
        } catch (ApiException ex) {
            throw ex;
        } catch (Exception ex) {
            throw invalidToken();
        }
    }

    /**
     * Сверяет версию токена с текущей версией пользователя.
     * Несовпадение означает, что все старые access-токены отозваны.
     */
    @Override
    public boolean verifyTokenVersion(AuthenticatedUser user) {
        return users.findById(user.id())
                .filter(AppUser::isEnabled)
                .map(AppUser::getTokenVersion)
                .map(current -> current == user.tokenVersion())
                .orElse(false);
    }

    /** Единый ответ на поддельный или повреждённый токен. */
    private static ApiException invalidToken() {
        return new ApiException(401, ErrorCode.INVALID_TOKEN, "Access token is invalid.");
    }
}
