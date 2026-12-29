package ru.moscow.hotspot_tracker.bot;

/** Escaping for the HTML mode of Telegram. */
final class Html {

    private Html() {}

    static String escape(String text) {
        return text.replace("&", "&amp;")
                .replace("<", "&lt;")
                .replace(">", "&gt;")
                .replace("\"", "&quot;");
    }
}
