package ru.moscow.hotspot_tracker.auth;

import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.auth.dto.LoginResponse;
import ru.moscow.hotspot_tracker.auth.dto.OAuthStartResponse;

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

    @GetMapping("/{provider}/start")
    public OAuthStartResponse start(@PathVariable String provider) {
        return oauth.start(provider);
    }

    @GetMapping("/{provider}/callback")
    public LoginResponse callback(@PathVariable String provider,
                                  @RequestParam(required = false) String code,
                                  @RequestParam(required = false) String state) {
        return oauth.callback(provider, code, state);
    }
}
