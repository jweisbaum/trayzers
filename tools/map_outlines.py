"""Build the low-detail overlay from the bundled public-domain Natural Earth rings."""
from collections import defaultdict
from math import hypot
from pathlib import Path
from struct import pack, unpack

ASSETS = Path(__file__).resolve().parents[1] / "assets"


def rings():
    with (ASSETS / "countries_50m.bin").open("rb") as file:
        def count():
            return unpack("<I", file.read(4))[0]

        for _ in range(count()):
            file.read(file.read(1)[0])  # Country name
            for _ in range(count()):
                yield [unpack("<ff", file.read(8)) for _ in range(count())]


def paths():
    # Split only at junctions and process each shared border once, so
    # simplification cannot open a gap between neighbouring countries.
    edges = defaultdict(set)
    for ring in rings():
        for a, b in zip(ring, ring[1:]):
            if a != b and abs(a[0] - b[0]) < 180:
                edges[a].add(b)
                edges[b].add(a)
    junctions = {p for p in edges if len(edges[p]) != 2}
    for start in sorted(edges, key=lambda p: (p not in junctions, p)):
        while edges[start]:
            line = [start]
            while True:
                a = line[-1]
                b = min(edges[a])
                edges[a].remove(b)
                edges[b].remove(a)
                line.append(b)
                if b in junctions or not edges[b]:
                    break
            yield line


def simplify(line, tolerance=0.17):
    # Douglas-Peucker in source degrees. Tiny closed islands may disappear.
    x, y = line[0]
    dx, dy = line[-1][0] - x, line[-1][1] - y
    norm = dx * dx + dy * dy
    best = None
    for i, (u, v) in enumerate(line[1:-1], 1):
        t = min(1, max(0, ((u-x)*dx + (v-y)*dy) / norm)) if norm else 0
        distance = hypot(u-x-t*dx, v-y-t*dy)
        if distance > tolerance:
            best, tolerance = i, distance
    if best is None:
        # Keep long straight parallels straight on the projected maps.
        steps = 1 + int(hypot(dx, dy) / 2)
        return [line[0]] + [(x+dx*i/steps, y+dy*i/steps) for i in range(1, steps)] + [line[-1]]
    return simplify(line[:best+1])[:-1] + simplify(line[best:])


if __name__ == "__main__":
    lines = [simplify(line) for line in paths()]
    lines = [line for line in lines if line[0] != line[-1] or len(line) >= 4]
    with (ASSETS / "map_outlines.bin").open("wb") as file:
        file.write(pack("<I", len(lines)))
        for line in lines:
            file.write(pack("<I", len(line)))
            for point in line:
                file.write(pack("<ff", *point))
    print(len(lines), "lines,", sum(map(len, lines)), "points")
