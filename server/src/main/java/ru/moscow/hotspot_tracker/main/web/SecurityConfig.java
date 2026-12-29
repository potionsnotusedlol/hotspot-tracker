package ru.moscow.hotspot_tracker.main.web;

import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.core.annotation.Order;
import org.springframework.security.config.annotation.web.builders.HttpSecurity;
import org.springframework.security.config.annotation.web.configuration.EnableWebSecurity;
import org.springframework.security.web.SecurityFilterChain;

/**
 * Web access rules (FR-AUTH-04, FR-WEB-07). The catalog and statistics are public,
 * reports and chat require sign-in, the admin panel requires the ADMIN role only.
 */
@Configuration("webSecurityConfig")
@EnableWebSecurity
class SecurityConfig {

    /**
     * CSP policy. Scripts and styles only from our own domain: inline code is forbidden.
     * Map tiles come from OpenStreetMap.
     */
    private static final String CONTENT_SECURITY_POLICY = String.join(
            "; ",
            "default-src 'self'",
            "script-src 'self'",
            "style-src 'self'",
            "img-src 'self' data: https://*.tile.openstreetmap.org",
            "connect-src 'self'",
            "font-src 'self'",
            "object-src 'none'",
            "base-uri 'self'",
            "form-action 'self'",
            "frame-ancestors 'none'");

    /**
     * Web filter chain. Paths /api/** are served by a separate API chain, which runs first.
     * Password hashing is defined by the security module; there is no separate PasswordEncoder here.
     */
    @Bean
    @Order(2)
    SecurityFilterChain webSecurity(HttpSecurity http) throws Exception {
        http.securityMatcher(request -> !request.getRequestURI().startsWith("/api/"))
                .authorizeHttpRequests(auth -> auth.requestMatchers(
                                "/",
                                "/catalog",
                                "/catalog/rows",
                                "/catalog/districts",
                                "/access-points/**",
                                "/map",
                                "/map/points",
                                "/stats",
                                "/stats/**",
                                "/login",
                                "/register",
                                "/css/**",
                                "/js/**",
                                "/webjars/**",
                                "/error",
                                "/actuator/health",
                                "/actuator/health/**")
                        .permitAll()
                        .requestMatchers("/admin/**")
                        .hasRole("ADMIN")
                        .anyRequest()
                        .authenticated())
                .formLogin(form ->
                        form.loginPage("/login").defaultSuccessUrl("/", false).failureUrl("/login?error"))
                .logout(logout -> logout.logoutSuccessUrl("/"))
                .headers(headers -> headers.contentSecurityPolicy(csp -> csp.policyDirectives(CONTENT_SECURITY_POLICY))
                        .httpStrictTransportSecurity(
                                hsts -> hsts.includeSubDomains(true).maxAgeInSeconds(31_536_000)));
        return http.build();
    }
}
