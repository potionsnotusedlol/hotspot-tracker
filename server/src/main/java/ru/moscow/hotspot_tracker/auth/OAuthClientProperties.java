package ru.moscow.hotspot_tracker.auth;

import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.stereotype.Component;

/**
 * Client credentials for Google and Yandex ID (FR-AUTH-03).
 * Empty values mean the provider is not configured. Secrets come from the environment.
 */
@Component
@ConfigurationProperties(prefix = "app.oauth")
public class OAuthClientProperties {

    private Registration google = new Registration();
    private Registration yandex = new Registration();

    public Registration getGoogle() {
        return google;
    }

    public void setGoogle(Registration google) {
        this.google = google;
    }

    public Registration getYandex() {
        return yandex;
    }

    public void setYandex(Registration yandex) {
        this.yandex = yandex;
    }

    public static class Registration {
        private String clientId = "";
        private String clientSecret = "";
        private String redirectUri = "";

        public String getClientId() {
            return clientId;
        }

        public void setClientId(String clientId) {
            this.clientId = clientId;
        }

        public String getClientSecret() {
            return clientSecret;
        }

        public void setClientSecret(String clientSecret) {
            this.clientSecret = clientSecret;
        }

        public String getRedirectUri() {
            return redirectUri;
        }

        public void setRedirectUri(String redirectUri) {
            this.redirectUri = redirectUri;
        }

        public boolean isConfigured() {
            return clientId != null
                    && !clientId.isBlank()
                    && clientSecret != null
                    && !clientSecret.isBlank()
                    && redirectUri != null
                    && !redirectUri.isBlank();
        }
    }
}
