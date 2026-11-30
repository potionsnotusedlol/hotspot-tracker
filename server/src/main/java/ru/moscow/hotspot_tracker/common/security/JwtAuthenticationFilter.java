package ru.moscow.hotspot_tracker.common.security;

import jakarta.servlet.FilterChain;
import jakarta.servlet.ServletException;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import org.springframework.http.HttpHeaders;
import org.springframework.security.authentication.UsernamePasswordAuthenticationToken;
import org.springframework.security.core.authority.SimpleGrantedAuthority;
import org.springframework.security.core.context.SecurityContextHolder;
import org.springframework.security.web.authentication.WebAuthenticationDetailsSource;
import org.springframework.stereotype.Component;
import org.springframework.web.filter.OncePerRequestFilter;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.auth.JwtService;
import ru.moscow.hotspot_tracker.common.error.ApiException;

import java.io.IOException;
import java.util.List;

/**
 * Восстанавливает пользователя из Bearer access-токена (FR-AUTH-04).
 *
 * <p>В SecurityContext попадает {@link AuthenticatedUser} и authority
 * {@code ROLE_<роль>}. Так работают и URL-правила, и {@code @PreAuthorize}.
 *
 * <p>Недействительный токен не обрывает запрос: контекст просто остаётся
 * пустым. Защищённые endpoint ответят 401 через entry point, а публичные
 * (login, refresh, logout) останутся доступны даже с просроченным
 * access-токеном — иначе клиент не смог бы обновить сессию.
 */
@Component
public class JwtAuthenticationFilter extends OncePerRequestFilter {

    private static final String BEARER_PREFIX = "Bearer ";

    private final JwtService jwtService;

    public JwtAuthenticationFilter(JwtService jwtService) {
        this.jwtService = jwtService;
    }

    @Override
    protected void doFilterInternal(HttpServletRequest request,
                                    HttpServletResponse response,
                                    FilterChain filterChain) throws ServletException, IOException {
        String header = request.getHeader(HttpHeaders.AUTHORIZATION);
        if (header != null && header.startsWith(BEARER_PREFIX)) {
            authenticate(request, header.substring(BEARER_PREFIX.length()));
        }
        filterChain.doFilter(request, response);
    }

    /** Проверяет токен и наполняет контекст, если он действителен. */
    private void authenticate(HttpServletRequest request, String accessToken) {
        try {
            AuthenticatedUser user = jwtService.decode(accessToken);
            if (!jwtService.verifyTokenVersion(user)) {
                SecurityContextHolder.clearContext();
                return;
            }
            if (SecurityContextHolder.getContext().getAuthentication() == null) {
                var authentication = new UsernamePasswordAuthenticationToken(
                        user,
                        null,
                        List.of(new SimpleGrantedAuthority("ROLE_" + user.role().name())));
                authentication.setDetails(new WebAuthenticationDetailsSource().buildDetails(request));
                SecurityContextHolder.getContext().setAuthentication(authentication);
            }
        } catch (ApiException ex) {
            SecurityContextHolder.clearContext();
        }
    }
}
