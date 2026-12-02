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
 * Ошибки веба показываются HTML-страницей error.html с нужным кодом ответа.
 * Общий обработчик API (common/error) отдаёт JSON и перехватил бы их как 500,
 * поэтому этот обработчик идёт первым и работает только для пакета веба.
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
