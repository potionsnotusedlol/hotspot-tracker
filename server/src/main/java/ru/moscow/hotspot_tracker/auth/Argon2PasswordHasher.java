package ru.moscow.hotspot_tracker.auth;

import org.springframework.security.crypto.argon2.Argon2PasswordEncoder;
import org.springframework.stereotype.Component;

/**
 * Хэширование паролей алгоритмом Argon2id (FR-AUTH-01).
 *
 * <p>Параметры выбраны по рекомендациям OWASP: 19 MiB памяти,
 * 2 итерации, 1 поток, соль 16 байт и хэш 32 байта.
 * Итоговая строка имеет стандартный вид {@code $argon2id$v=19$m=19456,t=2,p=1$...}
 * и помещается в колонку {@code app_user.password_hash} длиной 255 символов.
 */
@Component
public class Argon2PasswordHasher implements PasswordHasher {

    private static final int SALT_LENGTH = 16;
    private static final int HASH_LENGTH = 32;
    private static final int PARALLELISM = 1;
    private static final int MEMORY_KIB = 19 * 1024;
    private static final int ITERATIONS = 2;

    private final Argon2PasswordEncoder encoder =
            new Argon2PasswordEncoder(SALT_LENGTH, HASH_LENGTH, PARALLELISM, MEMORY_KIB, ITERATIONS);

    /**
     * Возвращает новый Argon2id-хэш с случайной солью.
     */
    @Override
    public String hash(String rawPassword) {
        return encoder.encode(rawPassword);
    }

    /**
     * Сравнивает пароль с хэшем за постоянное время.
     * Повреждённый или чужой формат хэша считается несовпадением, а не ошибкой сервера.
     */
    @Override
    public boolean matches(String rawPassword, String passwordHash) {
        if (rawPassword == null || passwordHash == null) {
            return false;
        }
        try {
            return encoder.matches(rawPassword, passwordHash);
        } catch (IllegalArgumentException ex) {
            return false;
        }
    }
}
