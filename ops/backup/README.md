# PostgreSQL recovery rehearsal

Run on a trusted maintenance host with matching PostgreSQL tools, PostGIS and pg_trgm installed, the project roles present, and space for an extra database. Use an operator account with database creation, extension and restore privileges. Supply credentials through libpq, never in the command line. Pause writes for the comparison.

```sh
PGDATABASE=hotspot ./ops/backup/verify-backup.sh /private/encrypted/backups
```

The script saves a private custom archive and inventories, restores into a newly created database and compares migration checksums and row counts. It drops only the database created by this run. If interrupted before cleanup, inspect the temporary database with the suffix from the printed directory. A failed comparison means the archive is unverified. Keep the last verified copy. Restrict access to all artifacts as they include sensitive data. Arrange off-host retention and regular rehearsals with DevOps. Save immutable import files separately during the same pause.
