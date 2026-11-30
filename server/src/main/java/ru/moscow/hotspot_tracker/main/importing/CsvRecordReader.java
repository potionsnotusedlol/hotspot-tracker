package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.io.InputStream;
import java.io.Reader;
import java.nio.ByteBuffer;
import java.nio.CharBuffer;
import java.nio.charset.Charset;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CoderResult;
import java.nio.charset.CodingErrorAction;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/**
 * Streams CSV records for FR-IMP-01, FR-IMP-05, and FR-IMP-08.
 *
 * <p>The reader does not accumulate the file, accepted records, or rejections.
 * The caller sets limits on the current field and record. Handlers run
 * synchronously, and the caller controls the memory used by any data they retain.
 *
 * <p>The caller supplies the charset (including UTF-8 or Windows-1251) and
 * delimiter. Format detection, column mapping, domain validation, and database
 * writes are handled outside this reader.
 *
 * <p>For data.mos.ru CSV files, a trailing delimiter produces a final empty field.
 * Both header rows (English codes and Russian labels) are delivered as ordinary
 * records. The caller identifies the headers and removes the final column if the
 * dataset schema marks it as technical. A final empty field can also be data.
 *
 * <p>Choose limits based on the dataset schema, available memory, and the number
 * of concurrent imports. This API sets no defaults or safe heap budget. Positive
 * limits can still exhaust the heap if they are too large. Allow for object
 * overhead, copies of field values, and buffers used for rejection reports.
 *
 * <p>Input and decoding are buffered. NFR-PERF-04 sets a target of one million
 * rows within ten minutes for the full import pipeline on the target environment.
 * Measure runtime and peak memory before acceptance, including with an unclosed
 * quoted field.
 */
public final class CsvRecordReader {

    /**
     * An accepted logical record with an immutable snapshot of its field values.
     *
     * <p>Enclosing quotes are removed, doubled quotes decode to one quote, spaces
     * are preserved, and line breaks within fields are normalized to LF.
     *
     * @param number one-based attempt number for a nonblank logical record.
     *               Rejections also consume numbers, so accepted records can have gaps.
     *               Header records count, while skipped blank lines do not.
     * @param sourceLine one-based physical line on which the record starts.
     *                   LF, CRLF, and CR each count as one line break, including inside quotes.
     * @param fields field values in source order, with no {@code null} elements.
     *               An empty field is represented by an empty string.
     */
    public record Record(long number, long sourceLine, List<String> fields) {

        /**
         * Creates a record with a defensive, immutable copy of the fields.
         *
         * @param number record attempt number
         * @param sourceLine physical line on which the record starts
         * @param fields original field values
         * @throws NullPointerException if the list or any element is {@code null}
         */
        public Record {
            fields = List.copyOf(fields);
        }
    }

    /** The reason a logical record was rejected. */
    public enum RejectionReason {
        /** A quote appeared in an unquoted field or an unexpected character followed a closing quote. */
        INVALID_QUOTE,
        /** A quoted field remained open at end of file. */
        UNCLOSED_QUOTE,
        /** A decoded field exceeded its length limit. */
        FIELD_TOO_LONG,
        /** The source record exceeded its length limit. */
        RECORD_TOO_LONG
    }

    /**
     * Describes a rejected record without retaining all of its source text.
     *
     * @param number record attempt number, counted as for {@link Record}
     * @param sourceLine physical line on which the rejected record starts
     * @param errorLine physical line where the error was detected, or the line at
     *                  end of file for an unclosed quote
     * @param reason rejection reason, never {@code null} for a reader-generated rejection
     */
    public record RejectedRecord(long number, long sourceLine, long errorLine, RejectionReason reason) {}

    /** Handles accepted records, including headers, synchronously. */
    @FunctionalInterface
    public interface RecordHandler {

        /**
         * Processes one accepted record. The reader delivers each accepted record
         * once, in file order.
         *
         * @param record accepted record, never {@code null}
         * @throws IOException if the import must stop
         */
        void accept(Record record) throws IOException;
    }

    /**
     * Handles rejections synchronously in file order.
     *
     * <p>The handler can stream rejected text into the FR-IMP-08 import report.
     */
    @FunctionalInterface
    public interface RejectionHandler {

