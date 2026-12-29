package ru.moscow.hotspot_tracker.main.web;

import java.util.Objects;
import java.util.stream.Collectors;
import org.springframework.security.core.Authentication;
import org.springframework.security.core.GrantedAuthority;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.GetMapping;

/** Profile: who is signed in and with which roles. Telegram linking will come with the bot. */
@Controller
class ProfileController {

    @GetMapping("/profile")
    String profile(Authentication auth, Model model) {
        model.addAttribute("email", auth.getName());
        model.addAttribute(
                "roles",
                auth.getAuthorities().stream()
                        .map(GrantedAuthority::getAuthority)
                        .filter(Objects::nonNull)
                        .map(authority -> authority.replace("ROLE_", ""))
                        .collect(Collectors.joining(", ")));
        return "profile/index";
    }
}
