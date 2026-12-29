package ru.moscow.hotspot_tracker.audit;

import java.util.UUID;
import org.springframework.data.domain.PageRequest;
import org.springframework.data.domain.Sort;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;
import ru.moscow.hotspot_tracker.audit.dto.AuditEventResponse;
import ru.moscow.hotspot_tracker.audit.dto.AuditPageResponse;
import ru.moscow.hotspot_tracker.auth.AuthenticatedUser;
import ru.moscow.hotspot_tracker.common.error.ApiException;
import ru.moscow.hotspot_tracker.common.error.ErrorCode;
import ru.moscow.hotspot_tracker.user.Role;

@Service
public class AuditServiceImpl implements AuditService {

    private static final int DETAIL_MAX = 500;

    private final AuditEventRepository events;

    public AuditServiceImpl(AuditEventRepository events) {
        this.events = events;
    }

    @Override
    @Transactional
    public void record(UUID actorId, AuditAction action, String targetType, String targetId, String detail) {
        AuditEvent event = new AuditEvent();
        event.setActorId(actorId);
        event.setAction(action);
        event.setTargetType(targetType);
        event.setTargetId(targetId);
        event.setDetail(trim(detail));
        events.save(event);
    }

    @Override
    @Transactional(readOnly = true)
    public AuditPageResponse list(AuthenticatedUser actor, int page, int size) {
        if (actor == null) {
            throw new ApiException(401, ErrorCode.UNAUTHORIZED, "Authentication is required.");
        }
        if (actor.role() != Role.ADMIN) {
            throw new ApiException(403, ErrorCode.FORBIDDEN, "Access is denied.");
        }
        int safePage = Math.max(page, 0);
        int safeSize = Math.min(Math.max(size, 1), 100);
        var result =
                events.findAll(PageRequest.of(safePage, safeSize, Sort.by(Sort.Direction.DESC, "createdAt", "id")));
        return new AuditPageResponse(
                result.getContent().stream().map(AuditServiceImpl::toResponse).toList(),
                result.getNumber(),
                result.getSize(),
                result.getTotalElements(),
                result.getTotalPages());
    }

    private static AuditEventResponse toResponse(AuditEvent event) {
        return new AuditEventResponse(
                event.getId(),
                event.getActorId(),
                event.getAction(),
                event.getTargetType(),
                event.getTargetId(),
                event.getDetail(),
                event.getCreatedAt());
    }

    private static String trim(String detail) {
        if (detail == null || detail.length() <= DETAIL_MAX) {
            return detail;
        }
        return detail.substring(0, DETAIL_MAX);
    }
}