        /**
         * Handles one rejected record, which is delivered only to this handler.
         *
         * <p>The stream contains decoded source text from the start of the attempted
         * record through the recovery boundary, including quotes, delimiters, and
         * original CR and LF characters. It omits the file's initial BOM and adds
         * no line break at end of file. In damaged multiline CSV, the rejected
         * region can span several lines and may extend beyond the original record.
         *
         * <p>End of stream marks the end of this rejected region. The stream is
         * valid only during this call. Closing it leaves the source file open.
         * The handler can read all, some, or none of the text. On normal return,
         * the reader consumes any unread text without accumulating it and
         * invalidates the stream. It retains only a bounded prefix and streams
         * the remaining text from the input.
         *
         * <p>A decoding or I/O error while reading or draining the rejected region
         * aborts the read. The caller is responsible for marking and exporting
         * any partial report.
         *
         * @param rejection error details, never {@code null}
         * @param rejectedText decoded rejection text, never {@code null}.
         *                     It does not guarantee byte-for-byte fidelity.
         * @throws IOException if the import must stop
         */
        void accept(RejectedRecord rejection, Reader rejectedText) throws IOException;
    }

    /**
     * Streams a CSV file to separate handlers for accepted records and rejections.
     *
     * <p>CSV parsing rules
     * <ul>
     *   <li>A leading U+FEFF BOM is skipped. LF, CRLF, and CR are supported.</li>
     *   <li>Blank physical lines outside quoted fields are skipped, including at
     *       the end of the file. A line containing spaces, a delimiter, or an
     *       explicit empty quoted field is a record.</li>
     *   <li>Quoted fields can contain delimiters and line breaks. A doubled quote
     *       represents one quote. Quotes in unquoted fields and unexpected
     *       characters after a closing quote are rejected.</li>
     *   <li>Empty fields are preserved, including after a trailing delimiter.
     *       Spaces are preserved and column counts are not validated.</li>
     *   <li>The final record may omit its terminating line break. Empty files and
     *       files containing only a BOM or blank lines return zero.</li>
     * </ul>
     *
     * <p>Limits and memory. Field length is measured in UTF-16 code units after
     * CSV decoding. A doubled quote and a normalized line break each count as one.
     * Record length is measured in UTF-16 code units of the source CSV after line
     * break normalization, including quotes, delimiters, and internal LF characters,
     * and excluding the initial BOM and terminating line break. The record limit
     * also bounds the number of small or empty fields. Internal memory is bounded
     * by the current record and fixed input buffers, independent of file size.
     * The reader checks limits before adding to its parsing buffers. A length equal
     * to its limit is allowed.
     *
     * <p>Rejection and recovery. The first offending character determines the reason.
     * At that character, the order of precedence is {@link RejectionReason#RECORD_TOO_LONG},
     * {@link RejectionReason#FIELD_TOO_LONG}, then {@link RejectionReason#INVALID_QUOTE}.
     * An open quote at end of file produces {@link RejectionReason#UNCLOSED_QUOTE}
     * if the record has yet to be rejected. Each failed attempt produces one
     * rejection. After the handler returns, the reader skips any unread rejected
     * text without accumulating it through the next physical line break, regardless
     * of quoting. A line break on which the error is found serves as the recovery
     * boundary. Reading resumes on the next line or ends at EOF. Additional syntax
     * errors during recovery produce no extra rejections.
     *
     * <p>Recovery from damaged multiline CSV can consume otherwise valid lines
     * before the error is detected. Remaining fragments may be treated as
     * separate attempts. The limits bound buffering even if a quote never closes.
     *
     * <p>Failures and resources. Malformed or unmappable bytes cause an
     * {@link IOException} with the path, charset, physical line of the decoding
     * failure, and original exception as its cause. The decoder exposes valid
     * characters before reporting the failure. The line is based on processed
     * characters. I/O failures and exceptions from either handler stop reading.
     * Handler exceptions are propagated unchanged. The file is closed on success
     * and on failure. Calls already made to handlers are not rolled back.
     *
     * @param path path to the CSV file, not {@code null}
     * @param charset character encoding, not {@code null}
     * @param delimiter field separator. A double quote, CR, or LF is invalid.
     * @param maxFieldLength positive limit on the length of a decoded field
     * @param maxRecordLength positive limit on the length of a source record,
     *                        at least {@code maxFieldLength}
     * @param handler accepted-record handler, not {@code null}
     * @param rejectionHandler rejection handler, not {@code null}
     * @return number of records for which {@code handler} returned normally,
     *         including headers and excluding rejections and skipped blank lines.
     *         On failure, the caller can track partial progress in the handlers.
     * @throws NullPointerException if any reference argument is {@code null}
     * @throws IllegalArgumentException if the delimiter or either limit is invalid
     * @throws IOException if file access, decoding, or a handler fails.
     *                     CSV syntax errors are reported to {@code rejectionHandler}.
     */
    public long read(
            Path path,
            Charset charset,
            char delimiter,
            int maxFieldLength,
            int maxRecordLength,
            RecordHandler handler,
            RejectionHandler rejectionHandler)
            throws IOException {
        validateArguments(path, charset, delimiter, maxFieldLength, maxRecordLength, handler, rejectionHandler);
        long accepted = 0;
        long number = 0;
        try (InputStream stream = Files.newInputStream(path);
                RejectedTextReader input = new RejectedTextReader(stream, path, charset)) {
            int c = input.nextUnit();
            if (c == '\uFEFF') c = input.nextUnit();
            while (c != -1) {
                if (c == '\n') {
                    c = input.nextUnit();
                    continue;
                }
                long sourceLine = input.unitLine;
                number++;
                List<String> fields = new ArrayList<>();
                StringBuilder field = new StringBuilder();
                StringBuilder raw = new StringBuilder();
                // 0 = start of field, 1 = unquoted field, 2 = inside quotes, 3 = after a closing quote.
                int state = 0;
                long recordLength = 0;
                while (true) {
                    if (c == -1 || (c == '\n' && state != 2)) {
                        if (c == -1 && state == 2) {
                            handleRejectedRecord(
                                    input,
                                    raw,
                                    true,
                                    new RejectedRecord(number, sourceLine, input.line, RejectionReason.UNCLOSED_QUOTE),
                                    rejectionHandler);
                        } else {
                            finishField(fields, field);
                            handler.accept(new Record(number, sourceLine, fields));
                            accepted++;
                        }
                        break;
                    }
                    boolean append = state == 2 ? c != '"' : state == 3 ? c == '"' : c != delimiter && c != '"';
                    boolean invalidQuote = (state == 1 && c == '"') || (state == 3 && c != '"' && c != delimiter);
                    RejectionReason reason = checkLimits(
                            recordLength, field.length(), append, invalidQuote, maxFieldLength, maxRecordLength);
                    // Retain only a bounded prefix, including the first character that triggers rejection.
                    raw.append(input.unitText);
                    if (reason != null) {
                        handleRejectedRecord(
                                input,
                                raw,
                                c == '\n',
                                new RejectedRecord(number, sourceLine, input.unitLine, reason),
                                rejectionHandler);
                        break;
                    }
                    recordLength++;
                    if (append) field.append((char) c);
                    if (state == 2) {
                        if (c == '"') state = 3;
                    } else if (c == delimiter) {
                        finishField(fields, field);
                        state = 0;
                    } else if (c == '"') {
                        state = 2;
                    } else {
                        state = 1;
                    }
                    c = input.nextUnit();
                }
                c = input.nextUnit();
            }
        }
        return accepted;
    }

