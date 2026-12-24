use super::*;
use mesh::Mesh;
impl Mesh {
    pub(super) fn sector(c: Configuration) -> Self {
        use mesh::*;
        let mut g = Self::new(
            c.along_field,
            c.field_lines,
            c.longitudes,
            c.segments,
            c.extra_points,
        );
        for (i, x) in [
            (ALTMIN, c.minimum_altitude_km),
            (RMIN, c.rmin),
            (GAMS, c.gams),
            (GAMP, c.gamp),
            (BLAT_MIN, c.minimum_latitude_deg),
            (BLAT_MAX, c.maximum_latitude_deg),
        ] {
            g.m[i] = x;
        }
        g.da_grid();
        g.volume();
        g.area();
        g.line();
        g.normal();
        g.vpsnormal();
        g.vhsnormal();
        g.bdirh();
        g.bdirp();
        g.facess();
        g
    }
    // DA_GRID adds 360 after a negative atan2. Its truncated PO180
    // makes that rotation slightly different from 2*pi. Reproduce the
    // offset in the two normals computed from BLONS, while leaving the
    // original Cartesian face vertices fixed in the sector frame.
    fn projections(&self, c: Configuration) -> [Vec<[f64; 2]>; 2] {
        use mesh::*;
        let project = |angle: f64| {
            let (sin, cos) = angle.sin_cos();
            (0..c.plane())
                .map(|q| {
                    let z = q + q / c.points_per_line();
                    let dot = |[x, y, h]: [usize; 3]| {
                        let vx = self.at(x, q);
                        let vz = self.at(h, q);
                        (vx * cos + vz * sin) * self.at(XNORMS, z)
                            + self.at(y, q) * self.at(YNORMS, z)
                            + (vz * cos - vx * sin) * self.at(ZNORMS, z)
                    };
                    [dot([VPSNX, VPSNY, VPSNZ]), dot([VHSNX, VHSNY, VHSNZ])]
                })
                .collect()
        };
        [project(0.), project(360. * PO180 - std::f64::consts::TAU)]
    }

    pub(super) fn at(&self, key: usize, i: usize) -> f64 {
        self.m[self.o[key] + i]
    }
}

use super::magnetic::{Magnetic, ARG};
use crate::{apex::Apex, hwm93::Hwm93};

impl Magnetic {
    pub(super) fn at_epoch(time: ModelTime) -> Self {
        let (degree, gb) = time.feldg_coefficients();
        let mut mag = Self::new(0, 0, 0);
        mag.m[magnetic::NMAX] = degree as f64;
        mag.m[magnetic::GB..magnetic::GB + gb.len()].copy_from_slice(&gb);
        mag
    }

