package ru.moscow.hotspot_tracker.main.web;

import java.util.List;
import java.util.Optional;
import org.springframework.http.MediaType;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.util.StringUtils;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.ResponseBody;
import org.springframework.web.util.UriComponentsBuilder;
import ru.moscow.hotspot_tracker.main.web.port.AccessPointService;
import ru.moscow.hotspot_tracker.main.web.port.AccessPointService.CatalogFilter;
import ru.moscow.hotspot_tracker.main.web.port.AccessPointService.MapPoint;
import ru.moscow.hotspot_tracker.main.web.port.StatsService;

/** Map of points with clusters colored by estimated load (FR-WEB-03). */
@Controller
class MapController {

    /** We do not return more points for the map: thousands of markers slow down the browser. */
    private static final int MAX_POINTS = 2000;

    private final AccessPointService accessPoints;
    private final StatsService stats;

    MapController(AccessPointService accessPoints, StatsService stats) {
        this.accessPoints = accessPoints;
        this.stats = stats;
    }

    @GetMapping("/map")
    String map(@RequestParam(required = false) String admArea, Model model) {
        String selected = StringUtils.hasText(admArea) ? admArea : null;
        String source = UriComponentsBuilder.fromPath("/map/points")
                .queryParamIfPresent("admArea", Optional.ofNullable(selected))
                .build()
                .encode()
                .toUriString();

        model.addAttribute("admAreas", stats.byAdmArea());
        model.addAttribute("selectedAdmArea", selected);
        model.addAttribute("source", source);
        return "map/index";
    }

    /** Points for the map in JSON format. Public, like the map itself. */
    @GetMapping(value = "/map/points", produces = MediaType.APPLICATION_JSON_VALUE)
    @ResponseBody
    List<MapPoint> points(@RequestParam(required = false) String admArea) {
        String selected = StringUtils.hasText(admArea) ? admArea : null;
        return accessPoints.mapPoints(
                new CatalogFilter(selected, null, null, null, null, null, null, null, null), MAX_POINTS);
    }
}
