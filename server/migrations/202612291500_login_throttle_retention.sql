-- FR-AUTH-06: keep the time of the last counted failure for retention.
ALTER TABLE login_throttle ADD COLUMN updated_at timestamptz NOT NULL DEFAULT now();

CREATE INDEX login_throttle_updated_at_idx ON login_throttle (updated_at);
