//! Keep WSPR-2 reports separate by transmission. In particular, the map's
//! window-wide "latest per pair" aggregation cannot identify active listeners.
use super::filters::LinkFilters;
use crate::geo::maidenhead;
use hf_raytracers::{Control, Geo, EARTH};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

// wspr.live band IDs, including LF/MF and experimental channels within
// the engine's 70 MHz limit. Zero is a real band ID.
pub(super) const BANDS: [(i16, &str); 15] = [
    (-1, "2200 m"),
    (0, "630 m"),
    (1, "160 m"),
    (3, "80 m"),
    (5, "60 m"),
    (7, "40 m"),
    (10, "30 m"),
    (13, "22 m"),
    (14, "20 m"),
    (18, "17 m"),
    (21, "15 m"),
    (24, "12 m"),
    (28, "10 m"),
    (40, "8 m"),
    (50, "6 m"),
];
pub(super) const ALL: usize = BANDS.len();
pub(super) type Selection = [bool; ALL];
pub(super) const MAX_SLOTS: u8 = 5;
pub(super) const SLOT_MINUTES: u8 = 2;
const SLOT: i64 = SLOT_MINUTES as i64 * 60;

/// Freeze the requested number of completed slots at the instant Verify is clicked.
pub(super) fn window(now: i64, slots: u8) -> Range<i64> {
    let end = now.div_euclid(SLOT) * SLOT;
    end - i64::from(slots.clamp(1, MAX_SLOTS)) * SLOT..end
}

