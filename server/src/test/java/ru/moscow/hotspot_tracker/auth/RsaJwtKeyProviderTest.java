package ru.moscow.hotspot_tracker.auth;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatIllegalStateException;

import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.NoSuchAlgorithmException;
import java.security.interfaces.RSAPublicKey;
import java.util.Base64;
import org.junit.jupiter.api.Test;

/**
 * RSA keys for access tokens (FR-AUTH-02).
 *
 * <p>Contract from {@link RsaJwtKeyProvider} and {@link JwtProperties}: on the stand the keys come from
 * {@code JWT_PRIVATE_KEY} and {@code JWT_PUBLIC_KEY} as PEM (PKCS#8 and X.509); both must be set together; a key
 * that can't be read stops the start; without keys a temporary RSA-2048 pair is generated.
 */
class RsaJwtKeyProviderTest {

    @Test
    void configuredPemPairIsUsed() throws NoSuchAlgorithmException {
        KeyPair pair = rsaPair();

        RsaJwtKeyProvider provider = new RsaJwtKeyProvider(properties(
                pem("PRIVATE KEY", pair.getPrivate().getEncoded()),
                pem("PUBLIC KEY", pair.getPublic().getEncoded())));

        assertThat(provider.privateKey().getEncoded())
                .isEqualTo(pair.getPrivate().getEncoded());
        assertThat(provider.publicKey().getEncoded()).isEqualTo(pair.getPublic().getEncoded());
    }

    @Test
    void pemBodyWithoutHeadersAndWithWindowsLineBreaksIsAccepted() throws NoSuchAlgorithmException {
        KeyPair pair = rsaPair();
        String privateBody =
                Base64.getMimeEncoder().encodeToString(pair.getPrivate().getEncoded());
        String publicBody =
                Base64.getMimeEncoder().encodeToString(pair.getPublic().getEncoded());

        RsaJwtKeyProvider provider = new RsaJwtKeyProvider(properties(privateBody, publicBody));

        assertThat(provider.publicKey().getEncoded()).isEqualTo(pair.getPublic().getEncoded());
    }

    @Test
    void onlyOneConfiguredKeyStopsTheStart() throws NoSuchAlgorithmException {
        KeyPair pair = rsaPair();
        String privatePem = pem("PRIVATE KEY", pair.getPrivate().getEncoded());
        String publicPem = pem("PUBLIC KEY", pair.getPublic().getEncoded());

        assertThatIllegalStateException()
                .isThrownBy(() -> new RsaJwtKeyProvider(properties(privatePem, null)))
                .withMessageContaining("app.jwt.private-key")
                .withMessageContaining("app.jwt.public-key");
        assertThatIllegalStateException().isThrownBy(() -> new RsaJwtKeyProvider(properties(" ", publicPem)));
    }

    @Test
    void unreadablePrivateKeyStopsTheStart() throws NoSuchAlgorithmException {
        KeyPair pair = rsaPair();
        String notAKey = pem("PRIVATE KEY", new byte[] {1, 2, 3, 4});

        assertThatIllegalStateException()
                .isThrownBy(() -> new RsaJwtKeyProvider(
                        properties(notAKey, pem("PUBLIC KEY", pair.getPublic().getEncoded()))))
                .withMessageContaining("app.jwt.private-key");
    }

    @Test
    void unreadablePublicKeyStopsTheStart() throws NoSuchAlgorithmException {
        KeyPair pair = rsaPair();
        String notAKey = pem("PUBLIC KEY", new byte[] {1, 2, 3, 4});

        assertThatIllegalStateException()
                .isThrownBy(() -> new RsaJwtKeyProvider(
                        properties(pem("PRIVATE KEY", pair.getPrivate().getEncoded()), notAKey)))
                .withMessageContaining("app.jwt.public-key");
    }

    @Test
    void withoutKeysATemporaryRsa2048PairIsGeneratedForEachStart() {
        RsaJwtKeyProvider first = new RsaJwtKeyProvider(properties(null, null));
        RsaJwtKeyProvider second = new RsaJwtKeyProvider(properties("", ""));

        assertThat(first.publicKey()).isInstanceOf(RSAPublicKey.class);
        assertThat(((RSAPublicKey) first.publicKey()).getModulus().bitLength()).isEqualTo(2048);
        assertThat(first.privateKey()).isNotNull();
        assertThat(first.publicKey().getEncoded())
                .isNotEqualTo(second.publicKey().getEncoded());
    }

    private static JwtProperties properties(String privateKey, String publicKey) {
        JwtProperties properties = new JwtProperties();
        properties.setPrivateKey(privateKey);
        properties.setPublicKey(publicKey);
        return properties;
    }

    private static KeyPair rsaPair() throws NoSuchAlgorithmException {
        KeyPairGenerator generator = KeyPairGenerator.getInstance("RSA");
        generator.initialize(2048);
        return generator.generateKeyPair();
    }

    /** PEM text with 64-character lines and CRLF, as it often comes from a Windows editor or a secret store. */
    private static String pem(String type, byte[] der) {
        String body = Base64.getMimeEncoder(64, "\r\n".getBytes(java.nio.charset.StandardCharsets.US_ASCII))
                .encodeToString(der);
        return "-----BEGIN " + type + "-----\r\n" + body + "\r\n-----END " + type + "-----\r\n";
    }
}
