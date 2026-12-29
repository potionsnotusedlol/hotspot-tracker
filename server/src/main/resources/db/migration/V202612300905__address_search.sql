CREATE INDEX wifi_address_trgm ON wifi_access_point USING gin (lower(address) gin_trgm_ops);
