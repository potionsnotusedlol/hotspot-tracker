-- FR-AUTH-07: email confirmation and password reset.
-- Existing accounts stay confirmed so a deploy does not lock them out.

ALTER TABLE app_user ADD COLUMN email_verified boolean NOT NULL DEFAULT true;

CREATE TABLE email_token (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     uuid        NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    purpose     varchar(16) NOT NULL,
    token_hash  char(64)    NOT NULL,
    expires_at  timestamptz NOT NULL,
    used_at     timestamptz,
    issued_at   timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX email_token_hash_uq ON email_token (token_hash);
