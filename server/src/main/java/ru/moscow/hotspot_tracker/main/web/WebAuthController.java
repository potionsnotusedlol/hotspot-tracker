package ru.moscow.hotspot_tracker.main.web;

import java.util.regex.Pattern;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.servlet.mvc.support.RedirectAttributes;
import ru.moscow.hotspot_tracker.main.web.port.UserAccountService;

/**
 * Sign-in and registration (FR-AUTH-01). Spring Security handles the sign-in itself at POST /login,
 * this class only serves the pages and handles registration.
 */
@Controller
class WebAuthController {

    // One "@" and no spaces. The dots of the domain are checked in isEmail: a repeated group here
    // could overflow the stack on long input, and a dot inside a repetition makes the match backtrack
    private static final Pattern EMAIL = Pattern.compile("^[^@\\s]+@[^@\\s]+$");
    private static final int MIN_PASSWORD = 8;
    private static final int MAX_PASSWORD = 128;
    private static final int MAX_EMAIL = 255;

    private final UserAccountService accounts;

    WebAuthController(UserAccountService accounts) {
        this.accounts = accounts;
    }

    @GetMapping("/login")
    String login() {
        return "auth/login";
    }

    @GetMapping("/register")
    String registerForm() {
        return "auth/register";
    }

    @PostMapping("/register")
    String register(
            @RequestParam String email,
            @RequestParam String password,
            @RequestParam String passwordRepeat,
            RedirectAttributes redirect,
            Model model) {
        String normalized = email == null ? "" : email.trim();
        String error = validate(normalized, password, passwordRepeat);
        if (error == null) {
            try {
                accounts.register(normalized, password);
                redirect.addFlashAttribute("message", "Аккаунт создан. Войдите с этим email и паролем.");
                return "redirect:/login";
            } catch (IllegalArgumentException e) {
                error = e.getMessage();
            }
        }
        model.addAttribute("error", error);
        model.addAttribute("email", normalized);
        return "auth/register";
    }

    /** Error text for the user, or null if everything is valid. The password is never returned in the response. */
    private static String validate(String email, String password, String passwordRepeat) {
        if (email.isEmpty() || email.length() > MAX_EMAIL || !isEmail(email)) {
            return "Введите корректный email";
        }
        if (password == null || password.length() < MIN_PASSWORD || password.length() > MAX_PASSWORD) {
            return "Пароль должен быть от " + MIN_PASSWORD + " до " + MAX_PASSWORD + " символов";
        }
        if (!password.equals(passwordRepeat)) {
            return "Пароли не совпадают";
        }
        return null;
    }

    /** local@domain, where the domain has at least two labels and none of them is empty. */
    private static boolean isEmail(String email) {
        if (!EMAIL.matcher(email).matches()) {
            return false;
        }
        String domain = email.substring(email.indexOf('@') + 1);
        return domain.indexOf('.') > 0 && !domain.endsWith(".") && !domain.contains("..");
    }
}
