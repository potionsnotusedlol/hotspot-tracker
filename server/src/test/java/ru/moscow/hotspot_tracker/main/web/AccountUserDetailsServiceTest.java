package ru.moscow.hotspot_tracker.main.web;

import static org.assertj.core.api.Assertions.assertThat;
import static org.mockito.Mockito.mock;
import static org.mockito.Mockito.when;

import java.util.Optional;
import java.util.UUID;
import org.junit.jupiter.api.Test;
import org.springframework.security.core.userdetails.UserDetails;
import ru.moscow.hotspot_tracker.main.web.port.UserAccountService;
import ru.moscow.hotspot_tracker.main.web.port.UserAccountService.Credentials;
import ru.moscow.hotspot_tracker.user.Role;

class AccountUserDetailsServiceTest {

    private static final UUID ID = UUID.fromString("66666666-6666-6666-6666-666666666666");

    @Test
    void disabledAccountIsNotEnabledForSignIn() {
        UserAccountService accounts = mock(UserAccountService.class);
        when(accounts.findCredentials("off@example.com"))
                .thenReturn(Optional.of(new Credentials(ID, "off@example.com", "hash", Role.USER, false)));

        UserDetails details = new AccountUserDetailsService(accounts).loadUserByUsername("off@example.com");

        assertThat(details.isEnabled()).isFalse();
    }

    @Test
    void enabledAccountCanSignIn() {
        UserAccountService accounts = mock(UserAccountService.class);
        when(accounts.findCredentials("on@example.com"))
                .thenReturn(Optional.of(new Credentials(ID, "on@example.com", "hash", Role.ADMIN, true)));

        UserDetails details = new AccountUserDetailsService(accounts).loadUserByUsername("on@example.com");

        assertThat(details.isEnabled()).isTrue();
        assertThat(details.getAuthorities()).extracting(Object::toString).containsExactly("ROLE_ADMIN");
    }
}
