package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.CharBuffer;
import java.nio.channels.SeekableByteChannel;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.Charset;
import java.nio.charset.CoderResult;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Objects;
import java.util.Optional;

/**
 * Selects the charset and delimiter before CSV reading for FR-IMP-02.
 *
 * <p>Each setting can be supplied explicitly or selected automatically.
 * Automatic detection uses a bounded sample and is heuristic.
 *
 * <p>Pass the selected values to {@link CsvRecordReader#read}. The resolver
 * leaves record processing, header handling, and domain validation to the caller.
 */
public final class CsvFormatResolver {

    private static final Charset WINDOWS_1251 = Charset.forName("windows-1251");
    private static final char[] DELIMITERS = {';', ',', '\t', '|'};

    /**
     * Configures format selection and the limits of the file sample.
     *
     * <p>An empty {@link Optional} requests automatic selection. The charset
     * must be UTF-8 or Windows-1251, including equivalent aliases.
     *
     * @param charset explicit charset or an empty optional for automatic selection
     * @param delimiter explicit delimiter or an empty optional for automatic selection.
     *                  Explicit delimiters may differ from the automatic candidates.
     *                  A double quote, CR, or LF is invalid.
     * @param maxProbeBytes maximum number of prefix bytes to read, at least 4,
     *                      including the BOM and any read-ahead
     * @param maxSampleRecords maximum number of complete, nonblank logical records
     *                         to inspect per delimiter candidate, at least 2
     */
    public record Options(
            Optional<Charset> charset, Optional<Character> delimiter, int maxProbeBytes, int maxSampleRecords) {

        /**
         * Validates and creates options without accessing a file.
         *
         * @param charset explicit charset or an empty optional for automatic selection
         * @param delimiter explicit delimiter or an empty optional for automatic selection
         * @param maxProbeBytes byte limit for the file prefix
         * @param maxSampleRecords record limit for delimiter detection
         * @throws NullPointerException if either optional is {@code null}
         * @throws IllegalArgumentException if the charset, delimiter, or a limit is invalid
         */
        public Options {
            Objects.requireNonNull(charset, "charset");
            Objects.requireNonNull(delimiter, "delimiter");
            if (charset.isPresent()
                    && !charset.get().equals(StandardCharsets.UTF_8)
                    && !charset.get().equals(WINDOWS_1251)) {
                throw new IllegalArgumentException("Only UTF-8 and Windows-1251 are supported");
            }
            if (delimiter.isPresent()
                    && (delimiter.get() == '"' || delimiter.get() == '\r' || delimiter.get() == '\n')) {
                throw new IllegalArgumentException("Invalid delimiter");
            }
            if (maxProbeBytes < 4 || maxSampleRecords < 2) {
                throw new IllegalArgumentException("Sample requires at least 4 bytes and 2 records");
            }
        }
    }

    /**
     * Holds the selected CSV format and the basis for each selection.
     *
     * @param charset selected UTF-8 or Windows-1251 charset
     * @param delimiter selected field separator
     * @param charsetSource basis for selecting the charset
     * @param delimiterSource basis for selecting the delimiter
     */
    public record Format(
            Charset charset, char delimiter, SelectionSource charsetSource, SelectionSource delimiterSource) {}

    /** Identifies how an individual format setting was selected. */
    public enum SelectionSource {
        /** The caller supplied the setting. */
        EXPLICIT,
        /** A leading UTF-8 BOM determined the charset. Applies only to charset selection. */
        BOM,
        /** The setting was selected from a bounded file prefix. */
        SAMPLE
    }

    /** Identifies why format resolution failed. */
    public enum FailureReason {
        /** The file begins with an unsupported BOM, such as UTF-16 or UTF-32. */
        UNSUPPORTED_BOM,
        /** A UTF-8 BOM conflicts with an explicit Windows-1251 charset. */
        BOM_CONFLICT,
        /** The sampled prefix cannot be decoded strictly with the chosen charset. */
        INVALID_ENCODING,
        /** The sample has fewer than two complete nonblank records or no suitable delimiter. */
        INSUFFICIENT_SAMPLE,
        /** More than one delimiter fits the sample and requires an explicit choice. */
        AMBIGUOUS_DELIMITER
    }

