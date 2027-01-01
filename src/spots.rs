//! Reception reports from the air: WSPR spots (the public wspr.live
//! database) and Reverse Beacon Network spots (the feed behind the RBN
//! website's own spot list). Each spot is a path that was open: a
//! transmitter heard by a receiver, drawn as a great-circle line.

use crate::geo::LatLon;
use crate::layers::{self, MapView};
use egui::{Color32, Painter, Pos2, Stroke};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The rolling time windows on offer, minutes.
pub const WINDOWS_MIN: [u32; 4] = [1, 5, 10, 15];
/// The longest of them, seconds.
const LONGEST_S: i64 = 15 * 60;

/// Most RBN spots held (the newest are kept).
const RBN_HELD: usize = 6000;
/// RBN gives at most this many spots per request.
const RBN_ROWS: usize = 100;
const WSPR_EVERY: Duration = Duration::from_secs(120);
const RBN_EVERY: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Wspr,
    Rbn,
    Psk,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Wspr => "WSPR",
            Source::Rbn => "RBN",
            Source::Psk => "PSK Reporter",
        }
    }
}

/// One path heard: for WSPR, every report of a pair of stations on a band
/// in the window, taken together; for RBN, one spot.
#[derive(Clone, Debug)]
pub struct Spot {
    pub id: u64,
    /// Unix time of the (latest) report.
    pub t: i64,
    pub source: Source,
    /// The station heard.
    pub tx: String,
    /// The station that heard it.
    pub rx: String,
    pub tx_pos: LatLon,
    pub rx_pos: LatLon,
    pub khz: f64,
    /// SNR, dB: WSPR in 2.5 kHz (the best of the reports), RBN as the
    /// skimmer gives it.
    pub snr: f32,
    /// Reports taken together.
    pub count: u32,
    /// Transmit power, dBm, when the report carries it (WSPR does).
    pub power_dbm: Option<f32>,
}

impl Spot {
    pub fn frequency_mhz(&self) -> f64 {
        self.khz / 1000.0
    }

    /// Keep unreported powers distinct from a 0 dBm (1 mW) transmission.
    pub fn power_w(&self) -> Option<f64> {
        let dbm = self.power_dbm.filter(|p| p.is_finite())?;
        let watts = 10f64.powf((f64::from(dbm) - 30.0) / 10.0);
        (watts.is_finite() && watts > 0.0).then_some(watts)
    }
}

// Only permit known band names on disk. No borrowed text from the JSON
// document outlives deserialization.
type BandName = &'static str;

/// What to fetch and show.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Config {
    pub wspr: bool,
    pub rbn: bool,
    pub psk: bool,
    pub window_min: u32,
    /// Only spots with this callsign at either end; empty for all. Applied
    /// here to what was fetched: it is never part of a request.
    pub call: String,
    /// Only spots on this band (a name from [`BANDS`]); None for all.
    #[serde(deserialize_with = "saved_band")]
    pub band: Option<BandName>,
    /// Only spots with an end near a station.
    pub near: Near,
    /// Which end has to be near it.
    pub near_end: End,
    pub near_miles: f64,
    /// Only spots sent with at most this power, W. Spots that do not say
    /// their power (everything but WSPR) do not pass.
    pub max_power_w: Option<f64>,
    /// Only spots heard at this SNR or better, dB.
    pub min_snr_db: Option<f32>,
    /// Only paths at least, and at most, this long, km.
    pub min_km: Option<f64>,
    pub max_km: Option<f64>,
    /// Where stations A and B are, for the filter; never part of a request.
    #[serde(skip)]
    pub station_a: Option<LatLon>,
    #[serde(skip)]
    pub station_b: Option<LatLon>,
}

/// The station an end of a path has to be near.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Near {
    Off,
    A,
    B,
    Either,
}

/// The end of a path that has to be near the station.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum End {
    Either,
    Tx,
    Rx,
}

fn saved_band<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<&'static str>, D::Error> {
    let band: Option<String> = serde::Deserialize::deserialize(d)?;
    Ok(BANDS.iter().find(|b| Some(b.2) == band.as_deref()).map(|b| b.2))
}

impl Config {
    /// Whether a path passes the filters: time window, callsign, band and
    /// nearness to a station.
    pub fn passes(&self, s: &Spot, now: i64) -> bool {
        if s.t < now - self.window_min as i64 * 60 {
            return false;
        }
        if !self.call.is_empty() && !is_call(&s.tx, &self.call) && !is_call(&s.rx, &self.call) {
            return false;
        }
        if let Some(band) = self.band {
            if band_of(s.khz).map(|b| b.0) != Some(band) {
                return false;
            }
        }
        if let Some(max_w) = self.max_power_w {
            if s.power_w().is_none_or(|w| w > max_w * 1.0001) {
                return false;
            }
        }
        if self.min_snr_db.is_some_and(|min| s.snr < min) {
            return false;
        }
        if self.min_km.is_some() || self.max_km.is_some() {
            let km = crate::geo::angular_distance(s.tx_pos, s.rx_pos) * crate::geo::EARTH_RADIUS_KM;
            if self.min_km.is_some_and(|m| km < m) || self.max_km.is_some_and(|m| km > m) {
                return false;
            }
        }
        let stations: Vec<LatLon> = match self.near {
            Near::Off => return true,
            Near::A => self.station_a.into_iter().collect(),
            Near::B => self.station_b.into_iter().collect(),
            Near::Either => self.station_a.into_iter().chain(self.station_b).collect(),
        };
        let reach = self.near_miles * KM_PER_MILE / crate::geo::EARTH_RADIUS_KM;
        let near = |p: LatLon| {
            stations
                .iter()
                .any(|q| crate::geo::angular_distance(p, *q) <= reach)
        };
        match self.near_end {
            End::Tx => near(s.tx_pos),
            End::Rx => near(s.rx_pos),
            End::Either => near(s.tx_pos) || near(s.rx_pos),
        }
    }
}

