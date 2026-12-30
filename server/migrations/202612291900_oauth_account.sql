-- FR-AUTH-03: external OAuth identity linked to an account.

CREATE TABLE oauth_account (
    id       uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    provider varchar(16)  NOT NULL,
    subject  varchar(255) NOT NULL,
    user_id  uuid         NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    CONSTRAINT oauth_account_provider_subject_uq UNIQUE (provider, subject)
);

CREATE TABLE oauth_state (
    state         varchar(64) PRIMARY KEY,
    provider      varchar(16)  NOT NULL,
    code_verifier varchar(128) NOT NULL,
    expires_at    timestamptz  NOT NULL
);

CREATE INDEX oauth_state_expires_at_idx ON oauth_state (expires_at);
