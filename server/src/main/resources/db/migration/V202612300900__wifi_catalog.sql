CREATE TABLE adm_area (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL,
    short_name text NOT NULL,
    geom geometry(MultiPolygon,4326) NOT NULL CHECK (NOT ST_IsEmpty(geom) AND ST_IsValid(geom))
);

CREATE TABLE district (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    adm_area_id integer NOT NULL REFERENCES adm_area,
    name text NOT NULL,
    geom geometry(MultiPolygon,4326) NOT NULL CHECK (NOT ST_IsEmpty(geom) AND ST_IsValid(geom)),
    UNIQUE (id, adm_area_id)
);

CREATE TABLE wifi_access_point (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    external_id text NOT NULL UNIQUE CHECK (btrim(external_id) <> ''),
    name text NOT NULL,
    address text NOT NULL,
    geom geometry(Point,4326) NOT NULL CHECK (
        NOT ST_IsEmpty(geom) AND ST_X(geom) BETWEEN -180 AND 180 AND ST_Y(geom) BETWEEN -90 AND 90
    ),
    adm_area_id integer REFERENCES adm_area,
    district_id integer REFERENCES district,
    status text NOT NULL CHECK (status IN ('ACTIVE', 'INACTIVE', 'UNKNOWN')),
    access_point_count integer NOT NULL CHECK (access_point_count >= 1),
    coverage_radius_m integer NOT NULL CHECK (coverage_radius_m >= 0),
    network_name text NOT NULL,
    access_type text NOT NULL,
    source_updated_at date,
    FOREIGN KEY (district_id, adm_area_id) REFERENCES district (id, adm_area_id)
);
