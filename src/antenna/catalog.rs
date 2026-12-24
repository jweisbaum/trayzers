//! Standard HF antennas for every amateur band, built from wavelength
//! proportions and then tuned: the driven length is adjusted with the
//! method-of-moments solver until the feed point is resonant (reactance near
//! zero) at the band's design frequency over average ground.
//!
//! Models follow the solver's axes: +x is the direction the placement's
//! bearing refers to (the beam direction of the Yagis, broadside to the wire
//! antennas), z is height above ground.

use super::model::{AntennaModel, Ground, Place, Source, SourceKind, Wire, C0_M_S};
use super::mom;

/// An amateur HF band and the frequency the antennas are tuned for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub name: &'static str,
    pub freq_mhz: f64,
}

pub const BANDS: [Band; 10] = [
    Band {
        name: "160 m",
        freq_mhz: 1.85,
    },
    Band {
        name: "80 m",
        freq_mhz: 3.65,
    },
    Band {
        name: "60 m",
        freq_mhz: 5.36,
    },
    Band {
        name: "40 m",
        freq_mhz: 7.1,
    },
    Band {
        name: "30 m",
        freq_mhz: 10.125,
    },
    Band {
        name: "20 m",
        freq_mhz: 14.15,
    },
    Band {
        name: "17 m",
        freq_mhz: 18.11,
    },
    Band {
        name: "15 m",
        freq_mhz: 21.2,
    },
    Band {
        name: "12 m",
        freq_mhz: 24.94,
    },
    Band {
        name: "10 m",
        freq_mhz: 28.4,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dipole,
    InvertedV,
    Vertical,
    GroundPlane,
    Loop,
    Yagi2,
    Yagi3,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Dipole,
        Kind::InvertedV,
        Kind::Vertical,
        Kind::GroundPlane,
        Kind::Loop,
        Kind::Yagi2,
        Kind::Yagi3,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Dipole => "Half-wave dipole",
            Kind::InvertedV => "Inverted V",
            Kind::Vertical => "Quarter-wave vertical",
            Kind::GroundPlane => "Ground plane, 4 radials",
            Kind::Loop => "Full-wave loop",
            Kind::Yagi2 => "2-element Yagi",
            Kind::Yagi3 => "3-element Yagi",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Kind::Dipole => "Flat, centre-fed, half a wavelength up (10 to 20 m). Broadside along the bearing.",
            Kind::InvertedV => "Centre-fed at the apex, legs sloping down by up to 30°.",
            Kind::Vertical => "Ground-mounted quarter-wave radiator fed at the base against the ground.",
            Kind::GroundPlane => "Quarter-wave vertical with four horizontal quarter-wave radials, raised clear of the ground.",
            Kind::Loop => "Square one-wavelength loop in a vertical plane, fed at the middle of the bottom wire (horizontal polarisation).",
            Kind::Yagi2 => "Driven element and reflector, 0.15 λ apart, beaming along the bearing.",
            Kind::Yagi3 => "Reflector, driven element and director, 0.2 λ apart, beaming along the bearing.",
        }
    }
}

/// Average ground, as the rest of the app assumes.
const GROUND: Ground = Ground::Real {
    eps_r: 13.0,
    sigma: 0.005,
};
/// 2 mm copper wire.
const WIRE_RADIUS_M: f64 = 0.001;
/// 25 mm aluminium tubing for the Yagi elements.
const TUBE_RADIUS_M: f64 = 0.0125;

fn wire(a: [f64; 3], b: [f64; 3], radius_m: f64, segments: usize) -> Wire {
    Wire {
        a,
        b,
        radius_m,
        segments,
        conductivity: None,
    }
}

/// Height of the horizontal antennas: half a wavelength, within 10 to 20 m.
fn mast_height_m(lam: f64) -> f64 {
    (lam / 2.0).clamp(10.0, 20.0)
}

