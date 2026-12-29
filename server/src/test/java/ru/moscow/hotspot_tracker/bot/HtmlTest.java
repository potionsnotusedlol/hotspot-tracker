package ru.moscow.hotspot_tracker.bot;

import static org.assertj.core.api.Assertions.assertThat;

import org.junit.jupiter.api.Test;

class HtmlTest {

    @Test
    void escapesWhatTelegramWouldReadAsMarkup() {
        assertThat(Html.escape("<b>Кафе \"Мир\" & Ко</b>"))
                .isEqualTo("&lt;b&gt;Кафе &quot;Мир&quot; &amp; Ко&lt;/b&gt;");
    }
}
