//! Describe what was observed at a receiver. A missing sample cannot establish
//! a physical cause such as absorption or a frequency above the MUF.
use super::{Metric, Raster};
use hf_raytracers::{Grid, EARTH};
use std::f64::consts::TAU;

/// Fixed category order keeps the same colors across methods and frequencies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Reason {
    #[default]
    Unverified,
    Terrain,
    Gap,
    Signal,
    Short,
    Beyond,
    OtherArc,
    Route,
    Limited,
    NoGround,
    EmptySector,
    Elevation,
    Stationary,
    Pair,
    Mixed,
    NoArc,
}

impl Reason {
    const ALL: [Self; 16] = [
        Self::Unverified,
        Self::Terrain,
        Self::Gap,
        Self::Signal,
        Self::Short,
        Self::Beyond,
        Self::OtherArc,
        Self::Route,
        Self::Limited,
        Self::NoGround,
        Self::EmptySector,
        Self::Elevation,
        Self::Stationary,
        Self::Pair,
        Self::Mixed,
        Self::NoArc,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Unverified => "No verified arrival",
            Self::Terrain => "TX terrain",
            Self::Gap => "Coverage gap",
            Self::Signal => "Insufficient SNR",
            Self::Short => "Returns fell short",
            Self::Beyond => "Returns overshot",
            Self::OtherArc => "Other arc only",
            Self::Route => "Route filtered out",
            Self::Limited => "Search incomplete",
            Self::NoGround => "No ground return",
            Self::EmptySector => "No return in sector",
            Self::Elevation => "Outside elevation range",
            Self::Stationary => "No stationary path",
            Self::Pair => "No usable ray pair",
            Self::Mixed => "Varies by frequency",
            Self::NoArc => "No return on this arc",
        }
    }

    pub(super) fn hint(self) -> &'static str {
        match self {
            Self::Unverified => "The search could not verify a usable path to this receiver. Try finer sampling or another frequency.",
            Self::Terrain => "Station A’s horizon blocked the modeled arrivals. Check the terrain profile and antenna height.",
            Self::Gap => "The cell overlaps the range of sampled returns in this sector, but no path was verified at its center. Try finer elevation steps or Refine coverage gaps.",
            Self::Signal => "A path reached this receiver, but its SNR missed the reliability target. Check Minimum TX power.",
            Self::Short => "All sampled returns on this arc in this bearing sector fell short of the cell. Try more hops or another frequency.",
            Self::Beyond => "All sampled returns on this arc in this bearing sector landed beyond the cell. This can indicate a skip zone. Try a lower frequency or finer elevation steps.",
            Self::OtherArc => "A path reached this receiver on the opposite arc. Switch between Short path and Long path to see it.",
            Self::Route => "An arrival at this cell was excluded by the great-circle filter. Choose Great-Circle or Non-GC under Great-Circle Restrictions.",
            Self::Limited => "The search or trace reached a limit before it could establish coverage. Check the search settings.",
            Self::NoGround => "No sampled ray returned to ground on either arc. Try a lower frequency or a wider elevation range.",
            Self::EmptySector => "No sampled ray landed in this bearing sector on the selected arc. Try more launch bearings or adaptive sampling.",
            Self::Elevation => "The receiver search found paths only outside the selected launch elevations. Widen the elevation range.",
            Self::Stationary => "Method F found no verified stationary path on this arc with the current settings. Try another frequency or hop limit.",
            Self::Pair => "Method J needs two suitable arrivals near a skip edge. No usable pair was found. Try a finer search or another method.",
            Self::Mixed => "No tested frequency produced a usable arrival here. The reasons differed across frequencies. Run a single frequency for details.",
            Self::NoArc => "The fan returned to ground only on the opposite arc. Try switching arcs or increasing the hop limit.",
        }
    }

    pub(super) fn raster(reasons: impl Iterator<Item = Option<Self>>) -> Raster {
        Raster {
            carrier_hz: None,
            metric: Metric::Failure,
            values: reasons.map(|r| r.map_or(f32::NAN, |v| v as usize as f32)).collect(),
            categories: Self::ALL.iter().map(|r| r.label().to_owned()).collect(),
            note: "Cells below the reliability target. Hover for an explanation and a suggested check. Return distances describe sampled rays in each bearing sector.".into(),
        }
    }

    pub(super) fn at(raster: &Raster, index: usize) -> Option<Self> {
        if raster.metric != Metric::Failure {
            return None;
        }
        let value = *raster.values.get(index)?;
        let code = value as usize;
        Self::ALL
            .get(code)
            .copied()
            .filter(|_| value == code as f32)
    }

    pub(super) fn counts(raster: &Raster) -> Vec<(Self, usize)> {
        let mut counts = [0; Self::ALL.len()];
        for i in 0..raster.values.len() {
            if let Some(reason) = Self::at(raster, i) {
                counts[reason as usize] += 1;
            }
        }
        let mut rows: Vec<_> = Self::ALL
            .into_iter()
            .zip(counts)
            .filter(|&(_, n)| n > 0)
            .collect();
        rows.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        rows
    }
}

