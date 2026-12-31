"""Deterministic spherical virtual-height fixture. Only used by integration tests."""
from math import sqrt, asin, dist, isfinite
from pytrazers import SolverSpec, EARTH_KM as R, Leg


def dot(a, b):
    return sum(x*y for x, y in zip(a, b))


def advance(p, d, k):
    return tuple(x + k*y for x, y in zip(p, d))


class Solver:
    spec = SolverSpec("test.virtual", "Virtual", "1", ("section", "volume", "sweep"), ("O", "X"))

    def prepare(self, run):
        print("Solver stdout must not corrupt the protocol")
        soil = run.medium.ground_batch([40., 0.], [-96., -30.])
        assert soil == [run.medium.ground_at(40., -96.), run.medium.ground_at(0., -30.)]
        assert soil[0].conductivity_s_m == .005 and soil[1].conductivity_s_m == 5.
        assert soil[0].source == "Average land" and soil[1].relative_permittivity == 80.
        assert all(map(isfinite, run.medium.field((R+200, 0, 0))))
        self.medium = run.medium

    def trace_paths(self, batch):
        from pytrazers import trace_hops
        return trace_hops(self.trace, batch)

    def trace(self, batch):
        assert len(self.medium.ne_batch([s.start for s in batch.launches])) == len(batch.launches)
        for s in batch.launches:
            r = R + (255 if s.mode == "O" else 250)
            k = dot(s.start, s.direction)
            t = -k + sqrt(k*k + r*r - dot(s.start, s.start))
            apex = advance(s.start, s.direction, t)
            d = advance(s.direction, apex, -2*dot(apex, s.direction)/r**2)
            end = advance(apex, d, t)
            arc = 2*R*asin(min(1., dist(s.start, end)/(2*R)))
            yield Leg("ground", end, d, 2*t, 2*t, 2*t, arc, [apex])