    /** Validates settings before opening the file or calling a handler. */
    private static void validateArguments(
            Path path,
            Charset charset,
            char delimiter,
            int fieldLimit,
            int recordLimit,
            RecordHandler handler,
            RejectionHandler rejectionHandler) {
        Objects.requireNonNull(path, "path");
        Objects.requireNonNull(charset, "charset");
        Objects.requireNonNull(handler, "handler");
        Objects.requireNonNull(rejectionHandler, "rejectionHandler");
        if (delimiter == '"' || delimiter == '\r' || delimiter == '\n') {
            throw new IllegalArgumentException("Invalid delimiter");
        }
        if (fieldLimit <= 0 || recordLimit < fieldLimit) {
            throw new IllegalArgumentException("Require 0 < maxFieldLength <= maxRecordLength");
        }
    }

    /** Checks the first offending character using the documented precedence. */
    private static RejectionReason checkLimits(
            long recordLength, int fieldLength, boolean append, boolean invalidQuote, int fieldLimit, int recordLimit) {
        if (recordLength >= recordLimit) return RejectionReason.RECORD_TOO_LONG;
        if (append && fieldLength >= fieldLimit) return RejectionReason.FIELD_TOO_LONG;
        return invalidQuote ? RejectionReason.INVALID_QUOTE : null;
    }

    /** Finishes the field, including an empty one, and reuses its bounded buffer. */
    private static void finishField(List<String> fields, StringBuilder field) {
        fields.add(field.toString());
        field.setLength(0);
    }

    /** Exposes the rejected text and drains any remainder after the handler returns. */
    private static void handleRejectedRecord(
            RejectedTextReader input,
            CharSequence prefix,
            boolean boundaryReached,
            RejectedRecord rejection,
            RejectionHandler handler)
            throws IOException {
        RejectedTextReader text = new RejectedTextReader(input, prefix, boundaryReached);
        try {
            handler.accept(rejection, text);
            text.drain();
        } finally {
            text.active = false;
            text.prefix = "";
        }
    }

