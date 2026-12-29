package ru.moscow.hotspot_tracker.main.importing;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.LinkedHashMap;

/** Disk-backed handoff so COPY never needs a second query on its busy connection. */
final class PreparedRows implements AutoCloseable {
    private final Path file;
    private final DataOutputStream output;
    private DataInputStream input;
    private long remaining;

    PreparedRows() throws IOException {
        file = Files.createTempFile("wifi-", ".rows");
        output = new DataOutputStream(new BufferedOutputStream(Files.newOutputStream(file)));
    }

    void add(CsvColumnMapper.MappedRecord row) throws IOException {
        output.writeLong(row.number());
        output.writeLong(row.sourceLine());
        output.writeInt(row.values().size());
        for (var entry : row.values().entrySet()) {
            output.writeUTF(entry.getKey());
            byte[] data = entry.getValue().getBytes(StandardCharsets.UTF_8);
            output.writeInt(data.length);
            output.write(data);
        }
        remaining++;
    }

    CsvColumnMapper.MappedRecord next() throws IOException {
        if (remaining == 0) return null;
        if (input == null) {
            output.close();
            input = new DataInputStream(new BufferedInputStream(Files.newInputStream(file)));
        }
        long number = input.readLong();
        long line = input.readLong();
        int width = input.readInt();
        var values = new LinkedHashMap<String, String>();
        for (int i = 0; i < width; i++) {
            String key = input.readUTF();
            byte[] bytes = new byte[input.readInt()];
            input.readFully(bytes);
            values.put(key, new String(bytes, StandardCharsets.UTF_8));
        }
        remaining--;
        return new CsvColumnMapper.MappedRecord(number, line, values);
    }

    @Override
    public void close() throws IOException {
        try (output) {
            if (input != null) input.close();
        } finally {
            Files.deleteIfExists(file);
        }
    }
}
