package ru.moscow.hotspot_tracker.main.web;

import jakarta.servlet.http.HttpServletRequest;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.web.bind.annotation.ControllerAdvice;
import org.springframework.web.bind.annotation.ModelAttribute;

/**
 * Values needed on every page: the path used to highlight the menu, and the placeholder flag
 * (if the data is demo data, the layout shows a warning).
 */
@ControllerAdvice
class SharedModelAdvice {

    private final boolean placeholders;
    private final WebjarAssets assets;

    SharedModelAdvice(@Value("${hotspot.web.placeholders:true}") boolean placeholders, WebjarAssets assets) {
        this.placeholders = placeholders;
        this.assets = assets;
    }

    @ModelAttribute("assets")
    WebjarAssets assets() {
        return assets;
    }

    @ModelAttribute("placeholders")
    boolean placeholders() {
        return placeholders;
    }

    @ModelAttribute("currentPath")
    String currentPath(HttpServletRequest request) {
        return request.getRequestURI();
    }
}