    /**
     * Decodes CSV input or exposes a temporary view of rejected text.
     *
     * <p>The root reader decodes with fixed-size buffers and counts lines.
     * Each rejection view exposes the retained prefix and streams through the
     * next physical line break. Closing the view leaves the source file open.
     * Each rejected region gets its own view so a retained reference cannot be reused.
     */
    private static final class RejectedTextReader extends Reader {
        private final RejectedTextReader source;
        private final InputStream stream;
        private final Path path;
        private final CharsetDecoder decoder;
        private final ByteBuffer bytes;
        private final CharBuffer chars;
        private CoderResult decodingError;
        private boolean needInput = true;
        private boolean eof;
        private boolean decodedEnd;
        private boolean flushed;
        private long line = 1;
        private long unitLine = 1;
        private String unitText = "";
        private CharSequence prefix = "";
        private int prefixPosition;
        private boolean boundaryReached;
        private boolean active = true;
        private boolean closed;
        private String tail = "";
        private int tailPosition;

        /** Creates buffered input for a file owned by the outer read method. */
        private RejectedTextReader(InputStream stream, Path path, Charset charset) {
            this.source = null;
            this.stream = stream;
            this.path = path;
            this.decoder = charset.newDecoder()
                    .onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT);
            this.bytes = ByteBuffer.allocate(8192);
            this.chars = CharBuffer.allocate(4096);
            bytes.limit(0);
            chars.limit(0);
        }

        /** Creates a bounded view without copying the retained source prefix. */
        private RejectedTextReader(RejectedTextReader source, CharSequence prefix, boolean boundaryReached) {
            this.source = source;
            this.prefix = prefix;
            this.boundaryReached = boundaryReached;
            this.stream = null;
            this.path = null;
            this.decoder = null;
            this.bytes = null;
            this.chars = null;
        }

        /** Returns a normalized character and retains original line endings for reporting. */
        private int nextUnit() throws IOException {
            unitLine = line;
            int c = nextDecodedChar();
            if (c == -1) {
                unitText = "";
                return -1;
            }
            if (c == '\r') {
                line++;
                // Return the CR even if looking for an LF discovers a decoding failure.
                unitText = "\r";
                if (hasDecodedChars() && chars.get(chars.position()) == '\n') {
                    chars.get();
                    unitText = "\r\n";
                }
                return '\n';
            }
            unitText = String.valueOf((char) c);
            if (c == '\n') line++;
            return c;
        }

        /** Returns valid characters before a deferred decoding error so its line is accurate. */
        private int nextDecodedChar() throws IOException {
            if (hasDecodedChars()) return chars.get();
            if (decodingError != null) {
                try {
                    decodingError.throwException();
                } catch (java.nio.charset.CharacterCodingException cause) {
                    throw new IOException(
                            path + ": invalid " + decoder.charset().name() + " at line " + line, cause);
                }
            }
            return -1;
        }

        /** Fills the character buffer and leaves any decoding error pending. */
        private boolean hasDecodedChars() throws IOException {
            while (!chars.hasRemaining() && decodingError == null && !flushed) {
                if (needInput && !eof) {
                    bytes.compact();
                    int count = stream.read(bytes.array(), bytes.position(), bytes.remaining());
                    if (count == -1) eof = true;
                    else bytes.position(bytes.position() + count);
                    bytes.flip();
                }
                chars.clear();
                CoderResult result;
                if (decodedEnd) {
                    result = decoder.flush(chars);
                    flushed = result.isUnderflow();
                } else {
                    result = decoder.decode(bytes, chars, eof);
                    needInput = result.isUnderflow();
                    decodedEnd = eof && result.isUnderflow();
                }
                if (result.isError()) decodingError = result;
                chars.flip();
            }
            return chars.hasRemaining();
        }

        /** Reads source text through the end of the rejected region. */
        @Override
        public int read(char[] buffer, int offset, int length) throws IOException {
            Objects.checkFromIndexSize(offset, length, buffer.length);
            if (!active || closed) throw new IOException("Rejected text is no longer available");
            if (length == 0) return 0;
            int count = 0;
            while (count < length) {
                int c = readRejectedChar();
                if (c == -1) break;
                buffer[offset + count] = (char) c;
                count++;
            }
            return count == 0 ? -1 : count;
        }

        /** Reads the prefix and streams the remainder of the rejected region. */
        private int readRejectedChar() throws IOException {
            if (prefixPosition < prefix.length()) {
                char c = prefix.charAt(prefixPosition);
                prefixPosition++;
                return c;
            }
            if (tailPosition < tail.length()) {
                char c = tail.charAt(tailPosition);
                tailPosition++;
                return c;
            }
            if (boundaryReached) return -1;
            int c = source.nextUnit();
            boundaryReached = c == -1 || c == '\n';
            if (c == -1) return -1;
            tail = source.unitText;
            tailPosition = 1;
            return tail.charAt(0);
        }

        /** Drains unread text even if the handler closed the view. */
        private void drain() throws IOException {
            prefixPosition = prefix.length();
            while (readRejectedChar() != -1) {
                // Read and discard the remaining rejected text using fixed-size buffers.
            }
        }

        /** Closes the view while leaving the source file open. */
        @Override
        public void close() {
            closed = true;
        }
    }
}
