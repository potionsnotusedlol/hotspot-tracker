package ru.moscow.hotspot_tracker.load;

import java.util.Map;
import org.springframework.beans.factory.InitializingBean;
import org.springframework.boot.context.properties.ConfigurationProperties;
import org.springframework.stereotype.Component;
import ru.moscow.hotspot_tracker.load.dto.ModelParamValues;

/**
 * Values of the load model from the server configuration (FR-LOAD-04). They are in force until an ADMIN
 * changes the parameters. The application does not start with values out of bounds.
 */
@Component
@ConfigurationProperties(prefix = "app.load")
public class LoadModelProperties implements InitializingBean {

    private ModelParamValues defaults;

    public ModelParamValues getDefaults() {
        return defaults;
    }

    public void setDefaults(ModelParamValues defaults) {
        this.defaults = defaults;
    }

    @Override
    public void afterPropertiesSet() {
        if (defaults == null) {
            throw new IllegalStateException("app.load.defaults is not set");
        }
        Map<String, String> violations = ModelParamRules.violations(defaults);
        if (!violations.isEmpty()) {
            throw new IllegalStateException("app.load.defaults is out of bounds: " + violations);
        }
    }
}
