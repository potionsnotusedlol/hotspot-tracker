CREATE INDEX adm_area_geom_gist ON adm_area USING gist (geom);
CREATE INDEX district_geom_gist ON district USING gist (geom);
CREATE INDEX wifi_geom_gist ON wifi_access_point USING gist (geom);
CREATE INDEX wifi_geography_gist ON wifi_access_point USING gist ((geom::geography));