    /**
     * Reports a format resolution failure separately from file access failures.
     *
     * <p>The message includes the path, reason, and guidance for resolving the
     * failure. A decoding failure retains its cause. The exception does not
     * retain the sampled CSV content.
     */
    public static final class FormatResolutionException extends IOException {
        private static final long serialVersionUID = 1L;

        /**
         * Machine-readable reason for the failure.
         *
         * @serial the format resolution failure category
         */
        private final FailureReason reason;

        /**
         * Physical line associated with the failure.
         *
         * @serial one-based physical line, or 0 when no specific line applies
         */
        private final long sourceLine;

        /**
         * Creates a diagnostic exception for a failed format selection.
         *
         * @param path path to the CSV file
         * @param reason reason format selection failed
         * @param sourceLine one-based physical line of the first undecodable input
         *                   for {@link FailureReason#INVALID_ENCODING}, or 0 if inapplicable
         * @param cause original decoding failure, or {@code null} when there is none
         * @throws NullPointerException if the path or reason is {@code null}
         */
        public FormatResolutionException(Path path, FailureReason reason, long sourceLine, Throwable cause) {
            super(buildErrorMessage(path, reason, sourceLine), cause);
            this.reason = reason;
            this.sourceLine = sourceLine;
        }

        /**
         * Returns the machine-readable failure reason.
         *
         * @return the failure reason
         */
        public FailureReason reason() {
            return reason;
        }

        /**
         * Returns the physical line associated with the failure.
         *
         * @return the one-based physical line, counting CRLF as one line break,
         *         or 0 if no specific line applies
         */
        public long sourceLine() {
            return sourceLine;
        }
    }

    /**
     * Resolves a CSV format from explicit settings and, when needed, a file prefix.
     *
     * <p>If both settings are explicit, returns them with source
     * {@link SelectionSource#EXPLICIT} without opening the file. File existence,
     * BOM compatibility, and decoding are checked later when the file is read.
     *
     * <p>If either setting is automatic, opens the file within this call and
     * closes it on success or failure. The sample is bounded by
     * {@link Options#maxProbeBytes()}, including any read-ahead. Memory is bounded
     * by the sample size and working buffers. An unclosed quote cannot extend
     * the sample beyond the byte limit.
     *
     * <p>Charset selection. UTF-16 and UTF-32 BOMs are rejected. A UTF-8 BOM selects
     * UTF-8 when the charset is automatic and conflicts with explicit Windows-1251.
     * Explicit UTF-8 retains its explicit source even when a BOM is present.
     * With no BOM, automatic selection tries strict UTF-8 first, including for
     * ASCII, then strict Windows-1251. If both fail, the reported decoding error
     * is for Windows-1251. An explicit charset has no fallback. Decoding uses no
     * replacement characters. An incomplete byte sequence at the sampling limit
     * is ignored for detection and still counts against the byte budget. At
     * actual EOF, an incomplete sequence is an error.
     *
     * <p>The entire sampled prefix is decoded even if the delimiter record
     * limit is reached earlier. A valid UTF-8 sample provides evidence only about
     * that prefix. Mixed or unusual inputs may require an explicit setting or
     * correction of the source file.
     *
     * <p>Delimiter selection. The candidates are semicolon, comma, tab, and
     * vertical bar. Each is evaluated against the same decoded prefix using CSV
     * quoting and line-break rules. The resolver skips blank physical lines
     * outside quotes and examines up to {@link Options#maxSampleRecords()}
     * complete nonblank logical records. A record at actual EOF can be complete
     * without a line break if its quotes are closed. A partial record at the
     * sample boundary is excluded.
     *
     * <p>A candidate must produce at least two records with the same field count,
     * greater than one, and valid CSV syntax in the analyzed portion. Headers
     * from data.mos.ru count as ordinary records, including any trailing empty
     * field. Delimiters within quotes do not split fields. Syntax errors in a
     * complete record disqualify the candidate without recovery. The resolver
     * selects one eligible candidate with source {@link SelectionSource#SAMPLE}. Multiple candidates cause
     * {@link FailureReason#AMBIGUOUS_DELIMITER}, and none causes
     * {@link FailureReason#INSUFFICIENT_SAMPLE}. Empty, single-record, and
     * single-column inputs need an explicit delimiter. The resolver does not
     * validate CSV structure for an explicit delimiter. Charset errors take
     * precedence over delimiter errors.
     *
     * <p>The CSV reader later opens the file from the start and validates the
     * remaining bytes. The caller must keep the file unchanged between these calls.
     *
     * @param path path to the CSV file
     * @param options independent selection settings and sample limits
     * @return the selected charset and delimiter with the source of each value
     * @throws NullPointerException if the path or options is {@code null}
     * @throws FormatResolutionException if detection is inconclusive, the BOM is
     *         unsupported or conflicts with the charset, or the sample cannot be decoded
     * @throws IOException if opening, reading, or closing the file fails
     */
    public Format resolve(Path path, Options options) throws IOException {
        Objects.requireNonNull(path, "path");
        Objects.requireNonNull(options, "options");
        if (options.charset().isPresent() && options.delimiter().isPresent()) {
            return new Format(
                    options.charset().get(),
                    options.delimiter().get(),
                    SelectionSource.EXPLICIT,
                    SelectionSource.EXPLICIT);
        }
        try (SeekableByteChannel channel = Files.newByteChannel(path)) {
            ByteBuffer sample = readSample(channel, options.maxProbeBytes());
            boolean complete = channel.position() == channel.size();
            int bomLength = detectBom(path, sample);
            Charset charset = resolveCharset(path, options, sample, complete, bomLength);
            String text = decodeSample(path, sample, charset, complete, bomLength);
            char delimiter = options.delimiter().isPresent()
                    ? options.delimiter().get()
                    : resolveDelimiter(path, text, complete, options.maxSampleRecords());
            SelectionSource charsetSource = options.charset().isPresent()
                    ? SelectionSource.EXPLICIT
                    : bomLength > 0 ? SelectionSource.BOM : SelectionSource.SAMPLE;
            return new Format(
                    charset,
                    delimiter,
                    charsetSource,
                    options.delimiter().isPresent() ? SelectionSource.EXPLICIT : SelectionSource.SAMPLE);
        }
    }

