-- Only for an empty disposable database after migrations.
INSERT INTO adm_area(name,short_name,geom)
SELECT 'Area '||n,n,ST_Multi(ST_MakeEnvelope(37+n*0.01,55,37+(n+1)*0.01,56,4326))
FROM generate_series(0,99) n;
INSERT INTO district(name,adm_area_id,geom) SELECT name,id,geom FROM adm_area;
INSERT INTO wifi_access_point(external_id,name,address,geom,adm_area_id,district_id,status,
    access_point_count,coverage_radius_m,network_name,access_type)
SELECT n,'WiFi',CASE WHEN n%1000=0 THEN 'улица Арбат' ELSE 'street' END||' '||n,
    ST_SetSRID(ST_Point(37.0001+(n%100)*0.01,55+(n/100)*0.002),4326),n%100+1,n%100+1,
    CASE WHEN n%7=0 THEN 'UNKNOWN' ELSE 'ACTIVE' END,2,50,'wifi','free'
FROM generate_series(0,49999) n;
SELECT public.refresh_wifi_stats();