pub const KM_PER_MILE: f64 = 1.609344;

impl Default for Config {
    fn default() -> Self {
        Self {
            wspr: false,
            rbn: false,
            psk: false,
            window_min: 1,
            call: String::new(),
            band: None,
            near: Near::Off,
            near_end: End::Either,
            near_miles: 20.0,
            max_power_w: None,
            min_snr_db: None,
            min_km: None,
            max_km: None,
            station_a: None,
            station_b: None,
        }
    }
}

/// A callsign as typed, tidied: upper case, letters, digits and the stroke
/// only.
pub fn clean_call(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '/')
        .take(12)
        .collect::<String>()
        .to_ascii_uppercase()
}

#[derive(Default)]
pub struct SourceState {
    pub spots: Vec<Spot>,
    /// How many paths the source has for the window, when it says.
    pub total: Option<u64>,
    pub updated: Option<Instant>,
    pub error: Option<String>,
}

struct Shared {
    cfg: Mutex<Config>,
    wspr: Mutex<SourceState>,
    rbn: Mutex<SourceState>,
    psk: Mutex<SourceState>,
    generation: AtomicU64,
}

/// The fetcher: one background thread, idle while both sources are off.
pub struct Spots {
    shared: Arc<Shared>,
}

impl Spots {
    pub fn start(on_change: impl Fn() + Send + Sync + 'static) -> Self {
        let on_change = Arc::new(on_change);
        let shared = Arc::new(Shared {
            cfg: Mutex::new(Config::default()),
            wspr: Mutex::new(SourceState::default()),
            rbn: Mutex::new(SourceState::default()),
            psk: Mutex::new(SourceState::default()),
            generation: AtomicU64::new(0),
        });
        let (s, f) = (Arc::clone(&shared), Arc::clone(&on_change));
        let _ = std::thread::Builder::new()
            .name("spots".into())
            .spawn(move || worker(s, move || f()));
        let s = Arc::clone(&shared);
        let _ = std::thread::Builder::new()
            .name("spots-psk".into())
            .spawn(move || psk_worker(s, move || on_change()));
        Self { shared }
    }

    pub fn set_config(&self, cfg: &Config) {
        let mut held = self.shared.cfg.lock().unwrap();
        if *held != *cfg {
            *held = cfg.clone();
        }
    }

    /// Changes whenever the spots held change.
    pub fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Relaxed)
    }

    /// (spots held, paths the source has, seconds since the last answer, error).
    pub fn status(&self, source: Source) -> (usize, Option<u64>, Option<u64>, Option<String>) {
        let st = match source {
            Source::Wspr => self.shared.wspr.lock().unwrap(),
            Source::Rbn => self.shared.rbn.lock().unwrap(),
            Source::Psk => self.shared.psk.lock().unwrap(),
        };
        (
            st.spots.len(),
            st.total,
            st.updated.map(|t| t.elapsed().as_secs()),
            st.error.clone(),
        )
    }

    /// The paths to draw: those of the sources switched on, heard in the
    /// last `window_min` minutes; one per pair of stations and band.
    pub fn paths(&self, cfg: &Config, now: i64) -> Vec<Spot> {
        let mut cfg = cfg.clone();
        cfg.call = clean_call(&cfg.call);
        let cfg = &cfg;
        let wanted = |s: &&Spot| cfg.passes(s, now);
        let mut out: Vec<Spot> = Vec::new();
        if cfg.wspr {
            let st = self.shared.wspr.lock().unwrap();
            out.extend(st.spots.iter().filter(wanted).cloned());
        }
        if cfg.psk {
            let st = self.shared.psk.lock().unwrap();
            out.extend(st.spots.iter().filter(wanted).cloned());
        }
        if cfg.rbn {
            let st = self.shared.rbn.lock().unwrap();
            let mut seen: HashMap<(&str, &str, &'static str), usize> = HashMap::new();
            let first = out.len();
            for s in st.spots.iter().filter(wanted) {
                let band = band_of(s.khz).map_or("", |b| b.0);
                match seen.get(&(s.tx.as_str(), s.rx.as_str(), band)) {
                    Some(&k) => {
                        let o = &mut out[first + k];
                        o.count += 1;
                        if s.t >= o.t {
                            o.t = s.t;
                            o.khz = s.khz;
                        }
                        o.snr = o.snr.max(s.snr);
                    }
                    None => {
                        seen.insert((s.tx.as_str(), s.rx.as_str(), band), out.len() - first);
                        out.push(s.clone());
                    }
                }
            }
        }
        out
    }
}

/// Whether a station's callsign is the one asked for, also when it carries
/// a prefix or suffix (K1ABC/P, EA8/K1ABC, K1ABC-1).
pub fn is_call(station: &str, call: &str) -> bool {
    station
        .split(['/', '-'])
        .any(|part| part.eq_ignore_ascii_case(call))
        || station.eq_ignore_ascii_case(call)
}

/// Amateur band of a frequency, with the colour its paths are drawn in.
pub fn band_of(khz: f64) -> Option<(&'static str, Color32)> {
    BANDS
        .iter()
        .find(|b| khz >= b.0 && khz <= b.1)
        .map(|b| (b.2, Color32::from_rgb(b.3[0], b.3[1], b.3[2])))
}

