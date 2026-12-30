-- FR-AUTH-06: temporary lock after repeated failed logins.
-- The key is the normalized email, including addresses that are not registered.

CREATE TABLE login_throttle (
    email_normalized varchar(254) PRIMARY KEY,
    failed_count     integer     NOT NULL DEFAULT 0,
    locked_until     timestamptz
);
