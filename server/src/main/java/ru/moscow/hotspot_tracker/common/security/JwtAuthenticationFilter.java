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
 * Restores the user from the Bearer access token (FR-AUTH-04).
 *
 * <p>The SecurityContext receives an {@link AuthenticatedUser} and the authority
 * {@code ROLE_<role>}. This drives both URL rules and {@code @PreAuthorize}.
 *
 * <p>An invalid token does not abort the request: the context simply stays
 * empty. Protected endpoints respond with 401 through the entry point, while public
 * ones (login, refresh, logout) remain reachable even with an expired
 * access token — otherwise the client could not refresh the session.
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

    /** Validates the token and populates the context if it is valid. */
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
