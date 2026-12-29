CREATE INDEX wifi_area_district_id ON wifi_access_point (adm_area_id, district_id, id);
CREATE INDEX wifi_district_status_id ON wifi_access_point (district_id, status, id);
CREATE INDEX wifi_status_id ON wifi_access_point (status, id);
CREATE INDEX adm_area_name_id ON adm_area (name, id);
CREATE INDEX district_name_id ON district (name, id);
