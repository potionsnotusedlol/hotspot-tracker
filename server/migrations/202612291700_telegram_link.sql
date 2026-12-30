-- FR-AUTH-05: one-time code that binds a Telegram account.
-- Only the SHA-256 of the code is stored.

CREATE TABLE telegram_link_code (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id    uuid        NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    code_hash  char(64)    NOT NULL,
    created_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    used_at    timestamptz
);

CREATE UNIQUE INDEX telegram_link_code_hash_uq ON telegram_link_code (code_hash);
CREATE INDEX telegram_link_code_user_created_idx ON telegram_link_code (user_id, created_at);
CREATE INDEX telegram_link_code_created_idx ON telegram_link_code (created_at);

CREATE TABLE telegram_account (
    user_id     uuid PRIMARY KEY REFERENCES app_user (id) ON DELETE CASCADE,
    telegram_id bigint      NOT NULL UNIQUE,
    linked_at   timestamptz NOT NULL DEFAULT now()
);
