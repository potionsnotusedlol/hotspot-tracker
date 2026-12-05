package ru.moscow.hotspot_tracker.testdata;

import java.util.ArrayList;
import java.util.List;

/**
 * Houses of Russia in the format of houses.csv: a share of them in Moscow, the rest in other regions. Dashes, empty
 * values and thousands with spaces appear as often as in the real file.
 *
 * <p>A Moscow house is recognised by its address ({@code full_address} starts with {@link #MOSCOW_ADDRESS}) together
 * with coordinates inside Moscow, not by {@code region}. As in the real file, about 6 % of the Moscow addresses carry
 * another {@code region}: the Central Federal District for Zelenograd, Shcherbinka, Troitsk and the settlements of New
 * Moscow, the Troitsky or Novomoskovsky okrug, Moscow Oblast or nothing at all. A few rows are traps for the import: a
 * Moscow address with coordinates in another region, and {@code region} equal to {@link #MOSCOW} with an address in
 * Moscow Oblast.
 */
final class HouseRows implements RowSource {
    /** The region and locality of the city of Moscow, and the start of a Moscow {@code full_address}. */
    static final String MOSCOW = "Москва";

    /** Start of {@code full_address} of every house in Moscow. */
    static final String MOSCOW_ADDRESS = MOSCOW + ", ";

    /** Regions of the rows with a Moscow address and coordinates far outside Moscow (wrong coordinates). */
    static final List<String> FAR_REGIONS = List.of("Новосибирская область", "Саратовская область");

    private static final String CENTRAL_DISTRICT = "Центральный федеральный округ";

    private static final List<String> COMPANIES = List.of("Жилищник", "Управдом", "Комфорт", "ЖКХ Сервис", "Домострой");

    /** Moscow addresses whose {@code region} is not {@link #MOSCOW}, with their share among all Moscow addresses. */
    private static final List<Settlement> SETTLEMENTS = List.of(
            new Settlement(CENTRAL_DISTRICT, "Зеленоград", "г. Зеленоград", 55.991, 37.200, 0.012, 0.0166),
            new Settlement(CENTRAL_DISTRICT, "Щербинка", "г. Щербинка", 55.504, 37.551, 0.007, 0.0070),
            new Settlement(CENTRAL_DISTRICT, "Троицк", "г. Троицк", 55.483, 37.302, 0.007, 0.0056),
            new Settlement(CENTRAL_DISTRICT, "поселок Первомайское", "п. Первомайское", 55.536, 37.158, 0.002, 0.0032),
            new Settlement(CENTRAL_DISTRICT, "поселок Внуково", "п. Внуково", 55.611, 37.281, 0.007, 0.0032),
            new Settlement(CENTRAL_DISTRICT, "поселок Рублево", "п. Рублево", 55.786, 37.357, 0.003, 0.0021),
            new Settlement(CENTRAL_DISTRICT, "поселок Восточный", "п. Восточный", 55.819, 37.868, 0.003, 0.0020),
            new Settlement(
                    CENTRAL_DISTRICT,
                    "поселок Коммунарка",
                    "п. Сосенское, п. Коммунарка",
                    55.570,
                    37.478,
                    0.004,
                    0.0018),
            new Settlement(
                    CENTRAL_DISTRICT,
                    "поселок Ватутинки",
                    "п. Десеновское, п. Ватутинки",
                    55.505,
                    37.329,
                    0.003,
                    0.0018),
            new Settlement(
                    "Троицкий административный округ",
                    "поселок Первомайское",
                    "п. Первомайское",
                    55.536,
                    37.158,
                    0.002,
                    0.0014),
            new Settlement(
                    "Троицкий административный округ",
                    "поселок Киевский",
                    "п. Киевский",
                    55.425,
                    36.866,
                    0.002,
                    0.0010),
            new Settlement(
                    "Новомосковский административный округ",
                    "поселок Коммунарка",
                    "п. Сосенское, п. Коммунарка",
                    55.571,
                    37.478,
                    0.004,
                    0.0005),
            new Settlement(
                    "Московская область",
                    "поселок Знамя Октября",
                    "п. Рязановское, п. Знамя Октября",
                    55.473,
                    37.540,
                    0.003,
                    0.0004),
            new Settlement("", "", "", 55.570, 37.327, 0.020, 0.0011));

    /** Share of the Moscow addresses with coordinates in another region. */
    private static final double FAR_COORDINATES = 0.0006;

    /**
     * Share of the rows outside Moscow with {@code region} equal to {@link #MOSCOW} and an address in Moscow Oblast. The
     * real file has only 8 such rows; the share is higher so that a test file has them too.
     */
    private static final double MOSCOW_REGION_OUTSIDE = 0.0002;

    private final Values values;
    private final double moscowShare;
    private final List<Dictionaries.Region> otherRegions;
    private final double otherTotal;

