package ru.moscow.hotspot_tracker.main.web;

import java.util.List;
import java.util.Locale;
import java.util.stream.Collectors;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.util.StringUtils;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestParam;
import ru.moscow.hotspot_tracker.main.web.port.StatsService;
import ru.moscow.hotspot_tracker.main.web.port.StatsService.AdmAreaCount;
import ru.moscow.hotspot_tracker.main.web.port.StatsService.DistanceBucket;
import ru.moscow.hotspot_tracker.main.web.port.StatsService.DistrictCount;
import ru.moscow.hotspot_tracker.main.web.port.StatsService.DistrictLoad;
import ru.moscow.hotspot_tracker.main.web.port.TransportType;

/** Statistics by administrative area, district and distance to transport (FR-STAT-01…04). */
@Controller
class StatsController {

    private static final int TOP_LIMIT = 10;

    private final StatsService stats;

    StatsController(StatsService stats) {
        this.stats = stats;
    }

    @GetMapping("/stats")
    String stats(
            @RequestParam(required = false) String admArea,
            @RequestParam(required = false) TransportType transportType,
            Model model) {
        String selectedAdmArea = StringUtils.hasText(admArea) ? admArea : null;

        List<AdmAreaCount> admAreas = stats.byAdmArea();
        model.addAttribute("admAreas", admAreas);
        model.addAttribute(
                "admAreaLabels", admAreas.stream().map(AdmAreaCount::admArea).collect(Collectors.joining("|")));
        model.addAttribute(
                "admAreaValues",
                admAreas.stream().map(o -> String.valueOf(o.count())).collect(Collectors.joining(",")));
        model.addAttribute(
                "total", admAreas.stream().mapToLong(AdmAreaCount::count).sum());

        model.addAttribute("selectedAdmArea", selectedAdmArea);
        List<DistrictCount> districts = selectedAdmArea == null ? List.of() : stats.byDistrict(selectedAdmArea);
        model.addAttribute("districts", districts);
        model.addAttribute(
                "districtLabels",
                districts.stream().map(DistrictCount::district).collect(Collectors.joining("|")));
        model.addAttribute(
                "districtValues",
                districts.stream().map(d -> String.valueOf(d.count())).collect(Collectors.joining(",")));

        List<DistanceBucket> buckets = stats.byStopDistance(transportType);
        model.addAttribute("transportTypes", TransportType.values());
        model.addAttribute("selectedTransport", transportType);
        model.addAttribute("buckets", buckets);
        model.addAttribute(
                "bucketLabels", buckets.stream().map(DistanceBucket::label).collect(Collectors.joining("|")));
        model.addAttribute(
                "bucketValues",
                buckets.stream().map(b -> String.valueOf(b.count())).collect(Collectors.joining(",")));

        model.addAttribute("top", stats.topByLoad(TOP_LIMIT));
        List<DistrictLoad> topDistricts = stats.topDistrictsByLoad(TOP_LIMIT);
        model.addAttribute("topDistricts", topDistricts);
        model.addAttribute(
                "topDistrictLabels",
                topDistricts.stream()
                        .map(d -> d.district() + " (" + d.admArea() + ")")
                        .collect(Collectors.joining("|")));
        model.addAttribute(
                "topDistrictValues",
                topDistricts.stream()
                        .map(d -> String.format(Locale.ROOT, "%.1f", d.averageLoad()))
                        .collect(Collectors.joining(",")));
        return "stats/index";
    }
}