/// (from kHz, to kHz, name, colour)
pub const BANDS: [(f64, f64, &str, [u8; 3]); 13] = [
    (130.0, 140.0, "2200 m", [150, 150, 150]),
    (470.0, 480.0, "630 m", [190, 190, 190]),
    (1800.0, 2000.0, "160 m", [140, 200, 80]),
    (3500.0, 4000.0, "80 m", [229, 80, 230]),
    (5250.0, 5450.0, "60 m", [120, 140, 255]),
    (7000.0, 7300.0, "40 m", [90, 160, 255]),
    (10100.0, 10150.0, "30 m", [98, 217, 98]),
    (14000.0, 14350.0, "20 m", [242, 196, 12]),
    (18068.0, 18168.0, "17 m", [242, 242, 97]),
    (21000.0, 21450.0, "15 m", [204, 161, 102]),
    (24890.0, 24990.0, "12 m", [255, 110, 110]),
    (28000.0, 29700.0, "10 m", [255, 105, 180]),
    (50000.0, 54000.0, "6 m", [255, 60, 60]),
];

const OTHER_BAND: Color32 = Color32::from_rgb(170, 170, 170);

fn color_of(khz: f64) -> Color32 {
    band_of(khz).map_or(OTHER_BAND, |b| b.1)
}

/// Draw every path as a great-circle line in its band's colour, with a dot
/// at the station heard and a ring at the one that heard it.
///
/// `bold` is the path under the pointer: it is drawn again on top, thick
/// and opaque.
pub fn draw(painter: &Painter, view: &MapView, spots: &[Spot], bold: Option<usize>) {
    // Fewer paths can afford stronger lines.
    let alpha = match spots.len() {
        0..=150 => 200,
        151..=600 => 130,
        _ => 80,
    };
    for s in spots {
        let c = color_of(s.khz);
        let line = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha);
        layers::draw_path(painter, view, &[s.tx_pos, s.rx_pos], Stroke::new(1.0, line), 4.0);
    }
    for s in spots {
        let c = color_of(s.khz);
        if let Some(p) = view.to_screen(s.tx_pos) {
            painter.circle_filled(p, 2.5, c);
        }
        if let Some(p) = view.to_screen(s.rx_pos) {
            painter.circle_stroke(p, 3.5, Stroke::new(1.0, c));
        }
    }
    if let Some(s) = bold.and_then(|k| spots.get(k)) {
        let c = color_of(s.khz);
        let path = [s.tx_pos, s.rx_pos];
        // A dark edge keeps it readable over the other lines.
        layers::draw_path(painter, view, &path, Stroke::new(6.5, Color32::from_black_alpha(200)), 2.0);
        layers::draw_path(painter, view, &path, Stroke::new(4.0, c), 2.0);
        if let Some(p) = view.to_screen(s.tx_pos) {
            painter.circle_filled(p, 6.0, Color32::from_black_alpha(200));
            painter.circle_filled(p, 4.5, c);
        }
        if let Some(p) = view.to_screen(s.rx_pos) {
            painter.circle_stroke(p, 6.0, Stroke::new(4.5, Color32::from_black_alpha(200)));
            painter.circle_stroke(p, 6.0, Stroke::new(2.5, c));
        }
    }
}

/// One path in words.
pub fn path_line(s: &Spot, now: i64) -> String {
    let band = band_of(s.khz).map_or("", |b| b.0);
    let km = crate::geo::angular_distance(s.tx_pos, s.rx_pos) * crate::geo::EARTH_RADIUS_KM;
    let age = (now - s.t).max(0);
    let age = if age < 90 {
        format!("{age} s ago")
    } else {
        format!("{} min ago", (age + 30) / 60)
    };
    format!(
        "{} {} heard by {}, {:.1} kHz {band}, {:+.0} dB, {km:.0} km, {age}{}",
        s.source.name(),
        s.tx,
        s.rx,
        s.khz,
        s.snr,
        match (s.count > 1, s.power_w()) {
            (true, Some(p)) => format!(" ({} reports, {})", s.count, power_text(p)),
            (true, None) => format!(" ({} reports)", s.count),
            (false, Some(p)) => format!(" ({})", power_text(p)),
            (false, None) => String::new(),
        },
    )
}

fn power_text(w: f64) -> String {
    if w < 1.0 {
        format!("{:.0} mW", w * 1000.0)
    } else {
        format!("{w:.0} W")
    }
}

fn unit(p: LatLon) -> [f64; 3] {
    let (la, lo) = (p.lat.to_radians(), p.lon.to_radians());
    [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()]
}

