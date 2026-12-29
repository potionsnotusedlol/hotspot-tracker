package ru.moscow.hotspot_tracker.bot;

import org.telegram.telegrambots.meta.api.objects.Update;
import tools.jackson.databind.json.JsonMapper;

/** Updates as Telegram sends them. */
final class TelegramUpdates {

    private static final JsonMapper JSON = JsonMapper.builder().build();

    private TelegramUpdates() {}

    static Update text(String chatType, String text) {
        return read("""
                {"update_id": 1, "message": {"message_id": 1, "date": 0,
                 "chat": {"id": 5, "type": "%s"}, "text": %s}}
                """.formatted(chatType, JSON.writeValueAsString(text)));
    }

    static Update photo() {
        return read("""
                {"update_id": 1, "message": {"message_id": 1, "date": 0, "chat": {"id": 5, "type": "private"},
                 "photo": [{"file_id": "a", "file_unique_id": "b", "width": 1, "height": 1}]}}
                """);
    }

    static Update read(String json) {
        return JSON.readValue(json, Update.class);
    }
}
