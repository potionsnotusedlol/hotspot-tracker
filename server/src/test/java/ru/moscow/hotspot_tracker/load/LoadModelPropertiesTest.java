package ru.moscow.hotspot_tracker.load;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;

import java.io.IOException;
import org.junit.jupiter.api.Test;
import org.springframework.boot.context.properties.bind.Binder;
import org.springframework.boot.context.properties.source.ConfigurationPropertySources;
import org.springframework.boot.env.YamlPropertySourceLoader;
import org.springframework.core.io.ClassPathResource;
import ru.moscow.hotspot_tracker.domain.TransportType;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;

class LoadModelPropertiesTest {

    @Test
    void theConfigurationHoldsUsableDefaults() throws IOException {
        var sources = new YamlPropertySourceLoader().load("application", new ClassPathResource("application.yaml"));
        LoadModelProperties properties = new Binder(ConfigurationPropertySources.from(sources))
                .bind("app.load", LoadModelProperties.class)
                .get();

        properties.afterPropertiesSet();

        ModelParamValues values = properties.getDefaults();
        assertThat(values.houseRadius()).isEqualTo(300);
        assertThat(values.stopRadius()).isEqualTo(300);
        assertThat(values.minDistance()).isEqualTo(10);
        assertThat(values.residentShare().weekday()).hasSize(24).element(19).isEqualTo(0.02);
        assertThat(values.transitShare().weekend()).hasSize(24).element(9).isEqualTo(0.005);
        assertThat(values.dailyFlow())
                .containsOnlyKeys(TransportType.values())
                .containsEntry(TransportType.ELECTRIC_BUS, 300)
                .containsEntry(TransportType.METRO, 5000);
        assertThat(values.lowQuantile()).isEqualTo(0.33);
        assertThat(values.mediumQuantile()).isEqualTo(0.66);
    }

    @Test
    void refusesToStartWithoutDefaults() {
        assertThatThrownBy(() -> new LoadModelProperties().afterPropertiesSet())
                .isInstanceOf(IllegalStateException.class)
                .hasMessageContaining("not set");
    }

    @Test
    void refusesToStartWithDefaultsOutOfBounds() {
        LoadModelProperties properties = new LoadModelProperties();
        properties.setDefaults(new ModelParamValues(1, 300, 1, null, null, null, 0.33, 0.66));

        assertThatThrownBy(properties::afterPropertiesSet)
                .isInstanceOf(IllegalStateException.class)
                .hasMessageContaining("houseRadius");
    }
}
