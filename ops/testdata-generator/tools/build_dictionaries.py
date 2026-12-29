"""Builds src/dictionaries.rs for the test data generator from the data.mos.ru archives in data/.

The generator must not depend on the real files at run time, so the values it needs (headers,
districts with their centres, metro and MCD stations, street and stop names, regions of houses.csv)
are extracted once and stored as Rust constants. Strings keep their Cyrillic text as is; only
comments in the repository have to be in English.

Run from the repository root after the archives in data/ are updated:

    python ops/testdata-generator/tools/build_dictionaries.py
"""

import collections
import csv
import io
import statistics
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
DATA = ROOT / "data"
OUTPUT = ROOT / "ops/testdata-generator/src/dictionaries.rs"

# Archive name prefixes (the archive names are in Russian)
ARCHIVES = {
    "wifi": "Городской WiFi",
    "stops": "Остановочны",
    "metro": "Метро",
    "mcd": "МЦД",
}
REGIONS = 8
STREETS = 80
STOP_NAMES = 80
EXIT_SUFFIX = " (проход"  # " (exit" in MCD exit names
HOUSE_SUFFIX = ", д."  # ", house" in addresses
YES = "да"


def read_archive(prefix):
    matches = [p for p in DATA.glob("*.zip") if p.name.startswith(prefix)]
    if len(matches) != 1:
        sys.exit(f"Expected one archive starting with {prefix!r}, found {len(matches)}")
    with zipfile.ZipFile(matches[0]) as archive:
        entry = archive.infolist()[0]
        text = archive.read(entry).decode("utf-8")
    return list(csv.reader(io.StringIO(text, newline=""), delimiter=";"))


def rust(value):
    out = []
    for ch in value:
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ord(ch) < 0x20:
            out.append(f"\\u{{{ord(ch):x}}}")
        else:
            out.append(ch)
    return '"' + "".join(out) + '"'


def constant(name, kind, items):
    body = "".join(f"    {item},\n" for item in items)
    return ["#[rustfmt::skip]", f"pub const {name}: &[{kind}] = &[\n{body}];", ""]


def strings(name, values):
    return constant(name, "&str", [rust(v) for v in values])


def spread(values):
    if len(values) < 2:
        return 0.005
    return min(max(statistics.pstdev(values), 0.003), 0.03)


def column(rows, name):
    return rows[0].index(name)


def districts(stops):
    lat, lon = column(stops, "Latitude_WGS84"), column(stops, "Longitude_WGS84")
    area, district = column(stops, "AdmArea"), column(stops, "District")
    points = collections.defaultdict(list)
    for row in stops[2:]:
        points[(row[area], row[district])].append((float(row[lat]), float(row[lon])))
    result = []
    for (adm_area, name), values in sorted(points.items()):
        lats = [p[0] for p in values]
        lons = [p[1] for p in values]
        result.append((adm_area, name, statistics.fmean(lats), statistics.fmean(lons),
                       spread(lats), len(values)))
    return result


def metro_stations(metro):
    idx = {name: column(metro, name) for name in
           ("NameOfStation", "Line", "OnTerritoryOfMoscow", "AdmArea", "District",
            "Latitude_WGS84", "Longitude_WGS84")}
    groups = collections.defaultdict(list)
    for row in metro[2:]:
        groups[(row[idx["NameOfStation"]], row[idx["Line"]])].append(row)
    result = []
    for (station, line), rows in sorted(groups.items()):
        first = rows[0]
        result.append((station, line, first[idx["OnTerritoryOfMoscow"]] == YES,
                       first[idx["AdmArea"]], first[idx["District"]],
                       statistics.fmean(float(r[idx["Latitude_WGS84"]]) for r in rows),
                       statistics.fmean(float(r[idx["Longitude_WGS84"]]) for r in rows)))
    return result


def mcd_stations(mcd):
    idx = {name: column(mcd, name) for name in
           ("Name", "OnTerritoryOfMoscow", "AdmArea", "District", "Latitude_WGS84", "Longitude_WGS84")}
    groups = collections.defaultdict(list)
    for row in mcd[2:]:
        groups[row[idx["Name"]].split(EXIT_SUFFIX)[0]].append(row)
    result = []
    for station, rows in sorted(groups.items()):
        first = rows[0]
        result.append((station, first[idx["OnTerritoryOfMoscow"]] == YES, first[idx["AdmArea"]],
                       first[idx["District"]],
                       statistics.fmean(float(r[idx["Latitude_WGS84"]]) for r in rows),
                       statistics.fmean(float(r[idx["Longitude_WGS84"]]) for r in rows)))
    return result


def streets(stops):
    place = column(stops, "PlaceDescription")
    counter = collections.Counter(row[place].split(HOUSE_SUFFIX)[0] for row in stops[2:]
                                  if HOUSE_SUFFIX in row[place])
    return sorted(name for name, _ in counter.most_common(STREETS))


def stop_names(stops):
    name = column(stops, "StationName")
    return sorted(n for n, _ in collections.Counter(r[name] for r in stops[2:]).most_common(STOP_NAMES))


