# feat(import): implement CSV column mapping (FR-IMP-03)

Draft for `feature/FR-IMP-03-csv-mapping-implementation` into `master`. Implementation commit `b762338`. PR number pending.

## Requirement

FR-IMP-03 — Map CSV columns to target fields using dataset configuration.

Closes #32
Refs #23
Refs #87

## What was done

- Implemented configuration validation, header resolution and record mapping against the contract merged in #87.
- Preserved source record and line numbers, original values, configured field order and immutable results.
- Kept configuration errors separate from record rejections. Database loading and business validation remain outside this mapper.

## How to verify

From `server/`, run the reader and mapper suites with the mapper enabled for this invocation.

```sh
JAVA_TOOL_OPTIONS="-Djunit.jupiter.conditions.deactivate=org.junit.jupiter.engine.extension.DisabledCondition" ./gradlew test --rerun-tasks --tests '*CsvColumnMapperTest' --tests '*CsvRecordReaderTest'
```

## Tests

Direct JUnit Platform 6.0.3 run on 303f665 with Java 27 targeting Java 25 passed 81 mapper tests and 99 reader tests. See [the report](https://github.com/potionsnotusedlol/hotspot-tracker/blob/feature/FR-IMP-03-csv-mapping-implementation/docs/test-results/FR-IMP-03-junit-2026-12-18.txt).

The mapper class still carries `@Disabled`. DevOps needs to re-enable it for normal CI runs. The local run deactivated DisabledCondition without editing tests. Gradle and CI results remain unverified.

## Definition of Done

- [x] Compiled the implementation and ran 180 existing tests successfully.
- [x] Documented the verification results. No public API changes.
- [ ] DevOps re-enables the mapper suite and CI passes before merge.

The mapper runs in memory and adds no HTTP endpoints, resource access or logging.