/// Angle, radians, from `p` to the great-circle arc from `a` to `b` (the
/// short way round).
pub fn arc_distance(p: LatLon, a: LatLon, b: LatLon) -> f64 {
    let (pv, av, bv) = (unit(p), unit(a), unit(b));
    let cross = |x: [f64; 3], y: [f64; 3]| {
        [
            x[1] * y[2] - x[2] * y[1],
            x[2] * y[0] - x[0] * y[2],
            x[0] * y[1] - x[1] * y[0],
        ]
    };
    let dot = |x: [f64; 3], y: [f64; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let n = cross(av, bv);
    let len = dot(n, n).sqrt();
    let ends = crate::geo::angular_distance(p, a).min(crate::geo::angular_distance(p, b));
    if len < 1e-9 {
        return ends;
    }
    // Beside the arc, between its ends: the distance to the great circle.
    if dot(cross(av, pv), n) >= 0.0 && dot(cross(pv, bv), n) >= 0.0 {
        (dot(pv, n) / len).clamp(-1.0, 1.0).asin().abs()
    } else {
        ends
    }
}

/// The path whose line passes nearest the pointer, within a few pixels.
pub fn pick_path(view: &MapView, spots: &[Spot], pos: Pos2) -> Option<usize> {
    let p = view.unproject(pos)?;
    // What a few pixels are on the ground here.
    let reach = [egui::vec2(6.0, 0.0), egui::vec2(0.0, 6.0)]
        .into_iter()
        .filter_map(|d| view.unproject(pos + d))
        .map(|q| crate::geo::angular_distance(p, q))
        .fold(0.0, f64::max);
    if reach <= 0.0 {
        return None;
    }
    spots
        .iter()
        .enumerate()
        .map(|(k, s)| (arc_distance(p, s.tx_pos, s.rx_pos), k))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

/// What to say about the station under the pointer: its callsign, then the
/// paths that end there.
pub fn hover_lines(view: &MapView, spots: &[Spot], pos: Pos2, now: i64) -> Option<Vec<String>> {
    let near = |p: LatLon| {
        view.to_screen(p)
            .map(|q| q.distance(pos))
            .filter(|d| *d <= 7.0)
    };
    // The nearest end of any path.
    let mut best: Option<(f32, &str)> = None;
    for s in spots {
        for (p, call) in [(s.tx_pos, &s.tx), (s.rx_pos, &s.rx)] {
            if let Some(d) = near(p) {
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, call.as_str()));
                }
            }
        }
    }
    let Some((_, call)) = best else {
        // No station under the pointer: the line under it, then.
        let s = &spots[pick_path(view, spots, pos)?];
        let mut lines = vec![format!("{} heard by {}", s.tx, s.rx), path_line(s, now)];
        // The menu is the azimuthal map's.
        if view.alt.is_none() {
            lines.push("Right-click to load the two into stations A and B.".to_owned());
        }
        return Some(lines);
    };
    let mut mine: Vec<&Spot> = spots
        .iter()
        .filter(|s| s.tx == call || s.rx == call)
        .collect();
    mine.sort_by_key(|s| std::cmp::Reverse(s.t));
    let mut lines = vec![format!(
        "{call}: {} path{} in the window",
        mine.len(),
        if mine.len() == 1 { "" } else { "s" }
    )];
    const SHOWN: usize = 12;
    for s in mine.iter().take(SHOWN) {
        lines.push(path_line(s, now));
    }
    if mine.len() > SHOWN {
        lines.push(format!("and {} more", mine.len() - SHOWN));
    }
    Some(lines)
}

// ---------------------------------------------------------------- fetching

fn worker(shared: Arc<Shared>, on_change: impl Fn()) {
    let bump = || {
        shared.generation.fetch_add(1, Ordering::Relaxed);
        on_change();
    };
    // What the spots held were fetched for, and when.
    let mut wspr_for: Option<u32> = None;
    let mut wspr_at = Instant::now();
    let mut rbn_on = false;
    let mut rbn_at = Instant::now();
    let mut rbn = Rbn::default();
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let cfg = shared.cfg.lock().unwrap().clone();

        if cfg.wspr {
            let key = cfg.window_min;
            if wspr_for != Some(key) || wspr_at.elapsed() >= WSPR_EVERY {
                let got = crate::priority::run("WSPR spots", || fetch_wspr(cfg.window_min));
                // The settings may have moved on while this was fetched.
                let mut st = shared.wspr.lock().unwrap();
                match got {
                    Ok((spots, total)) => {
                        st.spots = spots;
                        st.total = total;
                        st.error = None;
                    }
                    Err(e) => {
                        log::warn!("WSPR spots: {e}");
                        if wspr_for != Some(key) {
                            st.spots.clear();
                            st.total = None;
                        }
                        st.error = Some(e);
                    }
                }
                st.updated = Some(Instant::now());
                drop(st);
                wspr_for = Some(key);
                wspr_at = Instant::now();
                bump();
            }
        } else if wspr_for.take().is_some() {
            *shared.wspr.lock().unwrap() = SourceState::default();
            bump();
        }

        if cfg.rbn {
            if !rbn_on || rbn_at.elapsed() >= RBN_EVERY {
                let got = crate::priority::run("Reverse Beacon Network spots", || rbn.poll());
                let now = chrono::Utc::now().timestamp();
                let mut st = shared.rbn.lock().unwrap();
                match got {
                    Ok(new) => {
                        for s in new {
                            if !st.spots.iter().rev().take(400).any(|o| o.id == s.id) {
                                st.spots.push(s);
                            }
                        }
                        st.error = None;
                    }
                    Err(e) => {
                        log::warn!("RBN spots: {e}");
                        st.error = Some(e);
                    }
                }
                // Nothing older than the longest window is of use.
                st.spots.retain(|s| s.t >= now - LONGEST_S);
                let over = st.spots.len().saturating_sub(RBN_HELD);
                st.spots.drain(..over);
                st.updated = Some(Instant::now());
                drop(st);
                rbn_on = true;
                rbn_at = Instant::now();
                bump();
            }
        } else if std::mem::take(&mut rbn_on) {
            rbn = Rbn::default();
            *shared.rbn.lock().unwrap() = SourceState::default();
            bump();
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(45)))
        .user_agent(concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION")))
        // RBN answers a stale page version with an error status and a body
        // that says which version to ask for.
        .http_status_as_error(false)
        .build()
        .into()
}

