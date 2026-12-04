package ru.moscow.hotspot_tracker.audit;

import org.springframework.security.access.prepost.PreAuthorize;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.audit.dto.AuditEventResponse;

import java.util.List;

/**
 * Read access to the audit journal (FR-AUTH-08).
 */
@RestController
@RequestMapping("/api/v1/admin/audit")
public class AuditController {

    private final AuditEventRepository events;

    public AuditController(AuditEventRepository events) {
        this.events = events;
    }

    @GetMapping
    @PreAuthorize("hasRole('ADMIN')")
    public List<AuditEventResponse> list() {
        return events.findAll().stream()
                .map(event -> new AuditEventResponse(
                        event.getId(),
                        event.getActorId(),
                        event.getAction(),
                        event.getTargetType(),
                        event.getTargetId(),
                        event.getDetail(),
                        event.getCreatedAt()))
                .toList();
    }
}
