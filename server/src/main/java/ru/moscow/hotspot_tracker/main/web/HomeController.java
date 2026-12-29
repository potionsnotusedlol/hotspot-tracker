package ru.moscow.hotspot_tracker.main.web;

import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.GetMapping;
import ru.moscow.hotspot_tracker.main.web.port.StatsService;
import ru.moscow.hotspot_tracker.main.web.port.StatsService.AdmAreaCount;

/** Home page with a summary (FR-WEB-02): total points and distribution by administrative area. */
@Controller
class HomeController {

    private final StatsService stats;

    HomeController(StatsService stats) {
        this.stats = stats;
    }

    @GetMapping("/")
    String home(Model model) {
        var admAreas = stats.byAdmArea();
        model.addAttribute("admAreas", admAreas);
        model.addAttribute(
                "total", admAreas.stream().mapToLong(AdmAreaCount::count).sum());
        return "pages/home";
    }
}