fn get(agent: &ureq::Agent, url: &str) -> Result<(u16, String), String> {
    let host = url.split('/').nth(2).unwrap_or(url);
    let mut resp = agent.get(url).call().map_err(|e| format!("{host}: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(128 << 20)
        .read_to_string()
        .map_err(|e| format!("{host}: {e}"))?;
    Ok((status, text))
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The WSPR query: one row per pair of stations and band heard in the
/// window, all of them.
pub fn wspr_query(window_min: u32) -> String {
    let cond = format!("time > subtractMinutes(now(), {})", window_min.clamp(1, 15));
    // Keep coordinates, frequency and power from the same latest report
    // even when two reports share a timestamp. SNR still spans the window.
    format!(
        "WITH argMax(tuple(tx_lat, tx_lon, rx_lat, rx_lon, frequency, power), time) AS latest \
         SELECT toUnixTimestamp(max(time)), tx_sign, latest.1, latest.2, rx_sign, \
         latest.3, latest.4, latest.5, max(snr), count(), latest.6 FROM wspr.rx \
         WHERE {cond} GROUP BY tx_sign, rx_sign, band FORMAT TSV"
    )
}

pub fn parse_wspr(tsv: &str) -> Vec<Spot> {
    tsv.lines()
        .enumerate()
        .filter_map(|(k, line)| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 10 {
                return None;
            }
            let num = |i: usize| f[i].trim().parse::<f64>().ok();
            let pos = |i: usize| {
                let (lat, lon) = (num(i)?, num(i + 1)?);
                (lat.abs() <= 90.0 && lon.abs() <= 180.0).then(|| LatLon::new(lat, lon))
            };
            Some(Spot {
                id: k as u64,
                t: num(0)? as i64,
                source: Source::Wspr,
                tx: f[1].to_owned(),
                rx: f[4].to_owned(),
                tx_pos: pos(2)?,
                rx_pos: pos(5)?,
                khz: num(7)? / 1000.0,
                snr: num(8)? as f32,
                count: num(9)? as u32,
                power_dbm: f.get(10).and_then(|v| v.trim().parse::<f32>().ok()),
            })
        })
        .collect()
}

pub(crate) fn verify_wspr_rows(q: &str) -> Result<String, String> {
    let client = crate::priority::verify_http(agent())?;
    wspr_rows(&client, q)
}

fn wspr_rows(client: &ureq::Agent, q: &str) -> Result<String, String> {
    let (status, text) = get(client, &format!("https://db1.wspr.live/?query={}", percent_encode(q)))?;
    if status != 200 {
        return Err(format!(
            "wspr.live: status {status}: {}",
            text.lines().next().unwrap_or("").chars().take(120).collect::<String>()
        ));
    }
    Ok(text)
}

fn fetch_wspr(window_min: u32) -> Result<(Vec<Spot>, Option<u64>), String> {
    let rows = wspr_query(window_min);
    let client = crate::priority::http(agent())?;
    let spots = parse_wspr(&wspr_rows(&client, &rows)?);
    let total = Some(spots.len() as u64);
    Ok((spots, total))
}

/// The RBN website's spot feed, polled for what is new since the last
/// answer.
#[derive(Default)]
struct Rbn {
    /// The page version the server wants named in each request.
    version: String,
    /// Highest spot id seen.
    last: u64,
}

impl Rbn {
    fn poll(&mut self) -> Result<Vec<Spot>, String> {
        for _ in 0..2 {
            let url = format!(
                "https://www.reversebeacon.net/spots.php?h={}&ma=900&s={}&r={RBN_ROWS}",
                self.version, self.last
            );
            let client = crate::priority::http(agent())?;
            let (status, text) = get(&client, &url)?;
            let v: Value = serde_json::from_str(&text)
                .map_err(|e| format!("reversebeacon.net: status {status}, not JSON: {e}"))?;
            let version = v.get("ver_h").and_then(Value::as_str).unwrap_or("");
            if v.get("error").is_some() {
                if !version.is_empty() && version != self.version {
                    self.version = version.to_owned();
                    continue;
                }
                return Err(format!("reversebeacon.net: error {}", v["error"]));
            }
            let (spots, last) = parse_rbn(&v);
            self.last = self.last.max(last);
            return Ok(spots);
        }
        Err("reversebeacon.net: page version not accepted".to_owned())
    }
}

/// Spots of an RBN answer (oldest first) and the highest spot id in it.
pub fn parse_rbn(v: &Value) -> (Vec<Spot>, u64) {
    let num = |x: &Value| x.as_f64().or_else(|| x.as_str()?.trim().parse().ok());
    let place = |call: &str| {
        let info = v.get("call_info")?.get(call)?;
        let (lat, lon) = (num(info.get(6)?)?, num(info.get(7)?)?);
        (lat.abs() <= 90.0 && lon.abs() <= 180.0 && (lat != 0.0 || lon != 0.0))
            .then(|| LatLon::new(lat, lon))
    };
    let mut last = 0;
    let mut spots = Vec::new();
    if let Some(map) = v.get("spots").and_then(Value::as_object) {
        for (id, s) in map {
            let Ok(id) = id.parse::<u64>() else { continue };
            last = last.max(id);
            // de, freq, dx, db, wpm, time, diff, band, type, mode, epoch
            let spot = (|| {
                let (de, dx) = (s.get(0)?.as_str()?, s.get(2)?.as_str()?);
                Some(Spot {
                    id,
                    t: num(s.get(10)?)? as i64,
                    source: Source::Rbn,
                    tx: dx.to_owned(),
                    rx: de.to_owned(),
                    tx_pos: place(dx)?,
                    rx_pos: place(de)?,
                    khz: num(s.get(1)?)?,
                    snr: num(s.get(3)?)? as f32,
                    count: 1,
                    power_dbm: None,
                })
            })();
            spots.extend(spot);
        }
    }
    spots.sort_by_key(|s| s.id);
    (spots, last)
}

// ------------------------------------------------------- PSK Reporter

const PSK_HOST: &str = "mqtt.pskreporter.info:1883";
/// Every complete spot of the feed.
const PSK_TOPIC: &str = "pskr/filter/v2/#";

/// One spot of the PSK Reporter MQTT feed.
pub fn parse_psk(payload: &[u8], now: i64) -> Option<Spot> {
    let v: Value = serde_json::from_slice(payload).ok()?;
    let text = |k: &str| v.get(k).and_then(Value::as_str);
    let place = |k: &str| {
        let loc = text(k)?;
        // Locators come with up to ten characters; six place a station.
        let n = loc.len().min(6) & !1;
        crate::geo::maidenhead::decode(loc.get(..n)?)
    };
    // When the transmission started where that is known, else when the
    // receiver reported; a receiver's clock may run ahead.
    let t = v
        .get("t_tx")
        .and_then(Value::as_i64)
        .or_else(|| v.get("t")?.as_i64())?
        .min(now);
    Some(Spot {
        id: v.get("sq").and_then(Value::as_u64).unwrap_or(0),
        t,
        source: Source::Psk,
        tx: text("sc")?.to_owned(),
        rx: text("rc")?.to_owned(),
        tx_pos: place("sl")?,
        rx_pos: place("rl")?,
        khz: v.get("f")?.as_f64()? / 1000.0,
        snr: v.get("rp").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        count: 1,
        power_dbm: None,
    })
}

/// The MQTT feed, held open while PSK Reporter is switched on. Everything
/// is taken; one path is kept per pair of stations and band, and paths
/// older than the window chosen are thrown away.
fn psk_worker(shared: Arc<Shared>, on_change: impl Fn()) {
    let wanted = || {
        if crate::priority::active() { return None; }
        let c = shared.cfg.lock().unwrap();
        c.psk.then_some(c.window_min as i64 * 60)
    };
    let mut wait = Duration::from_secs(5);
    loop {
        if wanted().is_none() {
            std::thread::sleep(Duration::from_millis(400));
            continue;
        }
        let started = Instant::now();
        let result = crate::priority::run("PSK Reporter stream", || {
            psk_session(&shared, &wanted, &on_change)
        });
        if wanted().is_none() {
            // Switched off: nothing is kept.
            *shared.psk.lock().unwrap() = SourceState::default();
            shared.generation.fetch_add(1, Ordering::Relaxed);
            on_change();
            wait = Duration::from_secs(5);
            continue;
        }
        if let Err(e) = result {
            log::warn!("PSK Reporter: {e}");
            let mut st = shared.psk.lock().unwrap();
            st.error = Some(e);
            st.updated = Some(Instant::now());
        }
        on_change();
        // Reconnect gently, as the service asks: longer each time, up to
        // two minutes; a connection that held starts over.
        if started.elapsed() > Duration::from_secs(120) {
            wait = Duration::from_secs(5);
        }
        let until = Instant::now() + wait;
        while Instant::now() < until && wanted().is_some() {
            std::thread::sleep(Duration::from_millis(400));
        }
        wait = (wait * 2).min(Duration::from_secs(120));
    }
}

fn mqtt_string(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u16).to_be_bytes());
    out.extend(s.as_bytes());
}

