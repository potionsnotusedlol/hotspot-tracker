# Define CSV column mapping contract (FR-IMP-03)

## Requirement

FR-IMP-03 — configurable mapping of CSV columns to database fields for each dataset.

This task delivers the API contract, Javadoc, and method stubs. Implementation and behavioral tests will follow in separate tasks after the contract is reviewed and merged.

## Tasks

- Define dataset-specific mapping configuration. Column-to-field mappings must come from configuration rather than be hardcoded in the mapper.
- Define how configured source columns are resolved against CSV headers and how a CsvRecordReader.Record is mapped to target fields.
- Define the output structure and preserve record number and source line for subsequent validation and diagnostics.
- Document missing and duplicate headers, invalid or conflicting mappings, unmapped columns, empty values, and records whose field count differs from the header.
- Define handling of the two data.mos.ru header rows and the trailing technical empty column through dataset configuration; do not silently discard arbitrary rows or empty fields.
- Separate mapping configuration errors from record-level mapping errors and document whether processing can continue.
- Define integration with CsvRecordReader and the boundaries with later validation and staging-table loading.

## Out of scope

- Mapping implementation and behavioral tests.
- Database writes, COPY, and upsert (FR-IMP-04).
- Business validation, including coordinates and duplicates (FR-IMP-05).
- Address/name normalization and enrichment (FR-IMP-06/07).

## How to verify

- Review API signatures and Javadoc against FR-IMP-03 and the existing CSV reader contract.
- Check that configuration can describe different dataset layouts without changes to mapper code.
- Compile the contract together with its referenced types.
- Confirm that executable entry points remain stubs and no mapping implementation is included.

## Definition of Done

- [ ] Dataset-specific mapping configuration and public API are defined.
- [ ] Header resolution, data.mos.ru headers, and technical-column handling are documented.
- [ ] Mapping output and source record metadata are defined.
- [ ] Missing/duplicate columns, empty values, conflicting settings, and mismatched records have documented behavior.
- [ ] Error categories and continuation/termination rules are defined.
- [ ] Integration and scope boundaries are documented.
- [ ] The contract compiles; implementation and behavioral tests are deferred.
- [ ] A contract PR references this Issue and has `[CONTRACT]` in its title.
- [ ] The PR is reviewed, CI is green, and the contract is merged.

Close this Issue only after its Definition of Done is complete and the contract PR is merged. Create a separate implementation Issue linked to this contract before starting implementation.
