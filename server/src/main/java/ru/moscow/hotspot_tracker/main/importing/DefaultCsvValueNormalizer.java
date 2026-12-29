package ru.moscow.hotspot_tracker.main.importing;

import java.util.LinkedHashMap;
import java.util.Locale;
import java.util.regex.Pattern;

public final class DefaultCsvValueNormalizer implements CsvValueNormalizer {
    private static final Pattern SPACE = Pattern.compile("(?U)\\s+");

    @Override
    public Result normalize(String dataset, CsvColumnMapper.MappedRecord row) {
        var values = new LinkedHashMap<>(row.values());
        for (var field : values.entrySet()) {
            String value = field.getValue();
            String normalized = switch (field.getKey()) {
                case "name", "address" -> SPACE.matcher(value).replaceAll(" ").strip();
                case "status" -> "ACCESS_POINTS".equals(dataset) ? status(value) : value;
                case "transport_type" -> transport(value);
                default -> value;
            };
            if (normalized == null) return new Result(null, field.getKey(), "Unrecognized value");
            field.setValue(normalized);
        }
        return new Result(new CsvColumnMapper.MappedRecord(row.number(), row.sourceLine(), values), null, null);
    }

    private static String status(String value) {
        return switch (value.strip().toUpperCase(Locale.ROOT)) {
            case "ДЕЙСТВУЕТ", "ACTIVE" -> "ACTIVE";
            case "INACTIVE" -> "INACTIVE";
            case "UNKNOWN" -> "UNKNOWN";
            default -> null;
        };
    }

    private static String transport(String value) {
        return switch (value.strip().toUpperCase(Locale.ROOT)) {
            case "АВТОБУС", "BUS" -> "BUS";
            case "ТРАМВАЙ", "TRAM" -> "TRAM";
            case "ЭЛЕКТРОБУС", "ELECTRIC_BUS" -> "ELECTRIC_BUS";
            case "МЦК", "MCC" -> "MCC";
            case "МЦД", "MCD" -> "MCD";
            case "МЕТРО", "METRO" -> "METRO";
            default -> null;
        };
    }
}
