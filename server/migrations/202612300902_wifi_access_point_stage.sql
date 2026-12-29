CREATE TABLE wifi_access_point_stage (
    job_id uuid NOT NULL REFERENCES import_job,
    record_number bigint NOT NULL CHECK (record_number >= 1),
    source_line bigint NOT NULL CHECK (source_line >= 1),
    external_id text NOT NULL,
    name text NOT NULL,
    address text NOT NULL,
    longitude text NOT NULL,
    latitude text NOT NULL,
    status text NOT NULL,
    access_point_count text NOT NULL,
    coverage_radius_m text NOT NULL,
    network_name text NOT NULL,
    access_type text NOT NULL,
    source_updated_at text,
    adm_area_id text,
    district_id text,
    PRIMARY KEY (job_id, record_number)
);
