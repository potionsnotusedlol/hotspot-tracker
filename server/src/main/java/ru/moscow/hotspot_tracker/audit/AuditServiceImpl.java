package ru.moscow.hotspot_tracker.audit;

import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

import java.util.UUID;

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

    private static String trim(String detail) {
        if (detail == null || detail.length() <= DETAIL_MAX) {
            return detail;
        }
        return detail.substring(0, DETAIL_MAX);
    }
}