    /// North, east, down and total field in gauss.
    pub(super) fn field(&mut self, p: Position) -> [f64; 4] {
        self.m[ARG..ARG + 4].copy_from_slice(&[1., p.latitude_deg, p.longitude_deg, p.altitude_km]);
        self.feldg(
            ARG,
            ARG + 1,
            ARG + 2,
            ARG + 3,
            ARG + 4,
            ARG + 5,
            ARG + 6,
            ARG + 7,
        );
        self.m[ARG + 4..ARG + 8].try_into().unwrap()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Site {
    pub b: f64,
    pub d: [[f64; 3]; 3],
}
pub(super) struct Grid {
    pub config: Configuration,
    pub magnetic_epoch: f64,
    pub mesh: Mesh,
    pub metrics: transport::Metrics,
    pub projections: [Vec<[f64; 2]>; 2],
    pub positions: Vec<Position>,
    pub sites: Vec<Site>,
    pub night: Vec<f64>,
    pub critical_cosines: Vec<f64>,
}
impl Grid {
    pub fn new(c: Configuration, time: ModelTime, pool: &ThreadPool) -> Result<Self> {
        c.validate()?;
        let nl = c.longitudes;
        let mesh = Mesh::sector(c);
        let a = Apex::new(time.year)?;
        let field = Magnetic::at_epoch(time);
        // Group longitudes at each altitude to reuse the Apex height expansion.
        let longitudes: Vec<_> = (0..nl).map(|k| longitude(k, nl)).collect();
        let packed = pool.install(|| {
            (0..c.len())
                .into_par_iter()
                .with_min_len(nl)
                .map_init(
                    || (a.clone(), field.clone()),
                    |(apex, mag), idx| {
                        let q = idx / nl;
                        let alt = mesh.at(mesh::ALTS, q);
                        let lat = mesh.at(mesh::BLATS, q);
                        let lon = longitudes[idx % nl];
                        if alt < 57.
                            || !alt.is_finite()
                            || [mesh.at(mesh::VOL, q), mesh.at(mesh::DS, q)]
                                .iter()
                                .any(|&v| !v.is_finite() || v <= 0.)
                        {
                            return Err(InvalidState("invalid SAMI3 mesh metric"));
                        }
                        let (mut pos, _) = apex.inverse_grid(lat, lon, alt, 1e-3)?;
                        pos.longitude_deg = pos.longitude_deg.rem_euclid(360.);
                        let mut d = apex.forward_grid(pos, 57.)?.d_vectors;
                        let [north, east, down, b] = mag.field(pos);
                        if !b.is_finite() || b <= 0. {
                            return Err(InvalidState("invalid FELDG magnetic field"));
                        }
                        d[2] = [east / b, north / b, -down / b];
                        Ok((pos, Site { b: b / 0.31, d }))
                    },
                )
                .collect::<Result<Vec<_>>>()
        })?;
        let (positions, sites) = (0..c.len())
            .map(|i| packed[(i % c.plane()) * nl + i / c.plane()])
            .unzip();
        drop(packed);
        let night = field::nightglow(&mesh, c);
        let critical_cosines = (0..c.plane())
            .map(|q| (PIE - (1. / (1. + mesh.at(mesh::ALTS, q) / RE)).asin()).cos())
            .collect();
        Ok(Self {
            critical_cosines,
            config: c,
            magnetic_epoch: time.year,
            projections: mesh.projections(c),
            metrics: transport::Metrics::new(&mesh, c),
            mesh,
            positions,
            sites,
            night,
        })
    }
    pub fn rotated_positions(&self, t: Epoch) -> Vec<Position> {
        if !self.config.corotation {
            return Vec::new();
        }
        self.positions
            .iter()
            .map(|&p| Position {
                longitude_deg: (p.longitude_deg - t.utc_seconds / 240.).rem_euclid(360.),
                ..p
            })
            .collect()
    }
    pub fn neutrals(&self, pool: &ThreadPool, t: Epoch, d: Drivers) -> Result<Vec<Neutral>> {
        let endpoint = msis::Endpoint::new(t, d);
        pool.install(|| {
            self.positions
                .par_iter()
                .with_min_len(256)
                .map_init(
                    || (self.config.wind == WindModel::Hwm93).then(Hwm93::new),
                    |m, &point| {
                        let mut p = point;
                        if self.config.corotation {
                            p.longitude_deg = (p.longitude_deg - t.utc_seconds / 240.) % 360.;
                        }
                        msis::evaluate(m.as_mut(), &endpoint, p, &self.config)
                    },
                )
                .collect()
        })
    }
}

const PO180: f64 = 1.745329e-2;
pub(super) fn wrapped(k: usize, nl: usize) -> usize {
    usize::from((k as f64 + 0.5) * (360. / nl as f64) * PO180 > std::f64::consts::PI)
}
/// Match DA_GRID's atan2 wrap using its truncated degree conversion.
/// Grid metrics are rotationally invariant, geographic mapping is not.
pub(super) fn longitude(k: usize, nl: usize) -> f64 {
    let radians = (k as f64 + 0.5) * (360. / nl as f64) * PO180;
    (radians.sin().atan2(radians.cos()) / PO180).rem_euclid(360.)
}
