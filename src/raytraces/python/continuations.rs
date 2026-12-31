//! A multi-hop solver can look ahead. The engine still requests a continuation
//! only after it accepts the previous leg and performs its own soil/loss checks.
//! A changed launch or an evicted result takes the normal propagation path.
use hf_raytracers::{ExternalLaunch, Leg, Mode, Settings, Stop, EARTH};
use std::collections::HashMap;

pub(super) fn reflected(shot: ExternalLaunch, leg: &Leg) -> Result<ExternalLaunch, String> {
    if leg.stop != Stop::Ground {
        return Err("Python path continued after a non-ground stop.".into());
    }
    // Match the engine's spherical reflection, including normalization order.
    let start = leg.end.unit() * EARTH;
    let up = start.unit();
    let d = leg.direction.unit();
    Ok(ExternalLaunch {
        start,
        direction: (d - up * (2. * d.dot(up))).unit(),
        mode: shot.mode,
        hop: shot.hop + 1,
    })
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    values: [u64; 10],
    hop: usize,
    mode: u8,
    paths: bool,
    max_hops: usize,
    max_legs: usize,
}

fn key(s: &Settings, shot: ExternalLaunch) -> Key {
    let p = shot.start;
    let d = shot.direction;
    Key {
        values: [
            p.0,
            p.1,
            p.2,
            d.0,
            d.1,
            d.2,
            s.mhz,
            s.step_km,
            s.tolerance,
            s.max_km,
        ]
        .map(f64::to_bits),
        mode: match shot.mode {
            Mode::Scalar => 0,
            Mode::O => 1,
            Mode::X => 2,
        },
        hop: shot.hop,
        paths: s.paths,
        max_hops: s.max_hops,
        max_legs: s.max_legs,
    }
}

// A session is bound to one geometry, solver and frozen atmosphere. Never
// substitute a nearby shot, especially during endpoint refinement.
#[derive(Default)]
pub(super) struct Pending {
    entries: HashMap<Key, Leg>,
    bytes: usize,
}

fn cost(leg: &Leg) -> usize {
    std::mem::size_of::<(Key, Leg)>() + leg.path.capacity() * 24
}

impl Pending {
    pub fn store(&mut self, s: &Settings, shot: ExternalLaunch, leg: Leg, budget: usize) {
        if self.bytes + cost(&leg) > budget {
            self.entries.clear();
            self.bytes = 0;
        }
        self.bytes += cost(&leg);
        if let Some(old) = self.entries.insert(key(s, shot), leg) {
            self.bytes -= cost(&old);
        }
    }

    pub fn take(&mut self, s: &Settings, shot: ExternalLaunch) -> Option<Leg> {
        let leg = self.entries.remove(&key(s, shot))?;
        self.bytes -= cost(&leg);
        Some(leg)
    }
}
