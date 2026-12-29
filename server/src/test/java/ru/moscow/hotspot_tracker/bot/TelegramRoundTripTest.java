package ru.moscow.hotspot_tracker.bot;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.catchThrowable;

import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.time.Clock;
import java.time.Duration;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import org.assertj.core.util.Throwables;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.springframework.boot.test.system.CapturedOutput;
import org.springframework.boot.test.system.OutputCaptureExtension;
import org.telegram.telegrambots.client.okhttp.OkHttpTelegramClient;
import org.telegram.telegrambots.longpolling.TelegramBotsLongPollingApplication;
import org.telegram.telegrambots.longpolling.util.DefaultGetUpdatesGenerator;
import org.telegram.telegrambots.meta.TelegramUrl;

/** The real library against a local server that plays Telegram: no network and no real token. */
@ExtendWith(OutputCaptureExtension.class)
class TelegramRoundTripTest {

    private static final String TOKEN = "123456:secret-token-of-the-test";
    private static final String OK_TRUE = "{\"ok\": true, \"result\": true}";
    private static final String REFUSED = "{\"ok\": false, \"error_code\": 401, \"description\": \"Unauthorized\"}";

    private final BlockingQueue<String> sent = new LinkedBlockingQueue<>();
    private final AtomicInteger polls = new AtomicInteger();
    private volatile boolean telegramIsBroken;

    private HttpServer server;
    private TelegramUrl url;
    private final TelegramBotsLongPollingApplication telegramBots = new TelegramBotsLongPollingApplication();

    @BeforeEach
    void startTelegram() throws IOException {
        server = HttpServer.create(new InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0);
        server.createContext("/", this::answer);
        server.start();
        url = new TelegramUrl("http", "127.0.0.1", server.getAddress().getPort(), false);
    }

    @AfterEach
    void stop() throws Exception {
        telegramBots.close();
        server.stop(0);
    }

    @Test
    void aStartMessageIsAnsweredThroughTelegram() throws Exception {
        register();

        String body = sent.poll(10, TimeUnit.SECONDS);

        assertThat(body).contains("\"chat_id\":\"5\"", "LineAccess", "\"parse_mode\":\"html\"");
    }

    @Test
    void failuresOfTelegramKeepTheTokenOutOfTheLog(CapturedOutput output) throws Exception {
        telegramIsBroken = true;
        register();

        // The first poll is cut off without a response, the next ones are refused
        long deadline = System.nanoTime() + Duration.ofSeconds(20).toNanos();
        while (polls.get() < 3 && System.nanoTime() < deadline) {
            Thread.sleep(100);
        }
        telegramBots.close();

        assertThat(polls.get()).isGreaterThanOrEqualTo(3);
        assertThat(output).contains("GetUpdates").doesNotContain(TOKEN);
    }

    @Test
    void aRefusedTokenFailsTheRegistrationWithoutShowingIt() {
        server.removeContext("/");
        server.createContext("/", exchange -> respond(exchange, 401, REFUSED));

        Throwable failure = catchThrowable(this::register);

        assertThat(failure).isNotNull();
        assertThat(Throwables.getStackTrace(failure)).doesNotContain(TOKEN);
    }

    private void register() throws Exception {
        LongPollingBot bot = new LongPollingBot(
                new UpdateRouter(List.of(new StartCommand()), new ChatRateLimiter(20, Clock.systemUTC())),
                new OkHttpTelegramClient(TOKEN, url));
        telegramBots.registerBot(TOKEN, () -> url, new DefaultGetUpdatesGenerator(), bot);
    }

    private void answer(HttpExchange exchange) throws IOException {
        String path = exchange.getRequestURI().getPath();
        assertThat(path).startsWith("/bot" + TOKEN + "/");
        String method = path.substring(path.lastIndexOf('/') + 1).toLowerCase(Locale.ROOT);
        switch (method) {
            case "deletewebhook" -> respond(exchange, 200, OK_TRUE);
            case "getupdates" -> poll(exchange);
            case "sendmessage" -> {
                sent.add(new String(exchange.getRequestBody().readAllBytes(), StandardCharsets.UTF_8));
                respond(exchange, 200, """
                        {"ok": true, "result": {"message_id": 2, "date": 0, "chat": {"id": 5, "type": "private"}}}
                        """);
            }
            default -> respond(exchange, 404, "{}");
        }
    }

    private void poll(HttpExchange exchange) throws IOException {
        int number = polls.incrementAndGet();
        if (telegramIsBroken) {
            if (number == 1) {
                exchange.close();
            } else {
                respond(exchange, 401, REFUSED);
            }
            return;
        }
        if (number == 1) {
            respond(exchange, 200, """
                    {"ok": true, "result": [{"update_id": 1, "message": {"message_id": 1, "date": 0,
                     "chat": {"id": 5, "type": "private"}, "text": "/start"}}]}
                    """);
            return;
        }
        // The real Telegram holds an empty poll open
        try {
            Thread.sleep(200);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        respond(exchange, 200, "{\"ok\": true, \"result\": []}");
    }

    private static void respond(HttpExchange exchange, int status, String body) throws IOException {
        byte[] bytes = body.getBytes(StandardCharsets.UTF_8);
        exchange.getResponseHeaders().set("Content-Type", "application/json");
        exchange.sendResponseHeaders(status, bytes.length);
        exchange.getResponseBody().write(bytes);
        exchange.close();
    }
}
