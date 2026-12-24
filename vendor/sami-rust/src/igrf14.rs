//! IAGA IGRF-14. Gauss coefficients in nT, ordered g(n,0), g(n,1),
//! h(n,1), ..., g(n,n), h(n,n). The last column is nT/year.
use crate::{chemistry::InvalidState, inputs::Epoch};
use std::sync::LazyLock;

pub(crate) const EPOCHS: usize = 27; // 1900, 1905, ... 2030
const FIRST: f64 = 1900.;
const LAST: f64 = 2030.;
const OUTSIDE: InvalidState = InvalidState("IGRF-14 requires decimal years 1900.0 through 2030.0");

static COEFFICIENTS: LazyLock<[[f64; EPOCHS]; 195]> = LazyLock::new(|| {
    let mut rows = include_str!("../reference/igrf14/igrf14coeffs.txt")
        .lines()
        .skip(4);
    let data = std::array::from_fn(|i| {
        let mut fields = rows.next().unwrap().split_whitespace();
        let kind = fields.next().unwrap();
        let n = fields.next().unwrap().parse::<usize>().unwrap();
        let m = fields.next().unwrap().parse::<usize>().unwrap();
        assert!(m <= n && matches!(kind, "g" | "h") && (m != 0 || kind == "g"));
        assert_eq!(n * n + 2 * m - usize::from(m > 0 && kind == "g"), i + 1);
        let values = std::array::from_fn(|_| fields.next().unwrap().parse().unwrap());
        assert!(fields.next().is_none());
        values
    });
    assert!(rows.all(|line| line.trim().is_empty()));
    data
});

#[derive(Clone, Copy)]
pub(crate) struct ModelTime {
    pub year: f64,
    pub lower: usize,
    pub weight: f64,
}

impl ModelTime {
    pub fn new(year: f64) -> Result<Self, InvalidState> {
        if !(FIRST..=LAST).contains(&year) {
            return Err(OUTSIDE);
        }
        let lower = (((year - FIRST) / 5.) as usize).min(EPOCHS - 2);
        let weight = (year - (FIRST + 5. * lower as f64)) / 5.;
        Ok(Self {
            year,
            lower,
            weight,
        })
    }

    pub fn utc(t: Epoch) -> Result<Self, InvalidState> {
        t.validate()?;
        if t.year < FIRST as i32 || (t.year == LAST as i32 && (t.day != 1 || t.utc_seconds != 0.)) {
            return Err(OUTSIDE);
        }
        Self::new(
            t.year as f64 + (t.day as f64 - 1. + t.utc_seconds / 86400.) / t.days_in_year() as f64,
        )
    }

    // Index one corresponds to g(1,0), matching FELDG's zero monopole.
    fn term(self, i: usize) -> f64 {
        let row = &COEFFICIENTS[i - 1];
        let base = row[self.lower];
        let next = row[self.lower + 1];
        if self.lower == EPOCHS - 2 {
            base + next * (self.year - 2025.)
        } else {
            base + (next - base) * self.weight
        }
    }

    pub fn dipole_axis(self) -> [f64; 3] {
        [-self.term(2), -self.term(3), -self.term(1)]
    }

    // COFRM normalization and nT to gauss conversion for SAMI3's FELDG.
    pub fn feldg_coefficients(self) -> (usize, [f64; 196]) {
        // Interpolation from 1995 to 2000 introduces degrees 11 through 13.
        let degree = if self.year < 1995. { 10 } else { 13 };
        let mut gb = [0.; 196];
        let mut f0 = -1.0e-5;
        for n in 1..=degree {
            f0 *= n as f64 / 2.;
            gb[n * n] = self.term(n * n) * f0;
            let mut f = f0 / std::f64::consts::SQRT_2;
            for m in 1..=n {
                f /= ((n - m + 1) as f64 / (n + m) as f64).sqrt();
                let h = n * n + 2 * m;
                gb[h - 1] = self.term(h - 1) * f;
                gb[h] = self.term(h) * f;
            }
        }
        (degree, gb)
    }
}
