package ru.moscow.hotspot_tracker.auth;

import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.stereotype.Component;
import org.springframework.util.StringUtils;

import java.security.GeneralSecurityException;
import java.security.KeyFactory;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.PrivateKey;
import java.security.PublicKey;
import java.security.spec.PKCS8EncodedKeySpec;
import java.security.spec.X509EncodedKeySpec;
import java.util.Base64;

/**
 * RSA keys for signing access tokens (FR-AUTH-02).
 *
 * <p>If no keys are configured, the application generates a temporary
 * pair at runtime. This is convenient for development, but after a restart
 * previously issued tokens become invalid, so keys must be supplied through
 * configuration in the staging environment.
 */
@Component
public class RsaJwtKeyProvider implements JwtKeyProvider {

    private static final Logger LOG = LoggerFactory.getLogger(RsaJwtKeyProvider.class);
    private static final int RSA_KEY_BITS = 2048;

    private final PrivateKey privateKey;
    private final PublicKey publicKey;

    public RsaJwtKeyProvider(JwtProperties properties) {
        boolean hasPrivate = StringUtils.hasText(properties.getPrivateKey());
        boolean hasPublic = StringUtils.hasText(properties.getPublicKey());

        if (hasPrivate && hasPublic) {
            this.privateKey = readPrivateKey(properties.getPrivateKey());
            this.publicKey = readPublicKey(properties.getPublicKey());
        } else if (hasPrivate || hasPublic) {
            throw new IllegalStateException(
                    "Both app.jwt.private-key and app.jwt.public-key must be configured together");
        } else {
            KeyPair pair = generateKeyPair();
            this.privateKey = pair.getPrivate();
            this.publicKey = pair.getPublic();
            LOG.warn("JWT keys are not configured; generated an ephemeral RSA key pair. "
                    + "Access tokens will not survive a restart.");
        }
    }

    @Override
    public PrivateKey privateKey() {
        return privateKey;
    }

    @Override
    public PublicKey publicKey() {
        return publicKey;
    }

    /** Reads a private key from PEM with a PKCS#8 body. */
    private static PrivateKey readPrivateKey(String pem) {
        try {
            byte[] der = decodePem(pem);
            return KeyFactory.getInstance("RSA").generatePrivate(new PKCS8EncodedKeySpec(der));
        } catch (GeneralSecurityException ex) {
            throw new IllegalStateException("Could not read app.jwt.private-key", ex);
        }
    }

    /** Reads a public key from PEM with an X.509 SubjectPublicKeyInfo body. */
    private static PublicKey readPublicKey(String pem) {
        try {
            byte[] der = decodePem(pem);
            return KeyFactory.getInstance("RSA").generatePublic(new X509EncodedKeySpec(der));
        } catch (GeneralSecurityException ex) {
            throw new IllegalStateException("Could not read app.jwt.public-key", ex);
        }
    }

    /** Strips PEM headers and whitespace, leaving only the Base64 body. */
    private static byte[] decodePem(String pem) {
        String base64 = pem
                .replaceAll("-----[^-]+-----", "")
                .replaceAll("\\s", "");
        return Base64.getDecoder().decode(base64);
    }

    /** Generates a temporary RSA-2048 pair. */
    private static KeyPair generateKeyPair() {
        try {
            KeyPairGenerator generator = KeyPairGenerator.getInstance("RSA");
            generator.initialize(RSA_KEY_BITS);
            return generator.generateKeyPair();
        } catch (GeneralSecurityException ex) {
            throw new IllegalStateException("Could not generate RSA key pair", ex);
        }
    }
}
