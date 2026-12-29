package ru.moscow.hotspot_tracker.main.report;

import java.net.URLDecoder;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;
import java.util.StringJoiner;
import org.springframework.util.StringUtils;

/**
 * Report parameters. The database stores them as a query string such as accessPointId=1&admArea=…,
 * so that the reports module needs no JSON serializer. Names and values are encoded,
 * so the characters &, =, +, % and # in a district name do not change how the string is parsed.
 */
public record ReportParams(Long accessPointId, String admArea, String district, Integer days) {

    /** Validation before queueing, so the user sees the error immediately. */
    public void validate(ReportType type) {
        switch (type) {
            case ACCESS_POINT -> {
                if (accessPointId == null) {
                    throw new IllegalArgumentException("Укажите идентификатор точки");
                }
            }
            case DISTRICT -> {
                if (!StringUtils.hasText(admArea)) {
                    throw new IllegalArgumentException("Выберите округ");
                }
            }
            case USAGE -> {
                if (days != null && (days < 1 || days > 365)) {
                    throw new IllegalArgumentException("Период задаётся от 1 до 365 дней");
                }
            }
            case MOSCOW -> {
                // No parameters
            }
        }
    }

    String toQuery() {
        StringJoiner query = new StringJoiner("&");
        if (accessPointId != null) {
            query.add(pair("accessPointId", accessPointId.toString()));
        }
        if (StringUtils.hasText(admArea)) {
            query.add(pair("admArea", admArea));
        }
        if (StringUtils.hasText(district)) {
            query.add(pair("district", district));
        }
        if (days != null) {
            query.add(pair("days", days.toString()));
        }
        // Without parameters (for example, the Moscow summary report) the string is empty: this is allowed in the
        // database
        return query.toString();
    }

    static ReportParams fromQuery(String query) {
        Map<String, String> params = new HashMap<>();
        if (StringUtils.hasText(query)) {
            for (String pair : query.split("&", -1)) {
                int equals = pair.indexOf('=');
                String key = decode(equals < 0 ? pair : pair.substring(0, equals));
                String value = equals < 0 ? "" : decode(pair.substring(equals + 1));
                params.put(key, value);
            }
        }
        return new ReportParams(
                parseLong(params.get("accessPointId")),
                params.get("admArea"),
                params.get("district"),
                parseInt(params.get("days")));
    }

    private static String pair(String key, String value) {
        return encode(key) + "=" + encode(value);
    }

    private static String encode(String value) {
        return URLEncoder.encode(value, StandardCharsets.UTF_8);
    }

    private static String decode(String value) {
        return URLDecoder.decode(value, StandardCharsets.UTF_8);
    }

    private static Long parseLong(String value) {
        return value == null ? null : Long.valueOf(value);
    }

    private static Integer parseInt(String value) {
        return value == null ? null : Integer.valueOf(value);
    }
}
