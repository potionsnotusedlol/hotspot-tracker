package ru.moscow.hotspot_tracker.main.importing;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/**
 * Configurable mapping from CSV columns to target fields (FR-IMP-03).
 * Contract: issue #23. Implementation: issue #32.
 *
 * <p>The caller passes the dataset configuration and the first header record to
 * {@link #resolve}. The resulting plan is reused for records from the same file.
 * {@link #map} then maps one record per call. The mapper does not manage file state,
 * accumulate records, read CSV files, or write to the database.
 *
 * <p>Both operations accept a {@link CsvRecordReader.Record}: the first header record
 * for {@code resolve}, and the next data record, together with the plan, for {@code map}.
 * The mapper uses {@code fields()}, {@code number()}, and {@code sourceLine()} without
 * parsing the CSV again. The reader numbers nonblank logical records from 1, including
 * headers. The caller skips the configured number of header records. The first header
 * contains column names and the optional second header contains data.mos.ru labels.
 * Both count toward record numbering and neither produces a mapped result.
 *
 * <p>Build a new plan for each file, even when reusing the dataset configuration,
 * because column order can change. Headerless files, loading configuration from YAML
 * or JSON, and identifying the dataset from file contents are outside this API.
 *
 * <p>Values remain strings. Whitespace, empty strings, and Unicode are preserved.
 * Type conversion, default values, business validation (FR-IMP-05), normalization
 * (FR-IMP-06), COPY, and upsert (FR-IMP-04) are handled later. Target names are keys
 * in the import schema, not arbitrary SQL. The calling layer checks them against
 * the database schema.
 */
public final class CsvColumnMapper {

    /**
     * Maps one named source column to one target field.
     * Names are matched exactly, with no case folding, trimming, or character replacement.
     *
     * @param sourceColumn the source column name, neither null nor blank
     * @param targetField the target field key, neither null nor blank
     */
    public record ColumnMapping(String sourceColumn, String targetField) {
        /**
         * Validates the names without normalizing them.
         *
         * @throws NullPointerException if either name is null
         * @throws IllegalArgumentException if either name is blank
         */
        public ColumnMapping {
            Objects.requireNonNull(sourceColumn, "sourceColumn");
            Objects.requireNonNull(targetField, "targetField");
            requireNonBlank(sourceColumn, "sourceColumn");
            requireNonBlank(targetField, "targetField");
        }
    }

    /**
     * Configuration for a dataset, independent of the order of its CSV columns.
     * Every configured source column must exist in the header. Whether a value is
     * optional is determined by downstream validation. Unmapped columns are ignored
     * for mapping but still count toward the record width.
     *
     * @param datasetId the dataset identifier, neither null nor blank
     * @param columns a nonempty list of mappings with no null elements and unique
     *                target field keys. One source column may feed multiple distinct targets
     * @param headerRecords the number of header records, either 1 or 2. The first contains
     *                      column names and the optional second contains descriptive labels
     * @param trailingTechnicalColumn if true, the last column must have an empty header
     *                                name and an empty value in every data record.
     *                                It is excluded from the result only when enabled
     */
    public record Options(
            String datasetId, List<ColumnMapping> columns, int headerRecords, boolean trailingTechnicalColumn) {
        /**
         * Validates the configuration before any header is inspected and stores an
         * immutable copy of the mapping list. Later changes to the original list do not
         * affect the configuration.
         *
         * @throws NullPointerException if the dataset identifier, list, or any element is null
         * @throws IllegalArgumentException if the dataset identifier is blank, the list is empty,
         *         a target field key is repeated, or the header count is neither 1 nor 2
         */
        public Options {
            Objects.requireNonNull(datasetId, "datasetId");
            columns = List.copyOf(columns);
            requireNonBlank(datasetId, "datasetId");
            if (columns.isEmpty()) {
                throw new IllegalArgumentException("columns must not be empty");
            }
            if (headerRecords != 1 && headerRecords != 2) {
                throw new IllegalArgumentException("headerRecords must be 1 or 2");
            }
            var targets = new HashSet<String>();
            for (ColumnMapping column : columns) {
                if (!targets.add(column.targetField())) {
                    throw new IllegalArgumentException("Duplicate target field");
                }
            }
        }
    }

