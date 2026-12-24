"""Compare serial and batched J DETAIL logs, including empty receivers."""

import argparse
import csv
import math


def read(path):
    targets, folds = {}, {}
    with open(path, encoding="utf-8") as source:
        for row in csv.reader(source):
            if row[:1] == ["target"]:
                _, run, i, lat, lon, count, limited = row
                key = (run, i)
                if key in targets:
                    raise ValueError(f"{path}: duplicate target {key}")
                targets[key] = (lat, lon, int(count), limited)
            elif row[:1] == ["fold"]:
                _, run, i, j, *values = row
                key = (run, i, j)
                if key in folds or len(values) != 6:
                    raise ValueError(f"{path}: invalid fold {key}")
                folds[key] = tuple(map(float, values))
    expected = {(run, i, str(j)) for (run, i), (_, _, n, _) in targets.items()
                for j in range(n)}
    if not targets or expected != folds.keys():
        raise ValueError(f"{path}: incomplete receiver or fold records")
    return targets, folds


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("serial")
    parser.add_argument("batched")
    args = parser.parse_args()
    targets, serial = read(args.serial)
    other, batched = read(args.batched)
    if targets != other or serial.keys() != batched.keys():
        raise SystemExit("Receiver order, limits or fold counts differ")
    maxima = [0.] * 3
    for key, a in serial.items():
        b = batched[key]
        delta = [abs(math.remainder(x-y, 360)) if k in (0, 2) else abs(x-y)
                 for k, (x, y) in enumerate(zip(a, b))]
        if not all(math.isfinite(x) and x <= 1e-6 for x in delta):
            raise SystemExit(f"Changed launch angles, offset or mean power at {key}: {delta}")
        maxima = list(map(max, maxima, (max(delta[:4]), *delta[4:])))
    print(f"Matched {len(targets)} receiver records and {len(serial)} folds")
    print(f"Maximum differences {maxima[0]:.3g} degrees, {maxima[1]:.3g} km, {maxima[2]:.3g} dB")


if __name__ == "__main__":
    main()
