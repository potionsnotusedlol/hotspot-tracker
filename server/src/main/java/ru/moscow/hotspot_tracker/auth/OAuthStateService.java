package ru.moscow.hotspot_tracker.auth;

import java.time.Duration;
import java.time.Instant;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;

/** Stores pending authorizations and commits consumption before the provider is called. */
@Service
public class OAuthStateService {

    static final Duration STATE_TTL = Duration.ofMinutes(10);

    private final OAuthStateRepository states;
    private final TokenGenerator tokens;

    public OAuthStateService(OAuthStateRepository states, TokenGenerator tokens) {
        this.states = states;
        this.tokens = tokens;
    }

    @Transactional
    public OAuthState create(String provider) {
        OAuthState row = new OAuthState();
        row.setState(tokens.generate());
        row.setProvider(provider);
        row.setCodeVerifier(tokens.generate());
        row.setExpiresAt(Instant.now().plus(STATE_TTL));
        return states.save(row);
    }

    @Transactional
    public String consume(String provider, String state) {
        OAuthState stored = states.findForConsumption(state, provider)
                .filter(row -> row.getExpiresAt().isAfter(Instant.now()))
                .orElseThrow(OAuthStateService::invalidState);
        states.delete(stored);
        return stored.getCodeVerifier();
    }

    static ApiException invalidState() {
        return new ApiException(401, ErrorCode.INVALID_OAUTH_STATE, "OAuth state is invalid.");
    }
}
