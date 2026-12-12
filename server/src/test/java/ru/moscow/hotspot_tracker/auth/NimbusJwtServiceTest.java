package ru.moscow.hotspot_tracker.auth;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.when;

import com.nimbusds.jose.JOSEException;
import com.nimbusds.jose.JWSAlgorithm;
import com.nimbusds.jose.JWSHeader;
import com.nimbusds.jose.crypto.MACSigner;
import com.nimbusds.jose.crypto.RSASSASigner;
import com.nimbusds.jwt.JWTClaimsSet;
import com.nimbusds.jwt.PlainJWT;
import com.nimbusds.jwt.SignedJWT;
import java.security.interfaces.RSAPrivateKey;
import java.time.Duration;
import java.time.Instant;
import java.util.Date;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import java.util.function.UnaryOperator;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.AppUser;
import ru.moscow.hotspot_tracker.user.AppUserRepository;
import ru.moscow.hotspot_tracker.user.Role;

/**
 * Access tokens (FR-AUTH-02).
 *
 * <p>Contract from {@link JwtService} and the answers in #40: RS256, 15 minutes; {@code iss = hotspot-tracker},
 * {@code aud = hotspot-tracker-api}, {@code typ = access}, {@code roles} is an array, {@code ver} a number. A
 * forged or corrupted token, a wrong issuer, audience or type and missing claims give 401 {@code INVALID_TOKEN}; an
 * expired token gives 401 {@code TOKEN_EXPIRED}. The version must match the enabled user's current version.
 */
class NimbusJwtServiceTest {

    private static final AuthenticatedUser USER =
            new AuthenticatedUser(UUID.randomUUID(), "user@example.com", Role.ANALYST, 3);

    private final RsaJwtKeyProvider keys = new RsaJwtKeyProvider(new JwtProperties());
    private final AppUserRepository users = mock(AppUserRepository.class);
    private NimbusJwtService service;

    @BeforeEach
    void setUp() {
        service = new NimbusJwtService(keys, new JwtProperties(), users);
    }

    @Test
    void issuedTokenDecodesToTheSameUser() {
        assertThat(service.decode(service.issueAccessToken(USER))).isEqualTo(USER);
    }

    @Test
    void issuedTokenCarriesTheAgreedClaims() throws Exception {
        JWTClaimsSet claims = SignedJWT.parse(service.issueAccessToken(USER)).getJWTClaimsSet();

        assertThat(claims.getIssuer()).isEqualTo("hotspot-tracker");
        assertThat(claims.getAudience()).containsExactly("hotspot-tracker-api");
        assertThat(claims.getStringClaim("typ")).isEqualTo("access");
        assertThat(claims.getStringListClaim("roles")).containsExactly("ANALYST");
        assertThat(claims.getLongClaim("ver")).isEqualTo(3L);
        assertThat(claims.getSubject()).isEqualTo(USER.id().toString());
        assertThat(Duration.between(
                        claims.getIssueTime().toInstant(),
                        claims.getExpirationTime().toInstant()))
                .isEqualTo(Duration.ofMinutes(15));
    }

    @ParameterizedTest
    @ValueSource(strings = {"", "   ", "not-a-jwt", "a.b.c"})
    void blankOrMalformedTokenIsInvalid(String token) {
        assertInvalid(token);
    }

    @Test
    void nullTokenIsInvalid() {
        assertInvalid(null);
    }

    @Test
    void tokenSignedWithAnotherKeyIsInvalid() {
        NimbusJwtService other =
                new NimbusJwtService(new RsaJwtKeyProvider(new JwtProperties()), new JwtProperties(), users);

        assertInvalid(other.issueAccessToken(USER));
    }

    @Test
    void tokenOfAnotherIssuerIsInvalid() {
        JwtProperties foreign = new JwtProperties();
        foreign.setIssuer("someone-else");

        assertInvalid(new NimbusJwtService(keys, foreign, users).issueAccessToken(USER));
    }

    @Test
    void tokenForAnotherAudienceIsInvalid() {
        JwtProperties foreign = new JwtProperties();
        foreign.setAudience("another-api");

        assertInvalid(new NimbusJwtService(keys, foreign, users).issueAccessToken(USER));
    }

    @Test
    void expiredTokenIsReportedAsExpired() {
        JwtProperties shortLived = new JwtProperties();
        shortLived.setAccessTtl(Duration.ofMinutes(-1));
        String token = new NimbusJwtService(keys, shortLived, users).issueAccessToken(USER);

        assertThatThrownBy(() -> service.decode(token)).isInstanceOfSatisfying(ApiException.class, ex -> {
            assertThat(ex.getStatus()).isEqualTo(401);
            assertThat(ex.getCode()).isEqualTo(ErrorCode.TOKEN_EXPIRED);
        });
    }