    /** Reads a file prefix without reading past the byte limit. */
    private static ByteBuffer readSample(SeekableByteChannel channel, int limit) throws IOException {
        ByteBuffer bytes = ByteBuffer.allocate((int) Math.min(channel.size(), limit));
        while (bytes.hasRemaining() && channel.read(bytes) != -1) {
            // The channel writes only to the remaining space in the bounded buffer.
        }
        return bytes.flip();
    }

    /** Returns the UTF-8 BOM length and rejects UTF-16 or UTF-32 BOMs. */
    private static int detectBom(Path path, ByteBuffer bytes) throws FormatResolutionException {
        int size = bytes.remaining();
        if (size >= 2) {
            int first = bytes.get(0) & 255;
            int second = bytes.get(1) & 255;
            if ((first == 255 && second == 254)
                    || (first == 254 && second == 255)
                    || (size >= 4
                            && first == 0
                            && second == 0
                            && (bytes.get(2) & 255) == 254
                            && (bytes.get(3) & 255) == 255)) {
                throw new FormatResolutionException(path, FailureReason.UNSUPPORTED_BOM, 0, null);
            }
        }
        return size >= 3 && (bytes.get(0) & 255) == 239 && (bytes.get(1) & 255) == 187 && (bytes.get(2) & 255) == 191
                ? 3
                : 0;
    }

    /** Selects a charset and uses fallback only for automatic selection. */
    private static Charset resolveCharset(Path path, Options options, ByteBuffer bytes, boolean complete, int bomLength)
            throws IOException {
        if (bomLength > 0) {
            if (options.charset().isPresent() && !options.charset().get().equals(StandardCharsets.UTF_8)) {
                throw new FormatResolutionException(path, FailureReason.BOM_CONFLICT, 0, null);
            }
            return StandardCharsets.UTF_8;
        }
        if (options.charset().isPresent()) {
            return options.charset().get();
        }
        try {
            decodeSample(path, bytes, StandardCharsets.UTF_8, complete, 0);
            return StandardCharsets.UTF_8;
        } catch (FormatResolutionException exception) {
            decodeSample(path, bytes, WINDOWS_1251, complete, 0);
            return WINDOWS_1251;
        }
    }