// Allow for the width of the WSPR passband and receiver calibration.
// E.g. a 5.366 MHz report does not establish monitoring at 5.288 MHz.
const CHANNEL_HZ: u32 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(super) struct Point(i32, i32);
impl Point {
    fn parse(lat: &str, lon: &str, loc: &str) -> Option<Self> {
        if !matches!(loc.len(), 6 | 8) || maidenhead::decode(loc).is_none() {
            return None;
        }
        let lat = lat.parse::<f64>().ok()?;
        let lon = lon.parse::<f64>().ok()?;
        if !(-90.0..=90.).contains(&lat) || !(-180.0..=180.).contains(&lon) {
            return None;
        }
        Some(Self((lat * 1e6).round() as i32, (lon * 1e6).round() as i32))
    }
    pub fn geo(self) -> Geo {
        Geo::new(self.0 as f64 / 1e6, self.1 as f64 / 1e6)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Case {
    pub slot: i64,
    pub band: usize,
    pub tx: usize,
    pub rx: usize,
    pub bearing: f32,
    pub km: f64,
    pub heard: bool,
    pub route: usize,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Route {
    pub from: Point,
    pub hz: u32,
    pub to: Point,
}

#[derive(Default)]
struct Counts {
    tx: HashSet<usize>,
    rx: HashSet<usize>,
    transmissions: usize,
    comparisons: usize,
    heard: usize,
}
#[derive(Default, Clone, Copy)]
pub(super) struct Stats {
    pub stations: usize,
    pub transmitters: usize,
    pub listeners: usize,
    pub transmissions: usize,
    pub comparisons: usize,
    pub heard: usize,
}
impl From<Counts> for Stats {
    fn from(c: Counts) -> Self {
        Self {
            stations: c.tx.union(&c.rx).count(),
            transmitters: c.tx.len(),
            listeners: c.rx.len(),
            transmissions: c.transmissions,
            comparisons: c.comparisons,
            heard: c.heard,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Data {
    pub start: i64,
    pub end: i64,
    pub selected: Selection,
    #[serde(skip)]
    pub stats: [Stats; ALL + 1],
    pub calls: Vec<String>,
    #[serde(with = "grid_pairs")]
    pub grids: HashMap<Point, String>,
    pub rows: Vec<Case>,
    pub routes: Arc<[Route]>,
    pub excluded: usize,
}

#[derive(Default)]
struct Site {
    locator: String,
    position: Option<Point>,
    conflict: bool,
    frequencies: Vec<u32>,
}
impl Site {
    fn add(&mut self, p: Point, hz: u32, loc: &str) {
        // Six- and eight-character fixes may refer to the same site.
        let loc = loc.to_ascii_uppercase();
        if !loc.starts_with(&self.locator) && !self.locator.starts_with(&loc) {
            self.conflict = true;
        } else if loc.len() > self.locator.len() {
            self.position = Some(p);
            self.locator = loc;
        } else if loc == self.locator && self.position != Some(p) {
            self.conflict = true;
        }
        self.frequencies.push(hz);
    }
    fn point(&self) -> Option<Point> {
        self.position.filter(|_| !self.conflict)
    }
}

#[derive(Default)]
struct Slot {
    tx: BTreeMap<usize, Site>,
    rx: BTreeMap<usize, Site>,
    heard: HashMap<(usize, usize), usize>,
    // A rejected decode must never become a synthetic non-reception if
    // both stations also appear with precise grids in other reports.
    rejected: HashSet<(usize, usize)>,
}

fn query(selected: Selection, window: &Range<i64>) -> String {
    let ids = BANDS
        .iter()
        .zip(selected)
        .filter(|(_, on)| *on)
        .map(|((id, _), _)| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    format!("SELECT toUnixTimestamp(time),band,tx_sign,tx_lat,tx_lon,rx_sign,rx_lat,rx_lon,frequency,tx_loc,rx_loc \
        FROM wspr.rx WHERE time >= toDateTime({}) AND time < toDateTime({}) \
        AND code = 1 AND band IN ({ids}) FORMAT TSV", window.start, window.end)
}

pub(super) fn fetch(
    selected: Selection,
    window: Range<i64>,
    filters: &LinkFilters,
    ctl: &Control,
) -> Result<Data, String> {
    let minutes = (window.end - window.start) / 60;
    let job = crate::job_log::Job::start(format!("WSPR · Live Verify · {minutes} min"));
    let text = crate::spots::verify_wspr_rows(&query(selected, &window));
    job.complete(&text, ctl.cancelled() || crate::priority::tracing());
    parse(&text?, selected, window, filters, ctl)
}

fn parse(
    text: &str,
    selected: Selection,
    window: Range<i64>,
    filters: &LinkFilters,
    ctl: &Control,
) -> Result<Data, String> {
    let mut slots = BTreeMap::<(usize, Reverse<i64>), Slot>::new();
    let mut calls = Vec::new();
    let mut ids = HashMap::new();
    let mut intern = |s: &str| {
        let name = s.trim().to_ascii_uppercase();
        if !name.bytes().any(|b| b.is_ascii_alphanumeric()) || name == "0" || name.contains('\\') {
            return None;
        }
        Some(*ids.entry(name.clone()).or_insert_with(|| {
            calls.push(name);
            calls.len() - 1
        }))
    };
    let mut excluded = 0;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        if ctl.cancelled() {
            return Err("Cancelled".into());
        }
        let mut f = line.split('\t');
        let fields: [&str; 11] = std::array::from_fn(|_| f.next().unwrap_or(""));
        let [time, band, tx, a, b, rx, c, d, hz, l, r] = fields;
        let valid = (|| {
            let t = time.parse::<i64>().ok()?;
            let key = band.parse::<i16>().ok()?;
            let i = BANDS.iter().position(|v| v.0 == key)?;
            let freq = hz.parse::<u32>().ok()?;
            if !selected[i]
                || !window.contains(&t)
                || t % SLOT != 0
                || !(1..=70_000_000).contains(&freq)
            {
                return None;
            }
            let (tx, rx) = (intern(tx)?, intern(rx)?);
            if tx == rx {
                return None;
            }
            Some((i, t, tx, rx, freq))
        })();
        let Some((band, time, tx, rx, hz)) = valid else {
            excluded += 1;
            continue;
        };
        let s = slots.entry((band, Reverse(time))).or_default();
        let (l, r) = (l.trim(), r.trim());
        let (Some(from), Some(to)) = (Point::parse(a, b, l), Point::parse(c, d, r)) else {
            excluded += 1;
            s.rejected.insert((tx, rx));
            continue;
        };
        s.tx.entry(tx).or_default().add(from, hz, l);
        s.rx.entry(rx).or_default().add(to, hz, r);
        *s.heard.entry((tx, rx)).or_default() += 1;
    }
    if slots.is_empty() && excluded > 0 {
        return Err("No usable time-stamped WSPR reports.".into());
    }
    let mut grids = HashMap::new();
    let mut rows = Vec::new();
    let mut routes = Vec::new();
    let mut cache = HashMap::new();
    for ((band, Reverse(slot)), mut s) in slots {
        for sender in s.tx.values_mut() {
            sender.frequencies.sort_unstable();
            let hz = sender.frequencies[sender.frequencies.len() / 2];
            sender.conflict |= sender
                .frequencies
                .iter()
                .any(|h| h.abs_diff(hz) > CHANNEL_HZ);
        }
        for (&(tx, rx), &n) in &s.heard {
            if s.tx[&tx].conflict || s.rx[&rx].conflict {
                excluded += n;
            }
        }
        // First establish activity from all precise reports. An in-area
        // listener may only have decoded a transmitter outside the TX area.
        s.rx.retain(|_, site| {
            site.point().is_some_and(|point| {
                let keep = filters.receive.contains(point, &site.locator);
                if keep {
                    grids.entry(point).or_insert_with(|| site.locator.clone());
                }
                keep
            })
        });
        for (tx, sender) in s.tx {
            if ctl.cancelled() {
                return Err("Cancelled".into());
            }
            let hz = sender.frequencies[sender.frequencies.len() / 2];
            let Some(from) = sender.point() else { continue };
            if !filters.send.contains(from, &sender.locator) {
                continue;
            }
            grids.entry(from).or_insert_with(|| sender.locator.clone());
            let mut links = Vec::with_capacity(s.rx.len());
            for (&rx, listener) in &s.rx {
                let Some(to) = listener.point() else { continue };
                let heard = s.heard.contains_key(&(tx, rx));
                if tx == rx
                    || from == to
                    || (!heard && s.rejected.contains(&(tx, rx)))
                    || !listener
                        .frequencies
                        .iter()
                        .any(|h| h.abs_diff(hz) <= CHANNEL_HZ)
                {
                    continue;
                }
                let km = from.geo().distance(to.geo());
                // Filter pairs after establishing same-slot activity, before
                // allocating routes or doing any raytracing.
                if !filters.length.contains(km)
                    || km < 1e-4
                    || (km - std::f64::consts::PI * EARTH).abs() < 1e-4
                {
                    continue;
                }
                links.push((
                    to,
                    Case {
                        slot,
                        band,
                        tx,
                        rx,
                        bearing: from.geo().bearing(to.geo()).rem_euclid(360.) as f32,
                        km,
                        heard,
                        route: 0,
                    },
                ));
            }
            if links.is_empty() {
                continue;
            }
            // A bearing can bracket different receivers in different slots.
            // Reuse a fan only for the same source, carrier and complete set
            // of eligible listener locations, regardless of who heard it.
            links.sort_unstable_by(|(p, a), (q, b)| {
                a.bearing
                    .total_cmp(&b.bearing)
                    .then(a.km.total_cmp(&b.km))
                    .then(p.cmp(q))
            });
            let mut sites: Vec<_> = links.iter().map(|&(to, _)| to).collect();
            sites.dedup();
            let entry = cache.entry((from, hz, sites));
            let base = *entry.or_insert_with_key(|(_, _, sites)| {
                let base = routes.len();
                routes.extend(sites.iter().map(|&to| Route { from, hz, to }));
                base
            });
            for (offset, group) in links.chunk_by_mut(|a, b| a.0 == b.0).enumerate() {
                for (_, row) in group {
                    row.route = base + offset;
                }
            }
            rows.extend(links.into_iter().map(|(_, row)| row));
        }
    }
    Ok(Data {
        start: window.start,
        end: window.end,
        selected,
        stats: statistics(&rows),
        calls,
        grids,
        rows,
        routes: routes.into(),
        excluded,
    })
}

// Preserve the grouping by band, slot and transmitter when subsetting.
// Only stations participating in eligible comparisons contribute to totals.
fn statistics(rows: &[Case]) -> [Stats; ALL + 1] {
    let mut counts: [Counts; ALL + 1] = std::array::from_fn(|_| Counts::default());
    let mut previous = None;
    for row in rows {
        let key = Some((row.band, row.slot, row.tx));
        for i in [ALL, row.band] {
            let c = &mut counts[i];
            if previous != key {
                c.tx.insert(row.tx);
                c.transmissions += 1;
            }
            c.rx.insert(row.rx);
            c.comparisons += 1;
            c.heard += usize::from(row.heard);
        }
        previous = key;
    }
    counts.map(Stats::from)
}

// JSON object keys cannot represent coordinate pairs.
mod grid_pairs {
    use super::*;
    pub fn serialize<S: serde::Serializer>(
        grids: &HashMap<Point, String>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.collect_seq(grids.iter())
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<HashMap<Point, String>, D::Error> {
        Ok(Vec::<(Point, String)>::deserialize(d)?
            .into_iter()
            .collect())
    }
}

impl Data {
    pub(super) fn restore(&mut self) -> Result<(), String> {
        if chrono::DateTime::from_timestamp(self.start, 0).is_none()
            || chrono::DateTime::from_timestamp(self.end, 0).is_none()
            || self
                .routes
                .iter()
                .any(|r| !self.grids.contains_key(&r.from) || !self.grids.contains_key(&r.to))
            || self.rows.iter().any(|row| {
                row.band >= ALL
                    || row.route >= self.routes.len()
                    || row.tx >= self.calls.len()
                    || row.rx >= self.calls.len()
                    || !(self.start..self.end).contains(&row.slot)
            })
        {
            return Err("Invalid saved WSPR comparisons.".into());
        }
        self.stats = statistics(&self.rows);
        Ok(())
    }

    pub(super) fn subset(&self, filters: &LinkFilters) -> Self {
        // Evaluate each geographic predicate once per station, not once per
        // comparison. Keep route indices stable for the cached predictions.
        let keep: HashMap<_, _> = self
            .grids
            .iter()
            .map(|(&p, g)| {
                (
                    p,
                    (filters.send.contains(p, g), filters.receive.contains(p, g)),
                )
            })
            .collect();
        let include: Vec<_> = self
            .routes
            .iter()
            .map(|r| keep[&r.from].0 && keep[&r.to].1)
            .collect();
        let rows = self
            .rows
            .iter()
            .filter(|row| include[row.route] && filters.length.contains(row.km))
            .cloned()
            .collect::<Vec<_>>();
        Self {
            start: self.start,
            end: self.end,
            selected: self.selected,
            stats: statistics(&rows),
            rows,
            routes: self.routes.clone(),
            grids: self.grids.clone(),
            calls: self.calls.clone(),
            excluded: self.excluded,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listeners_require_the_same_slot_band_and_channel() {
        let raw = "120\t7\tA1\t41\t10\tRX1\t48\t2\t7040100\tJN51aa\tJN18aa
120\t7\ta1\t41\t10\tRX1\t48\t2\t7040100\tJN51aa\tJN18aa
120\t7\tB1\t44\t3\tRX2\t46\t8\t7040150\tJN12aa\tJN46aa
240\t7\tB1\t44\t3\tRX1\t48\t2\t7040150\tJN12aa\tJN18aa
120\t14\tB1\t44\t3\tRX3\t46\t8\t14097150\tJN12aa\tJN46aa
120\t7\tC1\t44\t3\tRX4\t48\t2\t7044150\tJN12aa\tJN18aa
360\t7\tA1\t41\t10\tRX1\t48\t2\t7040100\tJN51aa\tJN18aa
390\t7\tB1\t44\t3\tRX9\t46\t8\t7040150\tJN12aa\tJN46aa
720\t7\tB1\t44\t3\tRX9\t46\t8\t7040150\tJN12aa\tJN46aa";
        let d = parse(
            raw,
            [true; ALL],
            window(720, 5),
            &LinkFilters::default(),
            &Control::default(),
        )
        .unwrap();
        let a = d
            .rows
            .iter()
            .filter(|r| d.calls[r.tx] == "A1")
            .collect::<Vec<_>>();
        assert_eq!(a.len(), 3);
        assert!(a
            .iter()
            .any(|r| d.calls[r.rx] == "RX2" && r.slot == 120 && !r.heard));
        assert_eq!((d.stats[ALL].comparisons, d.stats[ALL].heard), (8, 6));
        assert_eq!(d.stats[ALL].stations, 7);
        assert_eq!(d.stats[5].listeners, 3);
        // A1 and B1 each have two listeners at 120 and just one in
        // another slot, even though the carrier and transmitter repeat.
        let jobs = super::super::batches(&d);
        assert_eq!(
            jobs.iter().map(|b| b.routes.len()).collect::<Vec<_>>(),
            [2, 2, 1, 1, 1, 1]
        );
        assert_eq!(d.routes.len(), 8);
        assert_eq!(d.excluded, 2);
    }
    #[test]
    fn co_located_listeners_share_the_fan_but_keep_their_own_reports() {
        let raw = "120	7	A1	41	10	RX1	48	2	7040100	JN51aa	JN18aa
120	7	B1	44	3	RX2	48	2	7040150	JN12aa	JN18aa
240	7	A1	41	10	RX2	48	2	7040100	JN51aa	JN18aa";
        let d = parse(
            raw,
            [true; ALL],
            window(720, 5),
            &LinkFilters::default(),
            &Control::default(),
        )
        .unwrap();
        let a: Vec<_> = d
            .rows
            .iter()
            .filter(|row| d.calls[row.tx] == "A1")
            .collect();
        assert_eq!(a.len(), 3);
        assert_eq!(a.iter().filter(|row| row.heard).count(), 2);
        assert!(a.iter().all(|row| row.route == a[0].route));
        assert_eq!(super::super::batches(&d).len(), 2);
        assert_eq!(d.routes.len(), 2);
    }

    #[test]
    fn compatible_locators_keep_the_best_fix_and_conflicts_are_excluded() {
        let rows = "120\t7\tA1\t41\t10\tRX1\t48\t2\t7040100\tJN51aa\tJN18aa
120\t7\tA1\t41\t10\tRX1\t48.02\t2.04\t7040100\tJN51aa\tJN18aa49
120\t7\tA1\t41\t10\tRX2\t48\t2\t7040100\tJN51aa\tJN18aa
120\t7\tA1\t41\t10\tRX2\t46\t8\t7040100\tJN51aa\tJN46aa";
        let d = parse(
            rows,
            [true; ALL],
            window(720, 5),
            &LinkFilters::default(),
            &Control::default(),
        )
        .unwrap();
        assert_eq!(
            (d.stats[ALL].listeners, d.rows.len(), d.excluded),
            (1, 1, 2)
        );
        assert_eq!(d.routes[0].to, Point(48_020_000, 2_040_000));
    }
    #[test]
    fn coarse_reports_neither_create_stations_nor_turn_into_missed_links() {
        let raw = "120\t7\tA1\t41\t10\tRX1\t48\t2\t7040100\tJN51aa\tJN18aa
120\t7\tB1\t44\t3\tRX2\t46\t8\t7040100\tJN12aa\tJN46aa
120\t7\tA1\t41\t10\tRX2\t46\t8\t7040100\tJN51\tJN46aa
120\t7\tC1\t44\t3\tRX1\t48\t2\t7040100\tJN12aa\tJN18
120\t7\tA1\t41\t10\tRX3\t49\t3\t7040100\tJN51\tJN19aa";
        let d = parse(
            raw,
            [true; ALL],
            window(720, 5),
            &LinkFilters::default(),
            &Control::default(),
        )
        .unwrap();
        assert_eq!(
            (
                d.excluded,
                d.stats[ALL].stations,
                d.rows.len(),
                d.stats[ALL].heard
            ),
            (3, 4, 3, 2)
        );
        assert!(!d
            .rows
            .iter()
            .any(|r| d.calls[r.tx] == "A1" && d.calls[r.rx] == "RX2"));
        assert!(d
            .rows
            .iter()
            .any(|r| d.calls[r.tx] == "B1" && d.calls[r.rx] == "RX1" && !r.heard));
        assert!(d.grids.values().all(|g| g.len() >= 6));
        let empty = parse(
            "120\t7\tX\t41\t10\tY\t48\t2\t7040100\tJN51\tJN18",
            [true; ALL],
            window(720, 5),
            &LinkFilters::default(),
            &Control::default(),
        )
        .unwrap();
        assert!(empty.rows.is_empty() && empty.routes.is_empty());
    }

    #[test]
    fn directional_filters_preserve_evidence_from_outside_the_area() {
        use super::super::filters::Area;
        let raw = "120\t7\tA1\t41\t10\tRX1\t48\t2\t7040100\tJN51aa\tJN18aa
120\t7\tB1\t44\t3\tRX2\t46\t8\t7040150\tJN12aa\tJN46aa";
        let filters = LinkFilters {
            send: Area::Grid("JN51".into()),
            receive: Area::Radius {
                center: crate::geo::LatLon::new(46., 8.),
                km: 10,
                label: "RX2".into(),
            },
            ..Default::default()
        };
        let load = |scope: &LinkFilters| {
            parse(raw, [true; ALL], window(720, 5), scope, &Control::default()).unwrap()
        };
        let run = load(&filters);
        assert_eq!(run.routes.len(), 1);
        let full = load(&LinkFilters::default());
        assert_eq!(full.rows.len(), 4);
        let filtered = full.subset(&filters);
        for d in [&run, &filtered] {
            assert_eq!(
                (
                    d.rows.len(),
                    d.stats[ALL].stations,
                    d.stats[5].transmissions
                ),
                (1, 2, 1)
            );
            let row = &d.rows[0];
            assert_eq!(
                (&*d.calls[row.tx], &*d.calls[row.rx], row.heard),
                ("A1", "RX2", false)
            );
        }
        let reversed = LinkFilters {
            send: filters.receive,
            receive: filters.send,
            ..Default::default()
        };
        assert!(load(&reversed).rows.is_empty());
        assert!(full.subset(&reversed).rows.is_empty());
    }

    #[test]
    fn path_length_limits_both_routes_and_cached_results() {
        use super::super::filters::PathLength;
        // One sender, with receivers approximately 556, 1668 and 3336 km away.
        let raw = "120\t7\tA1\t0\t0\tRX1\t0\t5\t7040100\tJJ00aa\tJJ20ma
120\t7\tA1\t0\t0\tRX2\t0\t15\t7040100\tJJ00aa\tJJ70ma
120\t7\tA1\t0\t0\tRX3\t0\t30\t7040100\tJJ00aa\tKJ50aa";
        let load = |filters: &LinkFilters| {
            parse(
                raw,
                [true; ALL],
                window(720, 5),
                filters,
                &Control::default(),
            )
            .unwrap()
        };
        let full = load(&LinkFilters::default());
        assert_eq!(full.routes.len(), 3);
        for (min, max, expected) in [
            (None, Some(1000), vec!["RX1"]),
            (Some(1000), Some(2000), vec!["RX2"]),
            (Some(1000), None, vec!["RX2", "RX3"]),
            (Some(4000), None, vec![]),
        ] {
            let filters = LinkFilters {
                length: PathLength { min, max },
                ..Default::default()
            };
            let run = load(&filters);
            assert_eq!(run.routes.len(), expected.len());
            for data in [&run, &full.subset(&filters)] {
                assert_eq!(
                    data.rows
                        .iter()
                        .map(|r| data.calls[r.rx].as_str())
                        .collect::<Vec<_>>(),
                    expected
                );
                assert_eq!(data.stats[ALL].listeners, expected.len());
                assert_eq!(data.stats[5].comparisons, expected.len());
                assert_eq!(
                    data.stats[5].transmissions,
                    usize::from(!expected.is_empty())
                );
            }
        }
    }

    #[test]
    fn radius_crosses_the_dateline() {
        use super::super::filters::Area;
        let radius = Area::Radius {
            center: crate::geo::LatLon::new(0., 179.9),
            km: 25,
            label: String::new(),
        };
        assert!(radius.contains(Point(0, -179_900_000), "AJ00BA"));
        assert!(!radius.contains(Point(0, -179_800_000), "AJ00CA"));
    }

    #[test]
    fn requests_only_selected_bands_at_a_fixed_epoch() {
        let q = query(BANDS.map(|(id, _)| id == 0 || id == 14), &window(1200, 5));
        assert!(
            q.contains("band IN (0,14)")
                && q.contains("time >= toDateTime(600)")
                && q.contains("time < toDateTime(1200)")
                && q.contains("code = 1")
        );
    }

    #[test]
    fn selected_history_excludes_older_and_in_progress_slots() {
        let reports = (0..=6)
            .map(|i| {
                format!(
                    "{}\t7\tA1\t41\t10\tRX1\t48\t2\t7040100\tJN51aa\tJN18aa\n",
                    i * 120
                )
            })
            .collect::<String>();
        for count in 1..=5 {
            let range = window(839, count);
            let start = 720 - i64::from(count) * 120;
            let q = query([true; ALL], &range);
            assert!(q.contains(&format!(
                "time >= toDateTime({start}) AND time < toDateTime(720)"
            )));
            let d = parse(
                &reports,
                [true; ALL],
                range,
                &LinkFilters::default(),
                &Control::default(),
            )
            .unwrap();
            assert_eq!((d.start, d.end), (start, 720));
            assert_eq!(d.rows.len(), usize::from(count));
            assert_eq!(d.routes.len(), 1);
            assert_eq!(super::super::batches(&d).len(), 1);
            assert_eq!(d.rows.first().unwrap().slot, 600);
            assert_eq!(d.rows.last().unwrap().slot, start);
        }
    }
}

#[cfg(test)]
pub(super) fn sample() -> Data {
    let input = "120\t7\tA1\t41\t10\tRX1\t48\t2\t7040100\tJN51aa\tJN18aa
120\t7\tB1\t44\t3\tRX2\t46\t8\t7040150\tJN12aa\tJN46aa
120\t14\tB1\t44\t3\tRX2\t46\t8\t14097150\tJN12aa\tJN46aa";
    parse(
        input,
        [true; ALL],
        window(720, 5),
        &LinkFilters::default(),
        &Control::default(),
    )
    .unwrap()
}
