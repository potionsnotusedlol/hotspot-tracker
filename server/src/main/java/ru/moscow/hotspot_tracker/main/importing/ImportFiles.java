package ru.moscow.hotspot_tracker.main.importing;

import java.io.IOException;
import java.nio.charset.Charset;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;

final class ImportFiles {
    static final Map<String, String> WIFI = Map.ofEntries(
            Map.entry("global_id", "external_id"),
            Map.entry("Name", "name"),
            Map.entry("Location", "address"),
            Map.entry("Longitude_WGS84", "longitude"),
            Map.entry("Latitude_WGS84", "latitude"),
            Map.entry("FunctionFlag", "status"),
            Map.entry("NumberOfAccessPoints", "access_point_count"),
            Map.entry("CoverageArea", "coverage_radius_m"),
            Map.entry("WiFiName", "network_name"),
            Map.entry("AccessFlag", "access_type"));

    private ImportFiles() {}

    static List<String> headers(Path file, Charset charset, char delimiter, String dataset) throws IOException {
        int count = "HOUSES".equals(dataset) ? 1 : 2;
        List<String> rows = new ArrayList<>();
        try {
            new CsvRecordReader()
                    .read(
                            file,
                            charset,
                            delimiter,
                            1000000,
                            4000000,
                            r -> {
                                List<String> fields = original(r.fields());
                                if (rows.isEmpty()) {
                                    Set<String> required = switch (dataset) {
                                        case "ACCESS_POINTS" -> WIFI.keySet();
                                        case "HOUSES" -> Set.of("house_id", "latitude", "longitude", "address");
                                        default -> Set.of("global_id", "Latitude_WGS84", "Longitude_WGS84", "Name");
                                    };
                                    if (!fields.containsAll(required)
                                            || fields.stream().distinct().count() != fields.size())
                                        throw new IllegalArgumentException("Invalid header");
                                }
                                rows.add(csv(fields, delimiter));
                                if (rows.size() == count) throw new HeaderComplete();
                            },
                            (bad, reader) -> {
                                throw new IllegalArgumentException("Malformed header");
                            });
        } catch (HeaderComplete done) {
            return List.copyOf(rows);
        }
        throw new IllegalArgumentException("Missing header");
    }

    private static final class HeaderComplete extends IOException {
        private static final long serialVersionUID = 1L;
    }

    static List<String> original(List<String> fields) {
        return fields.size() >= 2 && "import_line".equals(fields.get(0)) && "import_error".equals(fields.get(1))
                ? fields.subList(2, fields.size())
                : fields;
    }

    static String csv(List<String> fields, char delimiter) {
        return fields.stream().map(ImportFiles::quote).collect(Collectors.joining(String.valueOf(delimiter)));
    }

    static String quote(String text) {
        return "\"" + text.replace("\"", "\"\"") + "\"";
    }

    static void remove(Path file) throws IOException {
        Files.deleteIfExists(file);
    }
}
