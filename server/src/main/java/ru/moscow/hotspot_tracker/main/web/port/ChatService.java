package ru.moscow.hotspot_tracker.main.web.port;

/** Chat bot on Spring AI (FR-CHAT). Owner: #7. The web passes the message on and shows the reply. */
// A service port, not a lambda target: it gets more methods together with its implementation
@SuppressWarnings("PMD.ImplicitFunctionalInterface")
public interface ChatService {

    String reply(String userEmail, String message);
}
