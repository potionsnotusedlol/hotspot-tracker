package ru.moscow.hotspot_tracker.main.web;

import jakarta.servlet.http.HttpServletRequest;
import java.util.NoSuchElementException;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.core.Ordered;
import org.springframework.core.annotation.Order;
import org.springframework.http.HttpStatus;
import org.springframework.web.bind.annotation.ControllerAdvice;
import org.springframework.web.bind.annotation.ExceptionHandler;
import org.springframework.web.method.annotation.MethodArgumentTypeMismatchException;
import org.springframework.web.server.ResponseStatusException;
import org.springframework.web.servlet.ModelAndView;

/**
 * Web errors are shown as the HTML page error.html with the matching status code.
 * The shared API handler (common/error) returns JSON and would catch them as 500,
 * so this handler goes first and applies only to the web package.
 */
@ControllerAdvice(basePackages = "ru.moscow.hotspot_tracker.main.web")
@Order(Ordered.HIGHEST_PRECEDENCE)
class WebErrorAdvice {

    private final WebjarAssets assets;
    private final boolean placeholders;

    WebErrorAdvice(WebjarAssets assets, @Value("${hotspot.web.placeholders:true}") boolean placeholders) {
        this.assets = assets;
        this.placeholders = placeholders;
    }

    @ExceptionHandler(NoSuchElementException.class)
    ModelAndView notFound(HttpServletRequest request) {
        return page(HttpStatus.NOT_FOUND, request);
    }

    @ExceptionHandler(ResponseStatusException.class)
    ModelAndView status(ResponseStatusException ex, HttpServletRequest request) {
        HttpStatus status = HttpStatus.resolve(ex.getStatusCode().value());
        return page(status == null ? HttpStatus.INTERNAL_SERVER_ERROR : status, request);
    }

    @ExceptionHandler(MethodArgumentTypeMismatchException.class)
    ModelAndView badRequest(HttpServletRequest request) {
        return page(HttpStatus.BAD_REQUEST, request);
    }

    private ModelAndView page(HttpStatus status, HttpServletRequest request) {
        ModelAndView view = new ModelAndView("error");
        view.setStatus(status);
        view.addObject("status", status.value());
        view.addObject("assets", assets);
        view.addObject("placeholders", placeholders);
        view.addObject("currentPath", request.getRequestURI());
        return view;
    }
}
