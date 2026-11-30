-- FR-AUTH-01: registration and login by email and password.
-- The password is stored only as an Argon2id hash.

CREATE TABLE app_user (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email             varchar(254) NOT NULL,
    email_normalized  varchar(254) NOT NULL,
    password_hash     varchar(255) NOT NULL,
    role              varchar(16)  NOT NULL DEFAULT 'USER',
    enabled           boolean      NOT NULL DEFAULT true,
    created_at        timestamptz  NOT NULL DEFAULT now(),
    updated_at        timestamptz  NOT NULL DEFAULT now(),
    CONSTRAINT app_user_role_check
        CHECK (role IN ('GUEST', 'USER', 'ANALYST', 'ADMIN'))
);

CREATE UNIQUE INDEX app_user_email_normalized_uq
    ON app_user (email_normalized);
