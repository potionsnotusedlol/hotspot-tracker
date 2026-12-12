package ru.moscow.hotspot_tracker.main.web;

import org.springframework.stereotype.Component;
import org.webjars.WebJarAssetLocator;

/**
 * Path to a webjar file with the version known to the classpath. Templates contain no versions:
 * only build.gradle.kts changes them. Usage in a template: ${assets.path('htmx.org', 'dist/htmx.min.js')}.
 */
@Component
public class WebjarAssets {

    private static final String WEBJARS_PREFIX = "META-INF/resources/webjars/";

    private final WebJarAssetLocator locator = new WebJarAssetLocator();

    public String path(String library, String file) {
        // Locator returns a path inside the classpath, while the /webjars/ URL omits META-INF/resources/webjars/
        String inClasspath = locator.getFullPath(library, file);
        return "/webjars/" + inClasspath.substring(WEBJARS_PREFIX.length());
    }
}