    HouseRows(Values values, double moscowShare) {
        this.values = values;
        this.moscowShare = moscowShare;
        this.otherRegions = Dictionaries.REGIONS.stream()
                .filter(region -> !region.name().equals(MOSCOW))
                .toList();
        this.otherTotal =
                otherRegions.stream().mapToDouble(Dictionaries.Region::share).sum();
    }

    @Override
    public List<String> next(long index) {
        String street = values.pick(Dictionaries.STREETS) + ", д. " + values.between(1, 150)
                + (values.chance(0.3) ? ", к. " + values.between(1, 9) : "");
        Place place = values.chance(moscowShare) ? moscowPlace(street) : otherPlace(street);
        String year = year();
        List<String> row = new ArrayList<>(12);
        row.add(String.valueOf(index + 1));
        row.add(coordinate(place.point()[0]));
        row.add(coordinate(place.point()[1]));
        row.add(year);
        row.add(values.chance(0.067) ? "—" : Values.grouped(values.between(2_000, 3_000_000) / 100.0));
        row.add(population());
        row.add(place.region());
        row.add(place.locality());
        row.add(place.address());
        row.add(place.fullAddress());
        row.add(values.between(1, 35_000) + ".0");
        row.add("Жилой дом в "
                + (place.fullAddress().startsWith(MOSCOW_ADDRESS) ? "Москве" : "")
                + ", по адресу " + place.address()
                + (year.length() == 4 ? ", " + year + " года постройки" : "")
                + ", под управлением УК «"
                + values.pick(COMPANIES) + "».");
        return row;
    }

    /** A house with a Moscow address: mostly the city itself, sometimes a settlement or wrong coordinates. */
    private Place moscowPlace(String street) {
        double roll = values.uniform();
        if (roll < FAR_COORDINATES) {
            int far = values.between(0, FAR_REGIONS.size() - 1);
            double[] point = far == 0 ? new double[] {53.862, 79.026} : new double[] {51.864, 42.871};
            return new Place(FAR_REGIONS.get(far), "", "г. Москва, " + street, MOSCOW_ADDRESS + street, point);
        }
        roll -= FAR_COORDINATES;
        for (Settlement settlement : SETTLEMENTS) {
            if (roll < settlement.share()) {
                double[] point = values.near(settlement.lat(), settlement.lon(), settlement.spread());
                if (settlement.region().isEmpty()) {
                    return new Place("", "", "г. Москва, " + street, MOSCOW_ADDRESS + street, point);
                }
                String address = settlement.prefix() + ", " + street;
                return new Place(settlement.region(), settlement.locality(), address, MOSCOW_ADDRESS + address, point);
            }
            roll -= settlement.share();
        }
        Dictionaries.District area = values.district();
        double[] point = values.near(area.lat(), area.lon(), area.spread());
        return new Place(MOSCOW, MOSCOW, street, MOSCOW_ADDRESS + street, point);
    }

    /** A house outside Moscow; a few of them have {@code region} equal to {@link #MOSCOW} although they are in Moscow Oblast. */
    private Place otherPlace(String street) {
        if (values.chance(MOSCOW_REGION_OUTSIDE)) {
            double[] point = values.near(55.796, 37.938, 0.01);
            return new Place(MOSCOW, "", street, "Московская область, г. Балашиха, " + street, point);
        }
        Dictionaries.Region region = otherRegion();
        double[] point = values.near(region.lat(), region.lon(), region.spread());
        return new Place(
                region.name(),
                region.locality(),
                street,
                region.name() + ", " + region.locality() + ", " + street,
                point);
    }

    private Dictionaries.Region otherRegion() {
        double point = values.uniform() * otherTotal;
        for (Dictionaries.Region region : otherRegions) {
            point -= region.share();
            if (point < 0) {
                return region;
            }
        }
        return otherRegions.get(otherRegions.size() - 1);
    }

    /** A coordinate as in houses.csv, which keeps floating point noise in some values: {@code 55.76534100000001}. */
    private String coordinate(double value) {
        double rounded = Math.round(value * 1e6) / 1e6;
        return Double.toString(values.chance(0.35) ? Math.nextUp(rounded) : rounded);
    }

    private String year() {
        double roll = values.uniform();
        if (roll < 0.87) {
            return String.valueOf(values.between(1890, 2024));
        }
        if (roll < 0.98) {
            return "";
        }
        if (roll < 0.99) {
            return "1";
        }
        return roll < 0.995 ? "—" : "до 1945";
    }

    private String population() {
        double roll = values.uniform();
        if (roll < 0.77) {
            return Values.grouped(values.between(1, 1_500));
        }
        return roll < 0.98 ? "—" : "";
    }

    /**
     * A settlement of New Moscow or Zelenograd as houses.csv describes it.
     *
     * @param prefix the part of the address between {@link #MOSCOW_ADDRESS} and the street
     * @param share share among all Moscow addresses
     */
    private record Settlement(
            String region, String locality, String prefix, double lat, double lon, double spread, double share) {}

    /** Where a generated house is and how houses.csv names it. */
    private record Place(String region, String locality, String address, String fullAddress, double[] point) {}
}
