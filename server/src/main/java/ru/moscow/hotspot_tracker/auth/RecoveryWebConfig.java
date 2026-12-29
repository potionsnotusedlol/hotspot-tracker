package ru.moscow.hotspot_tracker.auth;

import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.http.HttpMethod;
import org.springframework.web.servlet.HandlerInterceptor;
import org.springframework.web.servlet.HandlerMapping;
import org.springframework.web.servlet.config.annotation.InterceptorRegistry;
import org.springframework.web.servlet.config.annotation.WebMvcConfigurer;

/** Counts recovery requests before reading the body, even if the body is invalid. */
@Configuration(proxyBeanMethods = false)
public class RecoveryWebConfig {

    @Bean
    WebMvcConfigurer recoveryRateLimits(RecoveryIpLimiter limiter) {
        return new WebMvcConfigurer() {
            @Override
            public void addInterceptors(InterceptorRegistry registry) {
                registry.addInterceptor(new HandlerInterceptor() {
                            @Override
                            public boolean preHandle(
                                    HttpServletRequest request, HttpServletResponse response, Object handler) {
                                if (HttpMethod.POST.matches(request.getMethod())) {
                                    String path = String.valueOf(
                                            request.getAttribute(HandlerMapping.BEST_MATCHING_PATTERN_ATTRIBUTE));
                                    // Forwarded headers are not accepted here. Only the server may resolve a trusted
                                    // proxy.
                                    limiter.check(path, request.getRemoteAddr());
                                }
                                return true;
                            }
                        })
                        .addPathPatterns(
                                RecoveryIpLimiter.VERIFY_PATH,
                                RecoveryIpLimiter.FORGOT_PATH,
                                RecoveryIpLimiter.RESET_PATH);
            }
        };
    }
}
