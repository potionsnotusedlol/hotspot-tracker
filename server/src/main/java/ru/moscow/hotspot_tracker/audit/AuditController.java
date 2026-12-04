package ru.moscow.hotspot_tracker.audit;

import org.springframework.security.access.prepost.PreAuthorize;
import org.springframework.security.core.annotation.AuthenticationPrincipal;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RestController;
import ru.moscow.hotspot_tracker.audit.dto.AuditPageResponse;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;

/**
 * Read access to the audit journal (FR-AUTH-08).
 * The role is also checked in {@link AuditService}, which other clients call directly.
 */
@RestController
@RequestMapping("/api/v1/admin/audit")
public class AuditController {

    private final AuditService audit;

    public AuditController(AuditService audit) {
        this.audit = audit;
    }

    @GetMapping
    @PreAuthorize("hasRole('ADMIN')")
    public AuditPageResponse list(@AuthenticationPrincipal AuthenticatedUser actor,
                                  @RequestParam(defaultValue = "0") int page,
                                  @RequestParam(defaultValue = "20") int size) {
        return audit.list(actor, page, size);
    }
}
