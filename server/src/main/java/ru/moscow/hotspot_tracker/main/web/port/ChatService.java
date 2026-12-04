package ru.moscow.hotspot_tracker.main.web.port;

/** Chat bot on Spring AI (FR-CHAT). Owner: #7. The web passes the message on and shows the reply. */
public interface ChatService {

    String reply(String userEmail, String message);
}
