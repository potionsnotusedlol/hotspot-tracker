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
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.List;

/**
 * Восстанавливает пользователя из Bearer access-токена (FR-AUTH-04).
 *
 * <p>В SecurityContext попадает {@link AuthenticatedUser} и authority
 * {@code ROLE_<роль>}. Так работают и URL-правила, и {@code @PreAuthorize}.
 * Токен с неверной подписью, сроком или версией сразу даёт 401, даже если
 * endpoint публичный: клиент должен обновить токен.
 */
@Component
public class JwtAuthenticationFilter extends OncePerRequestFilter {

    private static final String BEARER_PREFIX = "Bearer ";
    private static final String PROBLEM_JSON = "application/problem+json";

    private final JwtService jwtService;

    public JwtAuthenticationFilter(JwtService jwtService) {
        this.jwtService = jwtService;
    }

    @Override
    protected void doFilterInternal(HttpServletRequest request,
                                    HttpServletResponse response,
                                    FilterChain filterChain) throws ServletException, IOException {
        String header = request.getHeader(HttpHeaders.AUTHORIZATION);
        if (header == null || !header.startsWith(BEARER_PREFIX)) {
            filterChain.doFilter(request, response);
            return;
        }

        String accessToken = header.substring(BEARER_PREFIX.length());
        try {
            AuthenticatedUser user = jwtService.decode(accessToken);
            if (!jwtService.verifyTokenVersion(user)) {
                throw new ApiException(401, ErrorCode.INVALID_TOKEN, "Access token is invalid.");
            }
            if (SecurityContextHolder.getContext().getAuthentication() == null) {
                var authentication = new UsernamePasswordAuthenticationToken(
                        user,
                        null,
                        List.of(new SimpleGrantedAuthority("ROLE_" + user.role().name())));
                authentication.setDetails(new WebAuthenticationDetailsSource().buildDetails(request));
                SecurityContextHolder.getContext().setAuthentication(authentication);
            }
            filterChain.doFilter(request, response);
        } catch (ApiException ex) {
            SecurityContextHolder.clearContext();
            writeUnauthorized(response, ex.getCode());
        }
    }

    /** Отдаёт problem+json, чтобы ошибка авторизации совпадала с остальным API. */
    private static void writeUnauthorized(HttpServletResponse response, ErrorCode code) throws IOException {
        response.setStatus(HttpServletResponse.SC_UNAUTHORIZED);
        response.setContentType(PROBLEM_JSON);
        response.setCharacterEncoding(StandardCharsets.UTF_8.name());
        response.getWriter().write("""
                {"type":"/problems/token-invalid","title":"Access token is invalid",\
                "status":401,"code":"%s"}""".formatted(code.name()));
    }
}
