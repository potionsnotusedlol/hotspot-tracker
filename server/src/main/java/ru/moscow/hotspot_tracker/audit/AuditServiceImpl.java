package ru.moscow.hotspot_tracker.audit;

import jakarta.persistence.criteria.Predicate;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.UUID;
import org.springframework.data.domain.PageRequest;
import org.springframework.data.domain.Sort;
import org.springframework.data.jpa.domain.Specification;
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

    private final AuditEventRepository events;

    public AuditServiceImpl(AuditEventRepository events) {
        this.events = events;
    }

    @Override
    @Transactional
    public void record(UUID actorId, AuditAction action, String targetType, String targetId, Map<String, ?> details) {
        AuditEvent event = new AuditEvent();
        event.setActorId(actorId);
        event.setAction(action);
        event.setTargetType(targetType);
        event.setTargetId(targetId);
        event.setDetails(copy(details));
        events.save(event);
    }

    @Override
    @Transactional(readOnly = true)
    public AuditPageResponse list(AuthenticatedUser actor, AuditQuery query) {
        if (actor == null) {
            throw new ApiException(401, ErrorCode.UNAUTHORIZED, "Authentication is required.");
        }
        if (actor.role() != Role.ADMIN) {
            throw new ApiException(403, ErrorCode.FORBIDDEN, "Access is denied.");
        }
        var result = events.findAll(
                filtered(query),
                PageRequest.of(query.page(), query.size(), Sort.by(Sort.Direction.DESC, "createdAt", "id")));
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
                event.getCreatedAt(),
                event.getActorId(),
                event.getAction(),
                event.getTargetType(),
                event.getTargetId(),
                event.getDetails());
    }

    private static Specification<AuditEvent> filtered(AuditQuery query) {
        return (root, ignored, builder) -> {
            var predicates = new ArrayList<Predicate>();
            if (query.action() != null) {
                predicates.add(builder.equal(root.get("action"), query.action()));
            }
            if (query.actorId() != null) {
                predicates.add(builder.equal(root.get("actorId"), query.actorId()));
            }
            if (query.from() != null) {
                predicates.add(builder.greaterThanOrEqualTo(root.get("createdAt"), query.from()));
            }
            if (query.to() != null) {
                predicates.add(builder.lessThan(root.get("createdAt"), query.to()));
            }
            return builder.and(predicates.toArray(Predicate[]::new));
        };
    }

    private static Map<String, Object> copy(Map<String, ?> details) {
        return details == null || details.isEmpty() ? Map.of() : new LinkedHashMap<>(details);
    }
}