def regions():
    with zipfile.ZipFile(DATA / "houses.zip") as archive, archive.open(archive.infolist()[0]) as raw:
        reader = csv.reader(io.TextIOWrapper(raw, encoding="utf-8", newline=""))
        header = next(reader)
        lat, lon = header.index("latitude"), header.index("longitude")
        region, locality = header.index("region"), header.index("locality_name")
        points = collections.defaultdict(list)
        localities = collections.defaultdict(collections.Counter)
        for row in reader:
            try:
                points[row[region]].append((float(row[lat]), float(row[lon])))
            except ValueError:
                continue
            localities[row[region]][row[locality]] += 1
    top = sorted(points, key=lambda r: -len(points[r]))[:REGIONS]
    total = sum(len(points[r]) for r in points)
    result = []
    for name in top:
        lats = [p[0] for p in points[name]]
        lons = [p[1] for p in points[name]]
        result.append((name, localities[name].most_common(1)[0][0], statistics.fmean(lats),
                       statistics.fmean(lons), min(statistics.pstdev(lats), 1.0),
                       len(points[name]) / total))
    return header, result


def main():
    wifi = read_archive(ARCHIVES["wifi"])
    stops = read_archive(ARCHIVES["stops"])
    metro = read_archive(ARCHIVES["metro"])
    mcd = read_archive(ARCHIVES["mcd"])
    houses_header, house_regions = regions()

    lines = [
        "//! Values taken from the real data.mos.ru datasets and houses.csv.",
        "//!",
        "//! Generated by `ops/testdata-generator/tools/build_dictionaries.py`; do not edit by hand.",
        "//! Strings keep their Cyrillic text as is; comments are in English.",
        "",
        "/// A district with the centre and the spread (degrees of latitude) of its stops.",
        "pub struct District {",
        "    pub adm_area: &'static str,",
        "    pub name: &'static str,",
        "    pub lat: f64,",
        "    pub lon: f64,",
        "    pub spread: f64,",
        "    pub weight: u32,",
        "}",
        "",
        "/// A metro or MCC station on one line, with the centre of its exits.",
        "pub struct MetroStation {",
        "    pub name: &'static str,",
        "    pub line: &'static str,",
        "    pub in_moscow: bool,",
        "    pub adm_area: &'static str,",
        "    pub district: &'static str,",
        "    pub lat: f64,",
        "    pub lon: f64,",
        "}",
        "",
        "/// An MCD station with the centre of its exits.",
        "pub struct McdStation {",
        "    pub name: &'static str,",
        "    pub in_moscow: bool,",
        "    pub adm_area: &'static str,",
        "    pub district: &'static str,",
        "    pub lat: f64,",
        "    pub lon: f64,",
        "}",
        "",
        "/// A region of houses.csv with its centre, spread and share of the rows.",
        "pub struct Region {",
        "    pub name: &'static str,",
        "    pub locality: &'static str,",
        "    pub lat: f64,",
        "    pub lon: f64,",
        "    pub spread: f64,",
        "    pub share: f64,",
        "}",
        "",
    ]
    for name, rows in (("WIFI", wifi), ("STOPS", stops), ("METRO", metro), ("MCD", mcd)):
        # The trailing delimiter of data.mos.ru files produces an empty last column
        lines += strings(f"{name}_CODES", rows[0][:-1])
        lines += strings(f"{name}_CAPTIONS", rows[1][:-1])
    lines += strings("HOUSES_HEADER", houses_header)
    lines += constant("DISTRICTS", "District", [
        f"District {{ adm_area: {rust(a)}, name: {rust(n)}, lat: {lat:.6f}, lon: {lon:.6f}, "
        f"spread: {s:.4f}, weight: {w} }}"
        for a, n, lat, lon, s, w in districts(stops)])
    lines += constant("METRO_STATIONS", "MetroStation", [
        f"MetroStation {{ name: {rust(n)}, line: {rust(l)}, in_moscow: {str(m).lower()}, "
        f"adm_area: {rust(a)}, district: {rust(d)}, lat: {lat:.6f}, lon: {lon:.6f} }}"
        for n, l, m, a, d, lat, lon in metro_stations(metro)])
    lines += constant("MCD_STATIONS", "McdStation", [
        f"McdStation {{ name: {rust(n)}, in_moscow: {str(m).lower()}, adm_area: {rust(a)}, "
        f"district: {rust(d)}, lat: {lat:.6f}, lon: {lon:.6f} }}"
        for n, m, a, d, lat, lon in mcd_stations(mcd)])
    lines += constant("REGIONS", "Region", [
        f"Region {{ name: {rust(n)}, locality: {rust(loc)}, lat: {lat:.6f}, lon: {lon:.6f}, "
        f"spread: {s:.4f}, share: {share:.4f} }}"
        for n, loc, lat, lon, s, share in house_regions])
    lines += strings("STREETS", streets(stops))
    lines += strings("STOP_NAMES", stop_names(stops))

    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text("\n".join(lines).rstrip("\n") + "\n", encoding="utf-8", newline="\n")
    print(f"Wrote {OUTPUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
