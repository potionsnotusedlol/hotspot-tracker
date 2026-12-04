package ru.moscow.hotspot_tracker.testdata;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** Exits of metro and MCC stations, next to the real stations. */
final class MetroRows implements RowSource {
    private static final long ID_BASE = 5_000_000_000L;
    private static final List<String> SIDES = List.of("северный", "южный", "восточный", "западный");

    private final Values values;

    MetroRows(Values values) {
        this.values = values;
    }

    @Override
    public List<String> next(long index) {
        Dictionaries.MetroStation station = values.pick(Dictionaries.METRO_STATIONS);
        double[] point = values.near(station.lat(), station.lon(), 0.0012);
        String lat = Values.fixed(point[0], 8);
        String lon = Values.fixed(point[1], 8);
        String geo = Values.geo(lat, lon);
        String vestibule = values.chance(0.6) ? " в " + values.pick(SIDES) + " вестибюль" : "";
        int full = values.chance(0.28) ? 0 : values.between(1, 6);
        int little = values.chance(0.25) ? 0 : values.between(1, 8);
        List<String> row = new ArrayList<>(21);
        row.add(String.valueOf(index + 1));
        row.add(station.name() + ", вход-выход " + values.between(1, 8) + vestibule);
        row.add(station.inMoscow() ? "да" : "нет");
        row.add(station.inMoscow() ? station.admArea() : "");
        row.add(station.inMoscow() ? station.district() : "");
        row.add(lon);
        row.add(lat);
        row.add(vestibuleType());
        row.add(station.name());
        row.add(station.line());
        row.add(heritage());
        row.add(schedule());
        row.add(schedule());
        row.add(count(full));
        row.add(count(little));
        row.add(String.valueOf(full + little + (full == 0 && little == 0 ? 4 : 0)));
        row.add("nested data");
        row.add(values.chance(0.996) ? "действует" : "временно закрыт");
        row.add(String.valueOf(ID_BASE + index));
        row.add(geo);
        row.add(geo);
        return row;
    }

    private String vestibuleType() {
        double roll = values.uniform();
        if (roll < 0.76) {
            return "подземный";
        }
        return roll < 0.97 ? "наземный отдельностоящий" : "наземный, встроенный в здание";
    }

    private String heritage() {
        double roll = values.uniform();
        if (roll < 0.9) {
            return "не является объектом культурного наследия";
        }
        return roll < 0.96
                ? "выявленный объект культурного наследия"
                : "объект культурного наследия регионального значения";
    }

    private String schedule() {
        return String.format(
                Locale.ROOT,
                "открытие в 05:30:00; закрытие в 01:00:00; первый поезд по 1 пути в 05:%02d:00, по 2 пути в 05:%02d:00;"
                        + " последний поезд по 1 пути в 01:%02d:00, по 2 пути в 01:%02d:00",
                values.between(35, 55),
                values.between(35, 55),
                values.between(10, 40),
                values.between(10, 40));
    }

    /** Cell text of a count: the source leaves the cell empty when there are none. */
    private static String count(int value) {
        return value == 0 ? "" : String.valueOf(value);
    }
}
