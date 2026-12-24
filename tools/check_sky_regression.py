"""Check the December 22 WAM-IPE grazing cases and one-hop map equivalence."""

import argparse
import csv
import math
from pathlib import Path

from compare_sky import distance, read_hits


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def read_routes(path, run):
    """Read one-hop classifications. Compact maps can retain fewer samples."""
    routes = {}
    with open(path, encoding="utf-8") as source:
        for row in csv.reader(source):
            if row[:1] != ["path"] or len(row) < 3 or row[2] != str(run):
                continue
            require(len(row) == 12 and row[6] == "1", f"Expected one hop in {row}")
            _, method, _, az, el, history, _, apex, _, long_arc, kind, peak = row
            key = (method, float(az), float(el), history.strip("[]"))
            require(key not in routes, f"Duplicate route at {key}")
            offset = None if peak == "None" else float(peak.removeprefix("Some(").removesuffix(")"))
            routes[key] = (long_arc, kind, float(apex), offset)
    return routes


def check_scalar_stops(path, run):
    # An escape has no arrival row. A failed restart at 300°/70° used to
    # pass the arrival comparison even though the device lost this ray.
    with open(path, encoding="utf-8") as source:
        for line in source:
            require(not line.startswith(f"C pass {run} numerical stop"), line.strip())


def compare_routes(hits, plotted, maps):
    expected = {(method, *key) for method, rows in hits.items() for key in rows}
    require(plotted.keys() == expected == maps.keys(), "Missing or extra route diagnostics")
    for key, (arc, kind, apex, peak) in plotted.items():
        other_arc, other_kind, other_apex, other_peak = maps[key]
        require((arc, kind) == (other_arc, other_kind), f"Changed route at {key}")
        require(abs(apex - other_apex) < 0.001, f"Changed apex at {key}")
        # Map projection uses the magnitude of the excursion. Nearly tied
        # samples on opposite sides of the plane may have different signs.
        if peak is None or other_peak is None:
            require(peak is other_peak, f"Changed availability of a route plane at {key}")
        else:
            require(abs(abs(peak) - abs(other_peak)) < 0.01, f"Changed peak at {key}")
    print(f"Matched {len(expected)} arcs, classifications, apexes and peak deviations")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plotted", help="sky_bench DETAIL log, including C")
    parser.add_argument("--maps", help="same survey with MAP_ROUTES=1 ENSEMBLE=1")
    parser.add_argument("--run", type=int, default=1)
    args = parser.parse_args()
    full = read_hits(args.plotted, args.run)
    require("C" in full, "Missing scalar survey")
    check_scalar_stops(args.plotted, args.run)
    source = Path(__file__).resolve().parents[1] / "docs/sky-bench/sensitivity.csv"
    with source.open(encoding="utf-8") as data:
        cases = [row for row in csv.DictReader(data)
                 if row["method"] == "C" and float(row["tolerance"]) == 1e-10]
    require(len(cases) >= 4, "Missing high precision reference rows")
    for case in cases:
        key = (float(case["azimuth_deg"]), float(case["elevation_deg"]), "Scalar")
        reference = float(case["group_km"])
        require(key in full["C"], f"Missing grazing return at {key}")
        group = full["C"][key][2]
        delta = abs(group - reference)
        print(f"{key} group {group:.3f} km, absolute difference {delta:.3f} km")
        # Catch a different turn or an extra circuit. A passing case can
        # still have meaningful position error at a particular receiver.
        require(delta < 50, f"Changed propagation branch at {key}")

    if args.maps:
        check_scalar_stops(args.maps, args.run)
        maps = read_hits(args.maps, args.run)
        require(full.keys() == maps.keys(), "Mismatched method sets")
        for method, hits in full.items():
            other = maps[method]
            require(hits.keys() == other.keys(), f"{method} changed arrival set")
            for key, hit in hits.items():
                trial = other[key]
                require(math.isfinite(distance(hit, trial))
                        and distance(hit, trial) < 0.001
                        and abs(hit[2] - trial[2]) < 0.001,
                        f"{method} changed endpoint or group distance at {key}")
            print(f"{method} matched {len(hits)} arrivals")
        compare_routes(full, read_routes(args.plotted, args.run), read_routes(args.maps, args.run))


if __name__ == "__main__":
    main()
