-- FR-AUTH-08: audit journal. Detail must not store passwords or tokens.

CREATE TABLE audit_event (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_id    uuid,
    action      varchar(40) NOT NULL,
    target_type varchar(40),
    target_id   varchar(64),
    detail      varchar(500),
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX audit_event_created_idx ON audit_event (created_at);
CREATE INDEX audit_event_action_idx ON audit_event (action);