    /** Decodes the prefix and tolerates incomplete input only at the sampling limit. */
    private static String decodeSample(Path path, ByteBuffer sample, Charset charset, boolean complete, int bomLength)
            throws FormatResolutionException {
        ByteBuffer bytes = sample.asReadOnlyBuffer();
        bytes.position(bomLength);
        var decoder = charset.newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT);
        CharBuffer chars = CharBuffer.allocate(bytes.remaining());
        CoderResult result = decoder.decode(bytes, chars, complete);
        if (result.isError()) {
            chars.flip();
            long line = 1;
            boolean previousCr = false;
            while (chars.hasRemaining()) {
                char c = chars.get();
                if (c == '\r' || (c == '\n' && !previousCr)) line++;
                previousCr = c == '\r';
            }
            try {
                result.throwException();
            } catch (CharacterCodingException cause) {
                throw new FormatResolutionException(path, FailureReason.INVALID_ENCODING, line, cause);
            }
        }
        return chars.flip().toString();
    }

    /** Selects a delimiter only when exactly one candidate qualifies. */
    private static char resolveDelimiter(Path path, String text, boolean complete, int limit)
            throws FormatResolutionException {
        int matches = 0;
        char selected = 0;
        for (char candidate : DELIMITERS) {
            if (evaluateDelimiter(text, complete, limit, candidate)) {
                matches++;
                selected = candidate;
            }
        }
        if (matches != 1) {
            throw new FormatResolutionException(
                    path,
                    matches == 0 ? FailureReason.INSUFFICIENT_SAMPLE : FailureReason.AMBIGUOUS_DELIMITER,
                    0,
                    null);
        }
        return selected;
    }

    /** Checks the syntax and field counts of the first complete nonblank records. */
    private static boolean evaluateDelimiter(String text, boolean complete, int limit, char delimiter) {
        // 0 = start of field, 1 = unquoted field, 2 = inside quotes, 3 = after a closing quote.
        int state = 0;
        int fields = 1;
        int expected = 0;
        int records = 0;
        boolean started = false;
        boolean malformed = false;
        for (int i = 0; i <= text.length(); i++) {
            boolean eof = i == text.length();
            if (eof && !complete) break;
            char c = eof ? '\n' : text.charAt(i);
            // A CRLF pair is processed at its CR, including inside quoted fields.
            if (!eof && c == '\n' && i > 0 && text.charAt(i - 1) == '\r') continue;
            boolean newline = c == '\r' || c == '\n';
            if (eof && state == 2) return false;
            if (newline && state != 2) {
                if (started) {
                    if (malformed || fields <= 1 || (expected != 0 && fields != expected)) return false;
                    expected = fields;
                    records++;
                    if (records == limit) return true;
                }
                state = 0;
                fields = 1;
                started = false;
            } else if (!malformed) {
                started = true;
                if (state == 2) {
                    if (c == '"') state = 3;
                } else if (c == delimiter) {
                    fields++;
                    state = 0;
                } else if ((state == 1 && c == '"') || (state == 3 && c != '"')) {
                    // Reject only at a record boundary. A byte-limited tail is excluded.
                    malformed = true;
                } else if (c == '"') {
                    state = 2;
                } else {
                    state = 1;
                }
            }
        }
        return records >= 2;
    }

    /** Builds a diagnostic message without including sampled CSV content. */
    private static String buildErrorMessage(Path path, FailureReason reason, long line) {
        Objects.requireNonNull(path, "path");
        Objects.requireNonNull(reason, "reason");
        String advice = switch (reason) {
            case INSUFFICIENT_SAMPLE -> "Specify the delimiter explicitly or increase the sample limits.";
            case AMBIGUOUS_DELIMITER -> "Specify the delimiter explicitly.";
            case UNSUPPORTED_BOM -> "Convert the file to UTF-8 or Windows-1251.";
            case BOM_CONFLICT -> "Use UTF-8 for a file with a UTF-8 BOM.";
            case INVALID_ENCODING -> "Check the encoding setting or repair the file.";
        };
        return path + ": " + reason + (line > 0 ? " at line " + line : "") + ". " + advice;
    }
}