    /**
     * An immutable mapping plan for a specific file header.
     *
     * @param options the dataset configuration, not null
     * @param header an immutable snapshot of the complete header, including the technical column
     * @param sourceIndexes zero-based source column indexes in configuration order.
     *                      The list has one non-null index per mapping, and each index
     *                      points to the exact source column name for that mapping
     */
    public record ResolvedMapping(Options options, List<String> header, List<Integer> sourceIndexes) {
        /**
         * Makes defensive copies of the lists and validates the entire plan.
         * Uses the same header checks as {@link CsvColumnMapper#resolve}. Direct construction
         * enforces the same checks on indexes, names, the technical column, and configuration.
         *
         * @throws NullPointerException if an argument or any list element is null
         * @throws ConfigurationException if the header or indexes are inconsistent with the configuration
         */
        public ResolvedMapping {
            Objects.requireNonNull(options, "options");
            header = List.copyOf(header);
            sourceIndexes = List.copyOf(sourceIndexes);
            List<Integer> expected = resolveIndexes(options, header);
            if (!sourceIndexes.equals(expected)) {
                throw new ConfigurationException(options.datasetId(), ConfigurationFailure.INVALID_PLAN);
            }
        }
    }

    /**
     * The result for one record, for downstream validation and staging.
     *
     * @param number the original one-based logical record number, including headers and
     *               gaps due to reader rejections. The record is never renumbered
     * @param sourceLine the original one-based physical line where the record starts
     * @param values target field keys and original string values, with no null keys or values.
     *               Iteration follows configuration order and empty strings are preserved
     */
    public record MappedRecord(long number, long sourceLine, Map<String, String> values) {
        /**
         * Validates the metadata and makes an immutable snapshot of the values that
         * preserves their iteration order.
         *
         * @throws NullPointerException if the map or any of its keys or values is null
         * @throws IllegalArgumentException if the record number or source line is less than 1
         */
        public MappedRecord {
            Objects.requireNonNull(values, "values");
            var snapshot = new LinkedHashMap<String, String>();
            values.forEach((key, value) ->
                    snapshot.put(Objects.requireNonNull(key, "targetField"), Objects.requireNonNull(value, "value")));
            requireMetadata(number, sourceLine);
            values = Collections.unmodifiableMap(snapshot);
        }
    }

    /** The reason a configuration, header, or manually constructed plan was rejected. */
    public enum ConfigurationFailure {
        /** The header is empty or contains a blank name outside the technical column. */
        INVALID_HEADER,
        /** The expected final column with an empty name is missing. */
        INVALID_TECHNICAL_COLUMN,
        /** A nonempty header name is repeated, even if the column is unused. */
        DUPLICATE_HEADER,
        /** A configured source column name is absent from the header. */
        MISSING_SOURCE_COLUMN,
        /** The index count is wrong or an index does not match its configured source column. */
        INVALID_PLAN
    }

    /** The reason an individual syntactically valid CSV record was rejected. */
    public enum RecordFailure {
        /** The number of fields does not match the full width of the original header. */
        FIELD_COUNT_MISMATCH,
        /** The configured trailing technical column contains a nonempty value. */
        NON_EMPTY_TECHNICAL_COLUMN
    }

    /**
     * A fatal error during plan preparation, before data records are mapped.
     * No plan is returned. The configuration or header must be corrected before mapping
     * can proceed. The message includes the dataset identifier and reason and omits data values.
     */
    public static final class ConfigurationException extends IllegalArgumentException {
        private static final long serialVersionUID = 1L;
        private final ConfigurationFailure reason;

        /**
         * Creates an exception with a machine-readable reason.
         *
         * @param datasetId the dataset identifier, neither null nor blank
         * @param reason the reason, not null
         * @throws NullPointerException if either argument is null
         * @throws IllegalArgumentException if the dataset identifier is blank
         */
        public ConfigurationException(String datasetId, ConfigurationFailure reason) {
            super(configurationMessage(datasetId, reason));
            this.reason = reason;
        }

        /**
         * Provides the machine-readable reason for this failure.
         *
         * @return the reason for the failure
         */
        public ConfigurationFailure reason() {
            return reason;
        }
    }

    /**
     * A failure for a single record, which the caller may reject and then continue
     * the import. The mapper does not invoke handlers or skip records on its own.
     * The message includes the dataset identifier, record number, source line, and
     * reason and omits field values. The caller retains the original record for
     * reporting (FR-IMP-08).
     */
    public static final class RecordMappingException extends Exception {
        private static final long serialVersionUID = 1L;
        private final RecordFailure reason;
        private final long number;
        private final long sourceLine;

