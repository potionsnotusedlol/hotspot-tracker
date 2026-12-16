package ru.moscow.hotspot_tracker.auth;

import jakarta.servlet.http.HttpServletResponse;
import org.springframework.http.HttpHeaders;
import org.springframework.http.ResponseCookie;
import org.springframework.web.bind.annotation.CookieValue;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.auth.dto.OAuthStartResponse;

import java.time.Duration;

/**
 * OAuth 2.0 / OIDC login for Google and Yandex ID (FR-AUTH-03).
 */
@RestController
@RequestMapping("/api/v1/auth/oauth")
public class OAuthController {

    private final OAuthLoginService oauth;

    public OAuthController(OAuthLoginService oauth) {
        this.oauth = oauth;
    }

    /**
     * Stores the state in an HttpOnly cookie so only the browser that started
     * the flow can complete it. The query parameter alone is not enough:
     * someone else could hand their callback to this browser.
     */
    @GetMapping("/{provider}/start")
    public OAuthStartResponse start(@PathVariable String provider, HttpServletResponse response) {
        OAuthStartResponse body = oauth.start(provider);
        ResponseCookie cookie = ResponseCookie.from(STATE_COOKIE, body.state())
                .httpOnly(true)
                .path("/api/v1/auth/oauth")
                .maxAge(Duration.ofMinutes(10))
                .sameSite("Lax")
                .build();
        response.addHeader(HttpHeaders.SET_COOKIE, cookie.toString());
        return body;
    }

    @GetMapping("/{provider}/callback")
    public LoginResponse callback(@PathVariable String provider,
                                  @RequestParam(required = false) String code,
                                  @RequestParam(required = false) String state,
                                  @CookieValue(name = STATE_COOKIE, required = false) String cookieState) {
        return oauth.callback(provider, code, state, cookieState);
    }

    private static final String STATE_COOKIE = "oauth_state";
}
