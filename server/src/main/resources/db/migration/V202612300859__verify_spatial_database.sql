DO $$
BEGIN
    IF current_setting('server_version_num')::integer < 160000 THEN
        RAISE EXCEPTION 'PostgreSQL 16 or newer is required';
    END IF;
    IF NOT EXISTS (SELECT FROM pg_extension WHERE extname = 'postgis')
        OR NOT EXISTS (SELECT FROM pg_extension WHERE extname = 'pg_trgm') THEN
        RAISE EXCEPTION 'Provision postgis and pg_trgm before migrating';
    END IF;
    IF ST_SRID(ST_SetSRID(ST_MakePoint(37.6,55.75),4326)::geography) <> 4326 THEN
        RAISE EXCEPTION 'WGS84 geography is unavailable';
    END IF;
END $$;
