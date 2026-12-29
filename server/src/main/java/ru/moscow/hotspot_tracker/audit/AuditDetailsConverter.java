package ru.moscow.hotspot_tracker.audit;

import jakarta.persistence.AttributeConverter;
import jakarta.persistence.Converter;
import java.util.LinkedHashMap;
import java.util.Map;

/** Stores a flat details object as JSON without adding a JSON library dependency. */
@Converter
public class AuditDetailsConverter implements AttributeConverter<Map<String, Object>, String> {

    @Override
    public String convertToDatabaseColumn(Map<String, Object> details) {
        if (details == null || details.isEmpty()) {
            return "{}";
        }
        StringBuilder json = new StringBuilder("{");
        boolean first = true;
        for (Map.Entry<String, Object> entry : details.entrySet()) {
            if (!first) {
                json.append(',');
            }
            json.append('"').append(escape(entry.getKey())).append("\":");
            appendValue(json, entry.getValue());
            first = false;
        }
        return json.append('}').toString();
    }

    @Override
    public Map<String, Object> convertToEntityAttribute(String stored) {
        if (stored == null || stored.isBlank() || "{}".equals(stored)) {
            return new LinkedHashMap<>();
        }
        Map<String, Object> details = new LinkedHashMap<>();
        int index = 1;
        while (index < stored.length() && stored.charAt(index) != '}') {
            if (stored.charAt(index) == ',') {
                index++;
            }
            String key = readString(stored, index);
            index = skipString(stored, index) + 1;
            details.put(key, readValue(stored, index));
            index = skipValue(stored, index);
        }
        return details;
    }

    private static void appendValue(StringBuilder json, Object value) {
        if (value == null) {
            json.append("null");
        } else if (value instanceof Number || value instanceof Boolean) {
            json.append(value);
        } else {
            json.append('"').append(escape(String.valueOf(value))).append('"');
        }
    }

    private static String readString(String json, int index) {
        return unescape(json.substring(index + 1, endOfString(json, index)));
    }

    private static Object readValue(String json, int index) {
        if (json.charAt(index) == '"') {
            return readString(json, index);
        }
        int end = index;
        while (end < json.length() && json.charAt(end) != ',' && json.charAt(end) != '}') {
            end++;
        }
        String raw = json.substring(index, end);
        if ("null".equals(raw)) {
            return null;
        }
        if ("true".equals(raw) || "false".equals(raw)) {
            return Boolean.valueOf(raw);
        }
        return raw;
    }

    private static int skipString(String json, int index) {
        return endOfString(json, index) + 1;
    }

    private static int skipValue(String json, int start) {
        if (json.charAt(start) == '"') {
            return skipString(json, start);
        }
        int index = start;
        while (index < json.length() && json.charAt(index) != ',' && json.charAt(index) != '}') {
            index++;
        }
        return index;
    }

    private static int endOfString(String json, int quote) {
        int index = quote + 1;
        while (index < json.length()) {
            if (json.charAt(index) == '\\') {
                index += 2;
            } else if (json.charAt(index) == '"') {
                return index;
            } else {
                index++;
            }
        }
        throw new IllegalStateException("Stored audit details are not valid JSON.");
    }

    private static String escape(String value) {
        return value.replace("\\", "\\\\").replace("\"", "\\\"");
    }

    private static String unescape(String value) {
        return value.replace("\\\"", "\"").replace("\\\\", "\\");
    }
}
