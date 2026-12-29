package ru.moscow.hotspot_tracker.testdata;

import java.util.ArrayList;
import java.util.List;

/** Exits of MCD stations, next to the real stations. Some of them are outside Moscow, as in the real file. */
final class McdRows implements RowSource {
    private static final long ID_BASE = 6_000_000_000L;

    /** The geodata_center column is always empty in the real file. */
    private static final String NO_CENTRE = "";

    private final Values values;

    McdRows(Values values) {
        this.values = values;
    }

    @Override
    public List<String> next(long index) {
        Dictionaries.McdStation station = values.pick(Dictionaries.MCD_STATIONS);
        double[] point = values.near(station.lat(), station.lon(), 0.0008);
        String lat = Values.fixed(point[0], 6);
        String lon = Values.fixed(point[1], 6);
        List<String> row = new ArrayList<>(13);
        row.add(station.name() + " (проход " + values.between(1, 6) + ")");
        row.add("nested data");
        row.add("Вход-выход");
        row.add(station.inMoscow() ? "да" : "нет");
        row.add(station.inMoscow() ? station.admArea() : "");
        row.add(station.inMoscow() ? station.district() : "");
        row.add(lat);
        row.add(lon);
        row.add(
                values.chance(0.02)
                        ? values.pick(Dictionaries.METRO_STATIONS).name() + ", вход-выход 1 в вестибюль"
                        : "");
        row.add("действует");
        row.add(String.valueOf(ID_BASE + index));
        row.add(Values.geo(lat, lon));
        row.add(NO_CENTRE);
        return row;
    }
}