        /**
         * Creates a diagnostic exception for one record.
         *
         * @param datasetId the dataset identifier, neither null nor blank
         * @param number the original one-based record number
         * @param sourceLine the original one-based physical line where the record starts
         * @param reason the reason, not null
         * @throws NullPointerException if the dataset identifier or reason is null
         * @throws IllegalArgumentException if the dataset identifier is blank or the record
         *         number or source line is less than 1
         */
        public RecordMappingException(String datasetId, long number, long sourceLine, RecordFailure reason) {
            super(recordMessage(datasetId, number, sourceLine, reason));
            this.reason = reason;
            this.number = number;
            this.sourceLine = sourceLine;
        }

        /**
         * Provides the machine-readable reason for this failure.
         *
         * @return the reason for the failure
         */
        public RecordFailure reason() {
            return reason;
        }

        /**
         * Provides the record number assigned by the reader.
         *
         * @return the original record number
         */
        public long number() {
            return number;
        }

        /**
         * Provides the source line assigned by the reader.
         *
         * @return the physical line where the record starts
         */
        public long sourceLine() {
            return sourceLine;
        }
    }

    /**
     * Resolves column names once, against the first header record of a file.
     *
     * <p>Columns can appear in any order. The entire header is checked before a plan is built.
     * It must contain at least one named column and cannot contain null names. When
     * {@code trailingTechnicalColumn} is enabled, the last column must have an exactly
     * empty name and is excluded from name lookup. Otherwise, an empty name is an error.
     * All other names must be nonblank and unique. Every configured source name must be
     * present. Unmapped named columns are allowed. Header names are kept as supplied.
     *
     * <p>If several checks fail, the order of precedence is {@code INVALID_HEADER},
     * {@code INVALID_TECHNICAL_COLUMN}, {@code DUPLICATE_HEADER}, then
     * {@code MISSING_SOURCE_COLUMN}. When a {@code ResolvedMapping} is validated,
     * {@code INVALID_PLAN} comes after the header checks. Nulls are checked before
     * content validation. Indexes are stored in configuration order. Data records and
     * database objects are neither read nor changed.
     *
     * @param options the dataset configuration, not null
     * @param header the first header record, not null. Its {@code number()} is 1,
     *               its {@code sourceLine()} is at least 1, and its {@code fields()}
     *               contain the column names
     * @return an immutable, validated mapping plan, never null
     * @throws NullPointerException if either argument is null
     * @throws IllegalArgumentException if the header record number is not 1 or the
     *         source line is less than 1. Metadata is checked before header content
     * @throws ConfigurationException if the header does not match the configuration
     */
    public ResolvedMapping resolve(Options options, CsvRecordReader.Record header) {
        Objects.requireNonNull(options, "options");
        Objects.requireNonNull(header, "header");
        requireMetadata(header.number(), header.sourceLine());
        if (header.number() != 1) {
            throw new IllegalArgumentException("Header record number must be 1");
        }
        return new ResolvedMapping(options, header.fields(), resolveIndexes(options, header.fields()));
    }

