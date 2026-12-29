package ru.moscow.hotspot_tracker.main.importing;

/**
 * FR-IMP-06 (#100). Dataset-specific normalization before staging. Review target values against
 * OpenAPI and the proposed FR-DB-02 types (PR #97). No database writes or row accounting.
 */
@FunctionalInterface
public interface CsvValueNormalizer {
    /**
     * Result of normalizing a single mapped row.
     *
     * @param record immutable normalized result, null on a value error
     * @param field original source column on error, otherwise null
     * @param message safe diagnostic without raw data on error, otherwise null
     */
    record Result(CsvColumnMapper.MappedRecord record, String field, String message) {}

    /**
     * Preserves number, sourceLine, key order and external ID. Never mutates the input.
     * Strip surrounding whitespace and collapse internal whitespace runs to one space in
     * names and addresses only. Preserve case, punctuation, house numbers and Unicode letters such as U+0451.
     * Keep SSIDs and coordinates unchanged. Reapplying normalization yields the same values.
     *
     * <p>Map the Wi-Fi FunctionFlag value for an operating location to ACTIVE. Map transport aliases through the
     * dataset dictionary to BUS, TRAM, ELECTRIC_BUS, MCC, MCD or METRO. Preserve canonical values.
     * Return a field diagnostic for unrecognized values instead of guessing a transport type.
     * The caller handles rejection and retains the original row. Multi-mode input and remaining
     * status aliases require dictionary review before implementation.
     *
     * @param dataset configured OpenAPI ImportDataset identifier
     * @param row mapped record with dataset-specific target keys
     * @return normalized record or a diagnostic, never both
     * @throws NullPointerException if either argument is null
     * @throws IllegalArgumentException if the dataset is unsupported
     * @throws IllegalStateException if the required dictionary is unavailable
     */
    Result normalize(String dataset, CsvColumnMapper.MappedRecord row);
}
