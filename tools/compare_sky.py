"""Compare one-hop sky_bench DETAIL logs by launch and mode, including lost rays."""

import argparse
import csv
import math
import statistics


def read_hits(path, run):
    hits = {}
    with open(path, encoding="utf-8") as source:
        for row in csv.reader(source):
            if len(row) != 8 or row[1] != str(run) or row[4] not in ("O", "X", "Scalar"):
                continue
            method, _, az, el, mode, lat, lon, group = row
            key = (float(az), float(el), mode)
            values = hits.setdefault(method, {})
            if key in values:
                raise ValueError(f"duplicate launch for {method} at {key}")
            values[key] = (math.radians(float(lat)), math.radians(float(lon)), float(group))
    return hits


def distance(a, b):
    x, y, _ = a
    u, v, _ = b
    half = math.sin((x-u)/2)**2 + math.cos(x)*math.cos(u)*math.sin((y-v)/2)**2
    return 2 * 6371.0088 * math.asin(math.sqrt(min(1, half)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference")
    parser.add_argument("trial")
    parser.add_argument("--reference-pass", type=int, default=1)
    parser.add_argument("--trial-pass", type=int, default=1)
    args = parser.parse_args()
    ref = read_hits(args.reference, args.reference_pass)
    trial = read_hits(args.trial, args.trial_pass)
    print("method,matched,lost,added,median_km,p95_km,max_km,max_group_km")
    for method in sorted(ref.keys() | trial.keys()):
        a, b = ref.get(method, {}), trial.get(method, {})
        common = a.keys() & b.keys()
        counts = f"{method},{len(common)},{len(a)-len(common)},{len(b)-len(common)}"
        if not common:
            print(counts + ",,,,")
            continue
        errors = sorted(distance(a[k], b[k]) for k in common)
        group = max(abs(a[k][2]-b[k][2]) for k in common)
        p95 = errors[math.ceil(0.95*len(errors))-1]
        print(f"{counts},{statistics.median(errors):.4f},{p95:.4f},{max(errors):.4f},{group:.4f}")


if __name__ == "__main__":
    main()