    @Test
    void tokenWithoutAudienceIsInvalid() throws JOSEException {
        assertInvalid(sign(claims -> claims.audience((String) null)));
    }

    @Test
    void tokenWithoutExpiryIsInvalid() throws JOSEException {
        assertInvalid(sign(claims -> claims.expirationTime(null)));
    }

    @ParameterizedTest
    @ValueSource(strings = {"refresh", "id", ""})
    void tokenOfAnotherTypeIsInvalid(String type) throws JOSEException {
        assertInvalid(sign(claims -> claims.claim("typ", type)));
    }

    @ParameterizedTest
    @ValueSource(strings = {"ver", "email", "roles", "typ"})
    void tokenWithoutARequiredClaimIsInvalid(String claim) throws JOSEException {
        assertInvalid(sign(claims -> claims.claim(claim, null)));
    }

    @Test
    void tokenWithAnEmptyRoleListIsInvalid() throws JOSEException {
        assertInvalid(sign(claims -> claims.claim("roles", List.of())));
    }

    @Test
    void tokenWithoutSubjectIsInvalid() throws JOSEException {
        assertInvalid(sign(claims -> claims.subject(null)));
    }

    @Test
    void tokenWithAnUnknownRoleIsInvalid() throws JOSEException {
        assertInvalid(sign(claims -> claims.claim("roles", List.of("ROOT"))));
    }

    @Test
    void tokenWhoseSubjectIsNotAUserIdIsInvalid() throws JOSEException {
        assertInvalid(sign(claims -> claims.subject("admin")));
    }

    @Test
    void tokenWithAVersionThatIsNotANumberIsInvalid() throws JOSEException {
        assertInvalid(sign(claims -> claims.claim("ver", "three")));
    }

    @Test
    void tokenWithRolesThatAreNotAListIsInvalid() throws JOSEException {
        assertInvalid(sign(claims -> claims.claim("roles", 42)));
    }

    /** A token signed with a shared secret (HS256) must not pass the RS256 check. */
    @Test
    void tokenSignedWithAnHmacSecretIsInvalid() throws JOSEException {
        SignedJWT jwt =
                new SignedJWT(new JWSHeader(JWSAlgorithm.HS256), validClaims().build());
        jwt.sign(new MACSigner(new byte[32]));

        assertInvalid(jwt.serialize());
    }

    /** An unsigned token ("alg": "none") must not be accepted. */
    @Test
    void unsignedTokenIsInvalid() {
        assertInvalid(new PlainJWT(validClaims().build()).serialize());
    }

    @Test
    void versionMatchesOnlyForAnEnabledUserWithTheSameVersion() {
        assertThat(service.verifyTokenVersion(USER)).as("unknown user").isFalse();

        AppUser stored = new AppUser();
        stored.setId(USER.id());
        stored.setEnabled(true);
        stored.setTokenVersion(3);
        when(users.findById(USER.id())).thenReturn(Optional.of(stored));
        assertThat(service.verifyTokenVersion(USER)).as("same version").isTrue();

        stored.setTokenVersion(4);
        assertThat(service.verifyTokenVersion(USER))
                .as("role changed since the token")
                .isFalse();

        stored.setTokenVersion(3);
        stored.setEnabled(false);
        assertThat(service.verifyTokenVersion(USER)).as("disabled user").isFalse();
    }

    private void assertInvalid(String token) {
        assertThatThrownBy(() -> service.decode(token)).isInstanceOfSatisfying(ApiException.class, ex -> {
            assertThat(ex.getStatus()).isEqualTo(401);
            assertThat(ex.getCode()).isEqualTo(ErrorCode.INVALID_TOKEN);
        });
    }

    /** A token signed with the service's own key: valid claims, changed by {@code change}. */
    private String sign(UnaryOperator<JWTClaimsSet.Builder> change) throws JOSEException {
        SignedJWT jwt = new SignedJWT(
                new JWSHeader(JWSAlgorithm.RS256), change.apply(validClaims()).build());
        jwt.sign(new RSASSASigner((RSAPrivateKey) keys.privateKey()));
        return jwt.serialize();
    }

    /** Claims of a valid access token of {@link #USER}. */
    private static JWTClaimsSet.Builder validClaims() {
        Instant now = Instant.now();
        return new JWTClaimsSet.Builder()
                .subject(USER.id().toString())
                .issuer("hotspot-tracker")
                .audience("hotspot-tracker-api")
                .issueTime(Date.from(now))
                .expirationTime(Date.from(now.plus(Duration.ofMinutes(15))))
                .claim("email", USER.email())
                .claim("roles", List.of(USER.role().name()))
                .claim("ver", USER.tokenVersion())
                .claim("typ", "access");
    }
}