/// An MQTT packet: its first byte and its body, the length between them.
fn mqtt_packet(first: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![first];
    let mut n = body.len();
    loop {
        let b = (n % 128) as u8;
        n /= 128;
        out.push(if n > 0 { b | 0x80 } else { b });
        if n == 0 {
            break;
        }
    }
    out.extend(body);
    out
}

/// Topic and payload of a PUBLISH packet's body.
pub fn mqtt_publish(first: u8, body: &[u8]) -> Option<(&[u8], &[u8])> {
    let n = u16::from_be_bytes([*body.first()?, *body.get(1)?]) as usize;
    let topic = body.get(2..2 + n)?;
    // A packet id follows the topic above QoS 0.
    let skip = if first & 0x06 != 0 { 2 } else { 0 };
    Some((topic, body.get(2 + n + skip..)?))
}

fn psk_session(
    shared: &Shared,
    wanted: &impl Fn() -> Option<i64>,
    on_change: &impl Fn(),
) -> Result<(), String> {
    use std::io::{BufRead, Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    if wanted().is_none() {
        return Ok(());
    }
    let err = |what: &str, e: std::io::Error| format!("mqtt.pskreporter.info: {what}: {e}");
    let addr = PSK_HOST
        .to_socket_addrs()
        .map_err(|e| err("lookup", e))?
        .next()
        .ok_or("mqtt.pskreporter.info: no address")?;
    if wanted().is_none() {
        return Ok(());
    }
    let stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(20)).map_err(|e| err("connect", e))?;
    let stream = crate::priority::stream(stream)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| err("socket", e))?;
    let mut out = &*stream;
    let mut input = std::io::BufReader::with_capacity(1 << 16, &*stream);

    // The program's name and something random, as the service asks; nothing
    // about the user.
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
        ^ (std::process::id() as u64) << 32;
    let mut body = Vec::new();
    mqtt_string(&mut body, "MQTT");
    body.extend([4, 0x02, 0, 60]); // 3.1.1, clean session, keep-alive 60 s
    let client_id = format!("{}-{:08x}", crate::identity::NAME, nonce as u32);
    mqtt_string(&mut body, &client_id);
    out.write_all(&mqtt_packet(0x10, &body)).map_err(|e| err("connect", e))?;
    let mut body = vec![0, 1];
    mqtt_string(&mut body, PSK_TOPIC);
    body.push(0);
    out.write_all(&mqtt_packet(0x82, &body)).map_err(|e| err("subscribe", e))?;

    let mut paths: HashMap<(String, String, &'static str), Spot> = HashMap::new();
    let mut pinged = Instant::now();
    let mut published = Instant::now();
    let mut heard = Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let Some(window) = wanted() else {
            return Ok(());
        };
        if pinged.elapsed() >= Duration::from_secs(30) {
            out.write_all(&[0xC0, 0]).map_err(|e| err("ping", e))?;
            pinged = Instant::now();
        }
        if published.elapsed() >= Duration::from_secs(5) {
            let now = chrono::Utc::now().timestamp();
            paths.retain(|_, s| s.t >= now - window);
            let mut st = shared.psk.lock().unwrap();
            st.spots = paths.values().cloned().collect();
            st.total = Some(st.spots.len() as u64);
            st.updated = Some(Instant::now());
            st.error = None;
            drop(st);
            shared.generation.fetch_add(1, Ordering::Relaxed);
            on_change();
            published = Instant::now();
        }
        // Wait for a packet to begin; only there is a time-out harmless.
        match input.fill_buf() {
            Ok([]) => return Err("mqtt.pskreporter.info: connection closed".into()),
            Ok(_) => heard = Instant::now(),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if heard.elapsed() > Duration::from_secs(100) {
                    return Err("mqtt.pskreporter.info: went silent".into());
                }
                continue;
            }
            Err(e) => return Err(err("read", e)),
        }
        let mut first = [0u8; 1];
        input.read_exact(&mut first).map_err(|e| err("read", e))?;
        let mut len = 0usize;
        for shift in 0..4 {
            let mut b = [0u8; 1];
            input.read_exact(&mut b).map_err(|e| err("read", e))?;
            len |= ((b[0] & 0x7F) as usize) << (7 * shift);
            if b[0] & 0x80 == 0 {
                break;
            }
        }
        if len > 1 << 20 {
            return Err("mqtt.pskreporter.info: oversized packet".into());
        }
        buf.resize(len, 0);
        input.read_exact(&mut buf).map_err(|e| err("read", e))?;
        match first[0] >> 4 {
            // CONNACK: the second byte is the verdict.
            2 if buf.get(1) != Some(&0) => {
                return Err(format!(
                    "mqtt.pskreporter.info: connection refused (code {})",
                    buf.get(1).copied().unwrap_or(255)
                ));
            }
            3 => {
                let now = chrono::Utc::now().timestamp();
                let spot = mqtt_publish(first[0], &buf).and_then(|(_, p)| parse_psk(p, now));
                if let Some(s) = spot.filter(|s| s.t >= now - window) {
                    let band = band_of(s.khz).map_or("", |b| b.0);
                    match paths.get_mut(&(s.tx.clone(), s.rx.clone(), band)) {
                        Some(o) => {
                            let count = o.count + 1;
                            let snr = o.snr.max(s.snr);
                            if s.t >= o.t {
                                *o = s;
                            }
                            o.count = count;
                            o.snr = snr;
                        }
                        None => {
                            paths.insert((s.tx.clone(), s.rx.clone(), band), s);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_filtered_by_band_and_by_an_end_near_a_station() {
        let spot = |tx: (f64, f64), rx: (f64, f64), khz: f64| Spot {
            id: 0,
            t: 1000,
            source: Source::Psk,
            tx: "K1ABC".into(),
            rx: "G4XYZ".into(),
            tx_pos: LatLon::new(tx.0, tx.1),
            rx_pos: LatLon::new(rx.0, rx.1),
            khz,
            snr: 0.0,
            count: 1,
            power_dbm: None,
        };
        // Philadelphia to London on 20 m.
        let s = spot((40.0, -75.0), (51.5, 0.0), 14074.0);
        let mut c = Config {
            window_min: 5,
            station_a: Some(LatLon::new(41.0, -74.0)), // about 87 miles from the sender
            station_b: Some(LatLon::new(48.9, 2.3)),   // Paris, about 210 miles from the receiver
            ..Default::default()
        };
        assert!(c.passes(&s, 1000) && !c.passes(&s, 1000 + 301));
        c.band = Some("40 m");
        assert!(!c.passes(&s, 1000));
        c.band = Some("20 m");
        assert!(c.passes(&s, 1000));
        c.near = Near::A;
        c.near_miles = 100.0;
        assert!(c.passes(&s, 1000));
        c.near_end = End::Rx;
        assert!(!c.passes(&s, 1000));
        c.near = Near::B;
        assert!(!c.passes(&s, 1000));
        c.near_miles = 250.0;
        assert!(c.passes(&s, 1000));
        c.near_end = End::Tx;
        assert!(!c.passes(&s, 1000));
        c.near = Near::Either;
        assert!(c.passes(&s, 1000));
        // No station B: nothing is near it.
        c.near = Near::B;
        c.station_b = None;
        c.near_end = End::Either;
        assert!(!c.passes(&s, 1000));
    }

    #[test]
    fn the_distance_to_a_path_is_to_its_arc_not_the_whole_circle() {
        let (a, b) = (LatLon::new(0.0, 0.0), LatLon::new(0.0, 40.0));
        let deg = |p: (f64, f64)| arc_distance(LatLon::new(p.0, p.1), a, b).to_degrees();
        assert!((deg((3.0, 20.0)) - 3.0).abs() < 1e-6);
        assert!((deg((-2.0, 39.0)) - 2.0).abs() < 1e-6);
        // Past an end, the distance is to that end.
        assert!((deg((0.0, 50.0)) - 10.0).abs() < 1e-6);
        assert!((deg((0.0, -5.0)) - 5.0).abs() < 1e-6);
        // On the same great circle but the far side of the world.
        assert!(deg((0.0, 180.0)) > 100.0);
    }

    #[test]
    fn psk_reporter_spots_come_out_of_mqtt_packets() {
        let payload = br#"{"sq":75156832672,"f":14075528,"md":"FT8","rp":4,"t":1795388475,"t_tx":1795388470,"sc":"PP2CS","sl":"GH53nw76","rc":"N9EAT","rl":"EN41WT","sa":108,"ra":291,"b":"20m"}"#;
        let topic = "pskr/filter/v2/20m/FT8/PP2CS/N9EAT/GH53/EN41/108/291";
        let mut body = Vec::new();
        mqtt_string(&mut body, topic);
        body.extend(payload.iter());
        let packet = mqtt_packet(0x30, &body);
        // A body this long needs a two-byte length.
        assert!(body.len() > 127 && packet.len() == body.len() + 3);
        assert_eq!(
            (packet[1] & 0x7F) as usize | (packet[2] as usize) << 7,
            body.len()
        );
        let (t, p) = mqtt_publish(packet[0], &packet[3..]).unwrap();
        assert_eq!((t, p), (topic.as_bytes(), &payload[..]));
        let s = parse_psk(p, 1795388480).unwrap();
        assert_eq!((s.tx.as_str(), s.rx.as_str(), s.t), ("PP2CS", "N9EAT", 1795388470));
        assert!((s.khz - 14075.528).abs() < 1e-9 && s.snr == 4.0);
        assert!((s.frequency_mhz() - 14.075528).abs() < 1e-12);
        assert_eq!(s.power_w(), None);
        assert_eq!(band_of(s.khz).unwrap().0, "20 m");
        // EN41wt is in Illinois, GH53nw in Brazil.
        assert!((s.rx_pos.lat - 41.8).abs() < 0.2 && (s.rx_pos.lon + 90.1).abs() < 0.2);
        assert!(s.tx_pos.lat < -10.0 && s.tx_pos.lon < -40.0);
        // A clock running ahead does not put a spot in the future.
        assert_eq!(parse_psk(p, 1795388400).unwrap().t, 1795388400);
        assert!(parse_psk(b"{}", 0).is_none());
    }

    #[test]
    fn the_callsign_filter_is_local_and_never_in_a_request() {
        assert_eq!(clean_call(" k1abc/p "), "K1ABC/P");
        let q = wspr_query(15);
        assert!(q.contains("subtractMinutes(now(), 15)") && !q.contains("LIMIT"));
        assert!(q.contains("argMax(tuple(tx_lat, tx_lon, rx_lat, rx_lon, frequency, power), time)"));
        assert!(!q.contains("tx_sign =") && wspr_query(500).contains("now(), 15)"));
        assert!(is_call("K1ABC", "k1abc") && is_call("K1ABC/P", "K1ABC"));
        assert!(is_call("EA8/K1ABC", "K1ABC") && is_call("K1ABC-1", "K1ABC"));
        assert!(!is_call("K1ABCD", "K1ABC") && !is_call("W1AW", "K1ABC"));
    }

    #[test]
    fn wspr_rows_become_paths() {
        let tsv = "1797641760\tIW3RMR\t46.021\t13.292\tDK7FC/RX\t49.438\t8.708\t14097100\t-26\t3\n\
                   bad line\n";
        let spots = parse_wspr(tsv);
        assert_eq!(spots.len(), 1);
        let s = &spots[0];
        assert_eq!((s.tx.as_str(), s.rx.as_str()), ("IW3RMR", "DK7FC/RX"));
        assert_eq!((s.t, s.count), (1797641760, 3));
        assert!((s.khz - 14097.1).abs() < 1e-6 && s.snr == -26.0);
        assert_eq!(s.power_w(), None);
        assert_eq!(band_of(s.khz).unwrap().0, "20 m");
        assert!((s.rx_pos.lon - 8.708).abs() < 1e-9);
    }

    #[test]
    fn wspr_power_agrees_across_the_link_label_and_filters() {
        let row = "1797641760\tA\t46\t13\tB\t49\t8\t14097019\t-26\t3\t23";
        let mut s = parse_wspr(row).pop().unwrap();
        assert!((s.frequency_mhz() - 14.097019).abs() < 1e-12);
        assert!((s.power_w().unwrap() - 0.1995262315).abs() < 1e-9);
        assert!(path_line(&s, s.t).contains("200 mW"));
        let mut c = Config {
            max_power_w: Some(0.2),
            ..Config::default()
        };
        assert!(c.passes(&s, s.t));
        c.max_power_w = Some(0.1);
        assert!(!c.passes(&s, s.t));

        s.power_dbm = Some(0.0);
        assert!((s.power_w().unwrap() - 0.001).abs() < 1e-12);
        for dbm in [
            None,
            Some(f32::NAN),
            Some(f32::NEG_INFINITY),
            Some(f32::MAX),
        ] {
            s.power_dbm = dbm;
            assert_eq!(s.power_w(), None);
            assert!(!c.passes(&s, s.t));
        }
    }

    #[test]
    fn rbn_answers_become_spots_with_the_stations_placed() {
        let v: Value = serde_json::from_str(
            r#"{"spots":{"12":["CT1EYQ","3589.40","OL7K",10,45,"0105z 19 Dec",1,7,1,11,1797642353],
                         "11":["CT1EYQ","7004.0","NOWHERE",13,19,"0105z 19 Dec",1,12,1,1,1797642350]},
                "call_info":{"OL7K":["OK","Czech Republic","EU","cz","28","15","50.3125","14.5417","JO70GH","qrz"],
                             "CT1EYQ":["CT","Portugal","EU","pt","37","14","38.7","-9.1","IM58","qrz"]},
                "ver_h":"abc"}"#,
        )
        .unwrap();
        let (spots, last) = parse_rbn(&v);
        // The spot of a station with no known place is left out.
        assert_eq!((spots.len(), last), (1, 12));
        let s = &spots[0];
        assert_eq!((s.tx.as_str(), s.rx.as_str()), ("OL7K", "CT1EYQ"));
        assert!((s.khz - 3589.4).abs() < 1e-9 && s.snr == 10.0 && s.t == 1797642353);
        assert!((s.frequency_mhz() - 3.5894).abs() < 1e-12);
        assert_eq!(s.power_w(), None);
        assert!((s.tx_pos.lat - 50.3125).abs() < 1e-9 && (s.rx_pos.lon + 9.1).abs() < 1e-9);
    }
}
