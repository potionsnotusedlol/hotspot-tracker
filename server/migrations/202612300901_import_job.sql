CREATE TABLE import_job (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset text NOT NULL CHECK (dataset IN ('ACCESS_POINTS','GROUND_STOPS','METRO_EXITS','MCD_EXITS','HOUSES')),
    file_name varchar(255) NOT NULL CHECK (file_name NOT IN ('', '.', '..') AND file_name !~ '[/\\]'),
    started_by uuid REFERENCES app_user,
    created_at timestamptz NOT NULL DEFAULT now(),
    started_at timestamptz,
    finished_at timestamptz,
    status text NOT NULL DEFAULT 'PENDING' CHECK (status IN ('PENDING','RUNNING','DONE','FAILED')),
    stage text CHECK (stage IN ('READING','MERGING','RECALCULATING')),
    failure_reason text,
    rows_read bigint NOT NULL DEFAULT 0 CHECK (rows_read >= 0),
    rejected bigint NOT NULL DEFAULT 0 CHECK (rejected >= 0),
    skipped_outside_moscow bigint NOT NULL DEFAULT 0 CHECK (skipped_outside_moscow >= 0),
    inserted bigint CHECK (inserted >= 0),
    updated bigint CHECK (updated >= 0),
    source_ref text,
    source_version text,
    source_encoding text NOT NULL,
    source_delimiter text NOT NULL CHECK (length(source_delimiter) = 1),
    source_headers text[],
    mapping_snapshot jsonb NOT NULL,
    worker_generation bigint NOT NULL DEFAULT 0 CHECK (worker_generation >= 0),
    lease_until timestamptz,
    CHECK ((source_ref IS NULL) = (source_version IS NULL)),
    CHECK ((status = 'PENDING') = (started_at IS NULL)),
    CHECK ((status IN ('DONE','FAILED')) = (finished_at IS NOT NULL)),
    CHECK ((status = 'FAILED') = (failure_reason IS NOT NULL)),
    CHECK ((status = 'RUNNING') = (lease_until IS NOT NULL)),
    CHECK ((status IN ('RUNNING','FAILED')) = (stage IS NOT NULL)),
    CHECK (rejected + skipped_outside_moscow <= rows_read),
    CHECK ((inserted IS NULL) = (updated IS NULL)),
    CHECK ((inserted IS NOT NULL) = (status = 'DONE' OR stage IS NOT DISTINCT FROM 'RECALCULATING')),
    CHECK (inserted IS NULL OR rows_read = inserted + updated + rejected + skipped_outside_moscow)
);

CREATE UNIQUE INDEX import_job_active_dataset ON import_job (dataset) WHERE status IN ('PENDING','RUNNING');
CREATE UNIQUE INDEX import_job_single_running ON import_job (status) WHERE status = 'RUNNING';

CREATE TABLE import_rejection (
    job_id uuid NOT NULL REFERENCES import_job,
    source_line bigint NOT NULL CHECK (source_line >= 1),
    field text,
    message text NOT NULL,
    source_row text,
    PRIMARY KEY (job_id, source_line)
);
