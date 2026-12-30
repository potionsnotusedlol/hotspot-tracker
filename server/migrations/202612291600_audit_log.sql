-- FR-AUTH-08: audit journal. Details must not store passwords, tokens or addresses.

CREATE TABLE audit_log (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_id    uuid,
    action      varchar(40) NOT NULL,
    target_type varchar(40),
    target_id   varchar(64),
    details     jsonb NOT NULL DEFAULT '{}',
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX audit_log_created_id_idx ON audit_log (created_at DESC, id DESC);
CREATE INDEX audit_log_action_idx ON audit_log (action);
