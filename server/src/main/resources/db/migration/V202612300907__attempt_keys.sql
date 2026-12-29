CREATE TABLE import_seen (
    job_id uuid NOT NULL REFERENCES import_job,
    generation bigint NOT NULL,
    external_id text NOT NULL,
    PRIMARY KEY (job_id,generation,external_id)
);
