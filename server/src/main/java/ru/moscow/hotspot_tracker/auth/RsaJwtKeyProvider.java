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
 * RSA-ключи для подписи access-токенов (FR-AUTH-02).
 *
 * <p>Если ключи не заданы в конфигурации, приложение генерирует временную
 * пару на время работы. Это удобно для разработки, но после перезапуска
 * ранее выданные токены станут недействительными, поэтому на стенде
 * ключи нужно передавать через конфигурацию.
 */
@Component
public class RsaJwtKeyProvider implements JwtKeyProvider {

    private static final Logger log = LoggerFactory.getLogger(RsaJwtKeyProvider.class);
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
            log.warn("JWT keys are not configured; generated an ephemeral RSA key pair. "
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

    /** Читает закрытый ключ из PEM с телом PKCS#8. */
    private static PrivateKey readPrivateKey(String pem) {
        try {
            byte[] der = decodePem(pem);
            return KeyFactory.getInstance("RSA").generatePrivate(new PKCS8EncodedKeySpec(der));
        } catch (GeneralSecurityException ex) {
            throw new IllegalStateException("Could not read app.jwt.private-key", ex);
        }
    }

    /** Читает открытый ключ из PEM с телом X.509 SubjectPublicKeyInfo. */
    private static PublicKey readPublicKey(String pem) {
        try {
            byte[] der = decodePem(pem);
            return KeyFactory.getInstance("RSA").generatePublic(new X509EncodedKeySpec(der));
        } catch (GeneralSecurityException ex) {
            throw new IllegalStateException("Could not read app.jwt.public-key", ex);
        }
    }

    /** Убирает PEM-заголовки и пробелы, оставляя только Base64-тело. */
    private static byte[] decodePem(String pem) {
        String base64 = pem
                .replaceAll("-----[^-]+-----", "")
                .replaceAll("\\s", "");
        return Base64.getDecoder().decode(base64);
    }

    /** Создаёт временную пару RSA-2048. */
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