/// The antenna with its driven length scaled by `k` (1 is the nominal,
/// slightly long, proportion).
fn build(kind: Kind, band: Band, k: f64) -> AntennaModel {
    let lam = C0_M_S / (band.freq_mhz * 1e6);
    let h = mast_height_m(lam);
    let feed = |wire: usize, t: f64| Source {
        at: Place { wire, t },
        kind: SourceKind::Voltage,
        magnitude: 1.0,
        phase_deg: 0.0,
    };
    let (wires, source) = match kind {
        Kind::Dipole => {
            let half = 0.25 * lam * k;
            (
                vec![wire([0.0, -half, h], [0.0, half, h], WIRE_RADIUS_M, 21)],
                feed(0, 0.5),
            )
        }
        Kind::InvertedV => {
            let leg = 0.25 * lam * k;
            // Slope the legs by 30°, less when that would bring the ends below 2.5 m.
            let droop = ((h - 2.5) / leg).clamp(0.0, 0.5).asin();
            let (dy, dz) = (leg * droop.cos(), leg * droop.sin());
            (
                vec![
                    wire([0.0, -dy, h - dz], [0.0, 0.0, h], WIRE_RADIUS_M, 11),
                    wire([0.0, 0.0, h], [0.0, dy, h - dz], WIRE_RADIUS_M, 11),
                ],
                feed(0, 1.0),
            )
        }
        Kind::Vertical => {
            let q = 0.25 * lam * k;
            (
                vec![wire([0.0, 0.0, 0.0], [0.0, 0.0, q], WIRE_RADIUS_M, 12)],
                feed(0, 0.5 / 12.0),
            )
        }
        Kind::GroundPlane => {
            let q = 0.25 * lam * k;
            // Radial hub a twentieth of a wavelength up, at least 3 m.
            let hub = (0.05 * lam).max(3.0);
            let mut wires = vec![wire(
                [0.0, 0.0, hub],
                [0.0, 0.0, hub + q],
                WIRE_RADIUS_M,
                10,
            )];
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                wires.push(wire(
                    [0.0, 0.0, hub],
                    [dx * q, dy * q, hub],
                    WIRE_RADIUS_M,
                    10,
                ));
            }
            (wires, feed(0, 0.05))
        }
        Kind::Loop => {
            let side = 0.25 * lam * k;
            let half = side / 2.0;
            // Bottom wire a quarter wavelength up, within 3 to 12 m.
            let z0 = (0.25 * lam).clamp(3.0, 12.0);
            let z1 = z0 + side;
            (
                vec![
                    wire([0.0, -half, z0], [0.0, half, z0], WIRE_RADIUS_M, 11),
                    wire([0.0, half, z0], [0.0, half, z1], WIRE_RADIUS_M, 11),
                    wire([0.0, half, z1], [0.0, -half, z1], WIRE_RADIUS_M, 11),
                    wire([0.0, -half, z1], [0.0, -half, z0], WIRE_RADIUS_M, 11),
                ],
                feed(0, 0.5),
            )
        }
        Kind::Yagi2 | Kind::Yagi3 => {
            let el = |x: f64, len: f64| {
                wire(
                    [x * lam, -0.5 * len * lam, h],
                    [x * lam, 0.5 * len * lam, h],
                    TUBE_RADIUS_M,
                    15,
                )
            };
            // Only the driven element is tuned; the parasitic elements keep
            // the proportions that set the pattern.
            let driven = el(0.0, 0.5 * k);
            if kind == Kind::Yagi2 {
                (vec![el(-0.15, 0.495), driven], feed(1, 0.5))
            } else {
                (vec![el(-0.2, 0.495), driven, el(0.2, 0.45)], feed(1, 0.5))
            }
        }
    };
    AntennaModel {
        title: format!("{} {}", band.name, kind.label()),
        freq_mhz: band.freq_mhz,
        wires,
        sources: vec![source],
        loads: Vec::new(),
        lines: Vec::new(),
        ground: GROUND,
        conductivity: None,
        notes: Vec::new(),
    }
}

/// The antenna of `kind` for `band`, tuned to resonance at the band's design
/// frequency. A note on the model records the result.
pub fn tuned(kind: Kind, band: Band) -> AntennaModel {
    let reactance = |k: f64| mom::feed_impedance(&build(kind, band, k)).map(|z| z.im);
    // Secant search on the length factor from two slightly short guesses.
    let (mut k0, mut k1) = (0.94, 0.98);
    let mut best: Option<(f64, f64)> = None;
    if let (Ok(mut x0), Ok(mut x1)) = (reactance(k0), reactance(k1)) {
        best = Some(if x0.abs() < x1.abs() {
            (k0, x0)
        } else {
            (k1, x1)
        });
        for _ in 0..12 {
            if x1.abs() < 0.2 || (x1 - x0).abs() < 1e-9 {
                break;
            }
            let k2 = (k1 - x1 * (k1 - k0) / (x1 - x0)).clamp(0.8, 1.15);
            let Ok(x2) = reactance(k2) else {
                break;
            };
            (k0, x0, k1, x1) = (k1, x1, k2, x2);
            if best.is_none_or(|(_, xb)| x1.abs() < xb.abs()) {
                best = Some((k1, x1));
            }
        }
    }
    let mut model = build(kind, band, best.map_or(0.97, |b| b.0));
    model.notes.push(kind.describe().to_string());
    model.notes.push(match mom::feed_impedance(&model) {
        Ok(z) if z.im.abs() < 2.0 => format!(
            "Tuned to resonance at {} MHz over average ground: feed point {:.0} {:+.1}j Ω.",
            band.freq_mhz, z.re, z.im
        ),
        Ok(z) => format!(
            "Not fully resonant at {} MHz: feed point {:.0} {:+.1}j Ω.",
            band.freq_mhz, z.re, z.im
        ),
        Err(e) => format!("Could not be tuned: {e}"),
    });
    model
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_antenna_tunes_on_every_band() {
        let t0 = std::time::Instant::now();
        for kind in Kind::ALL {
            for band in BANDS {
                let m = tuned(kind, band);
                let z = mom::feed_impedance(&m).unwrap_or_else(|e| panic!("{}: {e}", m.title));
                println!("{:<32} {:7.1} {:+6.2}j Ω", m.title, z.re, z.im);
                assert!(z.im.abs() < 2.0, "{} not resonant: {z}", m.title);
                assert!((5.0..=400.0).contains(&z.re), "{}: {z}", m.title);
            }
        }
        println!("70 antennas tuned in {:.2} s", t0.elapsed().as_secs_f64());
    }

    #[test]
    fn yagi_beams_along_plus_x() {
        let m = tuned(Kind::Yagi3, BANDS[5]);
        let s = mom::solve(&m).unwrap();
        let (peak, el, az) = s.pattern.peak();
        let back = s.pattern.at(el, 180);
        println!("20 m Yagi peak {peak:.1} dBi at el {el} az {az}, back {back:.1}");
        assert!(az <= 10 || az >= 350, "peak azimuth {az}");
        assert!(peak - back > 8.0, "front {peak:.1}, back {back:.1}");
    }
}