/// Extent of the sampled landings in each receiver bearing sector, including
/// landings outside the visible map. Distances increase along the chosen arc.
pub(super) struct FanRanges(Vec<Option<(f64, f64)>>);

impl FanRanges {
    pub(super) fn new(columns: usize) -> Self {
        Self(vec![None; columns])
    }

    pub(super) fn record(&mut self, column: usize, km: f64) {
        let (lo, hi) = self.0[column].get_or_insert((km, km));
        *lo = lo.min(km);
        *hi = hi.max(km);
    }

    pub(super) fn misses(
        &self,
        grid: &Grid,
        long: bool,
        opposite: bool,
        incomplete: bool,
    ) -> impl Iterator<Item = Reason> + '_ {
        let empty = if self.0.iter().any(Option::is_some) {
            Reason::EmptySector
        } else if incomplete {
            Reason::Limited
        } else if opposite {
            Reason::NoArc
        } else {
            Reason::NoGround
        };
        let step = grid.radius_km / grid.ranges as f64;
        let rows = grid.ranges;
        self.0.iter().flat_map(move |bounds| {
            (0..rows).map(move |row| {
                let Some((lo, hi)) = *bounds else {
                    return empty;
                };
                let near = row as f64 * step;
                let far = near + step;
                let (start, end) = if long {
                    (TAU * EARTH - far, TAU * EARTH - near)
                } else {
                    (near, far)
                };
                if hi < start {
                    Reason::Short
                } else if lo > end {
                    Reason::Beyond
                } else {
                    Reason::Gap
                }
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legend_and_hover_use_the_same_reason_and_skip_successes() {
        let r = Reason::raster(Reason::ALL.into_iter().map(Some).chain([None]));
        for (i, reason) in Reason::ALL.into_iter().enumerate() {
            assert_eq!(Reason::at(&r, i), Some(reason));
            assert_eq!(super::super::display::value_text(&r, i), reason.label());
            assert!(!reason.hint().is_empty());
        }
        assert_eq!(Reason::at(&r, Reason::ALL.len()), None);
        let r = Reason::raster(
            [
                Some(Reason::Short),
                None,
                Some(Reason::Gap),
                Some(Reason::Gap),
            ]
            .into_iter(),
        );
        assert_eq!(Reason::counts(&r), [(Reason::Gap, 2), (Reason::Short, 1)]);
    }

    #[test]
    fn sampled_extents_follow_the_arc_and_include_landings_beyond_the_map() {
        use Reason::*;
        let grid = Grid {
            columns: 2,
            ranges: 3,
            radius_km: 300.,
            ..Grid::default()
        };
        let mut fan = FanRanges::new(2);
        let reasons =
            |fan: &FanRanges, long| fan.misses(&grid, long, false, false).collect::<Vec<_>>();
        assert_eq!(reasons(&fan, false), [NoGround; 6]);
        assert!(fan.misses(&grid, true, true, false).all(|r| r == NoArc));
        assert!(fan.misses(&grid, false, false, true).all(|r| r == Limited));
        fan.record(0, 150.);
        assert_eq!(
            reasons(&fan, false),
            [Beyond, Gap, Short, EmptySector, EmptySector, EmptySector]
        );
        fan.record(1, 400.);
        assert_eq!(&reasons(&fan, false)[3..], &[Beyond; 3]);
        let mut long = FanRanges::new(2);
        long.record(0, TAU * EARTH - 150.);
        assert_eq!(&reasons(&long, true)[..3], &[Short, Gap, Beyond]);
    }
}
