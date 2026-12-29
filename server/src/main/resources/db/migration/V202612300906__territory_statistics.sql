CREATE MATERIALIZED VIEW wifi_area_stats AS
SELECT a.id AS adm_area_id, count(w.id) AS locations, coalesce(sum(w.access_point_count),0) AS devices
FROM adm_area a LEFT JOIN wifi_access_point w ON w.adm_area_id = a.id GROUP BY a.id;
CREATE UNIQUE INDEX wifi_area_stats_id ON wifi_area_stats (adm_area_id);

CREATE MATERIALIZED VIEW wifi_district_stats AS
SELECT d.id AS district_id, count(w.id) AS locations, coalesce(sum(w.access_point_count),0) AS devices
FROM district d LEFT JOIN wifi_access_point w ON w.district_id = d.id GROUP BY d.id;
CREATE UNIQUE INDEX wifi_district_stats_id ON wifi_district_stats (district_id);

-- Application execution is granted by the migration role's default privileges.
CREATE FUNCTION public.refresh_wifi_stats() RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    REFRESH MATERIALIZED VIEW CONCURRENTLY public.wifi_area_stats;
    REFRESH MATERIALIZED VIEW CONCURRENTLY public.wifi_district_stats;
END $$;
REVOKE ALL ON FUNCTION public.refresh_wifi_stats() FROM PUBLIC;