    /**
     * Maps one data record using an existing plan.
     *
     * <p>The caller has already skipped the configured header records. The record number
     * must exceed {@code mapping.options().headerRecords()}. Passing a header is a caller
     * error. The record width must equal {@code mapping.header().size()}, including the
     * technical and unmapped columns. Width is checked before the technical column's
     * value. Even a single space in the technical column is a nonempty value and cannot
     * be silently discarded. Values in the remaining unmapped columns are ignored.
     *
     * <p>Empty values in mapped fields are preserved. Required values and types are
     * validated downstream. The result contains exactly the configured target fields,
     * in configuration order, with the original metadata. Later changes to inputs
     * cannot change results already returned. The mapper does not accumulate records.
     * Memory use is limited to the plan and the current result, regardless of file size.
     *
     * <p>After a {@link RecordMappingException}, the caller can report the rejection
     * and call {@code map} for the next record with the same plan. CSV syntax errors
     * are handled by the reader before mapping. Handler exceptions stop the import
     * according to the reader contract. The mapper calls neither the reader nor its handlers.
     *
     * @param mapping the immutable plan for this file, not null
     * @param record the reader record, not null. Its {@code number()} exceeds the
     *               header count, its {@code sourceLine()} is at least 1, and its
     *               {@code fields()} contain the original values
     * @return an immutable result with the original string values, never null
     * @throws NullPointerException if the plan or record is null
     * @throws IllegalArgumentException if the metadata is invalid or the record number
     *         belongs to a header
     * @throws RecordMappingException if the width differs from the header or the
     *         technical column is nonempty
     */
    public MappedRecord map(ResolvedMapping mapping, CsvRecordReader.Record record) throws RecordMappingException {
        Objects.requireNonNull(mapping, "mapping");
        Objects.requireNonNull(record, "record");
        requireMetadata(record.number(), record.sourceLine());
        Options options = mapping.options();
        if (record.number() <= options.headerRecords()) {
            throw new IllegalArgumentException("Header record cannot be mapped as data");
        }
        List<String> fields = record.fields();
        if (fields.size() != mapping.header().size()) {
            throw new RecordMappingException(
                    options.datasetId(), record.number(), record.sourceLine(), RecordFailure.FIELD_COUNT_MISMATCH);
        }
        if (options.trailingTechnicalColumn() && !fields.get(fields.size() - 1).isEmpty()) {
            throw new RecordMappingException(
                    options.datasetId(),
                    record.number(),
                    record.sourceLine(),
                    RecordFailure.NON_EMPTY_TECHNICAL_COLUMN);
        }
        var values = new LinkedHashMap<String, String>();
        for (int i = 0; i < options.columns().size(); i++) {
            values.put(
                    options.columns().get(i).targetField(),
                    fields.get(mapping.sourceIndexes().get(i)));
        }
        return new MappedRecord(record.number(), record.sourceLine(), values);
    }

    /** Validates the entire header before looking up columns, preserving error precedence. */
    private static List<Integer> resolveIndexes(Options options, List<String> header) {
        int namedColumns = header.size() - (options.trailingTechnicalColumn() ? 1 : 0);
        if (namedColumns < 1) {
            throw new ConfigurationException(options.datasetId(), ConfigurationFailure.INVALID_HEADER);
        }
        for (int i = 0; i < namedColumns; i++) {
            if (header.get(i).isBlank()) {
                throw new ConfigurationException(options.datasetId(), ConfigurationFailure.INVALID_HEADER);
            }
        }
        if (options.trailingTechnicalColumn() && !header.get(header.size() - 1).isEmpty()) {
            throw new ConfigurationException(options.datasetId(), ConfigurationFailure.INVALID_TECHNICAL_COLUMN);
        }
        var indexesByName = new HashMap<String, Integer>();
        for (int i = 0; i < namedColumns; i++) {
            if (indexesByName.put(header.get(i), i) != null) {
                throw new ConfigurationException(options.datasetId(), ConfigurationFailure.DUPLICATE_HEADER);
            }
        }
        var indexes = new ArrayList<Integer>(options.columns().size());
        for (ColumnMapping column : options.columns()) {
            Integer index = indexesByName.get(column.sourceColumn());
            if (index == null) {
                throw new ConfigurationException(options.datasetId(), ConfigurationFailure.MISSING_SOURCE_COLUMN);
            }
            indexes.add(index);
        }
        return indexes;
    }

    private static void requireNonBlank(String value, String name) {
        if (value.isBlank()) {
            throw new IllegalArgumentException(name + " must not be blank");
        }
    }

    private static void requireMetadata(long number, long sourceLine) {
        if (number < 1 || sourceLine < 1) {
            throw new IllegalArgumentException("number and sourceLine must be positive");
        }
    }

    private static String configurationMessage(String datasetId, ConfigurationFailure reason) {
        Objects.requireNonNull(datasetId, "datasetId");
        Objects.requireNonNull(reason, "reason");
        requireNonBlank(datasetId, "datasetId");
        return "Dataset " + datasetId + ": " + reason;
    }

    private static String recordMessage(String datasetId, long number, long sourceLine, RecordFailure reason) {
        Objects.requireNonNull(datasetId, "datasetId");
        Objects.requireNonNull(reason, "reason");
        requireNonBlank(datasetId, "datasetId");
        requireMetadata(number, sourceLine);
        return "Dataset " + datasetId + ": record " + number + ", source line " + sourceLine + ": " + reason;
    }
}
