//! Automatic WAM-IPE ionosphere download.
//!
//! NOAA's Whole Atmosphere Model – Ionosphere Plasmasphere Electrodynamics
//! forecast system runs at NCEP four times a day. Its `ipe05` files hold total
//! electron content, NmF2 and hmF2 on a 2°×4° grid every five minutes (classic
//! NetCDF, about 100 KB each) and are published on NOMADS under `wfs/prod/`:
//! `wrs.YYYYMMDD/HH/` is the real-time run (initialised three hours after the
//! cycle time, eight hours of output) and `wfs.YYYYMMDD/HH/` the forecast run
//! (from three hours before the cycle time to 48 hours after). NASA CCMC's iSWA
//! data tree mirrors hourly WRS files an hour to half a day behind and is the
//! fallback.
//!
//! Each refresh lists the newest cycles, picks the file nearest to now and one
//! file per hour of the current UTC day (the later initialisation wins), then
//! downloads only the files not yet cached and decodes them with the pure-Rust
//! NetCDF reader. The same worker reads the matching ipe10 nowcast once,
//! then publishes the full density and the maps derived from it together.
//! Hourly propagation tables only require the lower part of each profile.

use crate::ncload::{self, IonoFile};
use crate::netcdf3::{self, NetCdf3};
use crate::realtime::{self, LatLonGrid};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Timelike, Utc};
use std::collections::HashMap;
use std::sync::Arc;

mod density;
pub use density::Density;

/// NCEP production directory with the `wrs.*` and `wfs.*` day folders.
pub const NOMADS_PROD: &str = "https://nomads.ncep.noaa.gov/pub/data/nccf/com/wfs/prod/";
/// CCMC mirror of hourly real-time-run files, `YYYY/MM/wrs.tHHz.ipe05.*.nc`
/// (an hour to half a day behind NOMADS).
pub const ISWA_IPE05: &str =
    "https://iswa.gsfc.nasa.gov/iswa_data_tree/model/ionosphere/WAM-IPE/ipe05_nc/";

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Run {
    /// Forecast run: starts three hours before the cycle time, 48 hours long.
    Wfs,
    /// Real-time run: starts three hours after the cycle time, eight hours long.
    Wrs,
}

impl Run {
    pub fn name(self) -> &'static str {
        match self {
            Run::Wfs => "wfs",
            Run::Wrs => "wrs",
        }
    }

    /// Offset from the cycle time to the run's first output.
    fn lead(self) -> Duration {
        match self {
            Run::Wfs => Duration::hours(-3),
            Run::Wrs => Duration::hours(3),
        }
    }

    /// Length of the run's output.
    fn span(self) -> Duration {
        match self {
            Run::Wfs => Duration::hours(51),
            Run::Wrs => Duration::hours(8),
        }
    }

    /// Offset from the cycle time to the run's initialisation: the forecast
    /// run is initialised at its cycle time (its first three hours are a
    /// hindcast), the real-time run three hours after.
    fn init_lead(self) -> Duration {
        match self {
            Run::Wfs => Duration::zero(),
            Run::Wrs => Duration::hours(3),
        }
    }
}

/// One `ipe05` file on the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub url: String,
    pub run: Run,
    /// Cycle time (the `tHHz` of the file name on its day).
    pub cycle: DateTime<Utc>,
    /// Forecast valid time from the file name.
    pub valid: DateTime<Utc>,
}

impl Candidate {
    /// When the run that produced this file was initialised.
    pub fn init(&self) -> DateTime<Utc> {
        self.cycle + self.run.init_lead()
    }

    /// Short label such as `wrs 12z`.
    pub fn label(&self) -> String {
        format!("{} {:02}z", self.run.name(), self.cycle.hour())
    }
}

/// The files chosen for one refresh.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Selection {
    pub now: Candidate,
    /// One file per hour of the current UTC day, ascending, where available.
    pub hours: Vec<Candidate>,
}

/// Decoded WAM-IPE output for the app.
#[derive(Clone)]
pub struct WamIpe {
    /// The file nearest to the time of the refresh.
    pub now: Arc<IonoFile>,
    /// Nominal run cycle from the dated product directory and tHHz filename.
    /// A WRS file's internal init_date can be three hours later.
    pub now_cycle: DateTime<Utc>,
    pub now_label: String,
    /// Hourly grids for the current UTC day, ascending valid time.
    pub hours: Vec<Arc<IonoFile>>,
    pub source: &'static str,
    pub notes: Vec<String>,
    /// The matched ipe10 data. The iSWA fallback only has ipe05 maps.
    pub profiles: Option<Arc<WamProfiles>>,
}

/// Owned by the single WAM-IPE polling worker. Consumers only see immutable
/// snapshots, never a download handle or a lock held across network I/O.
#[derive(Default)]
pub struct Cache {
    maps: HashMap<String, Arc<IonoFile>>,
    layout: Option<Layout>,
    profiles: HashMap<String, CachedProfile>,
}

/// Relative entries of an Apache/NGINX index page.
pub fn hrefs(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("href=\"") {
        rest = &rest[i + 6..];
        let Some(j) = rest.find('"') else { break };
        let h = &rest[..j];
        rest = &rest[j + 1..];
        if h.is_empty()
            || h.starts_with('/')
            || h.starts_with('?')
            || h.starts_with('#')
            || h.starts_with("http")
        {
            continue;
        }
        out.push(h.to_owned());
    }
    out
}

/// `YYYYMMDD_HHMMSS` → time.
pub fn parse_stamp(s: &str) -> Option<DateTime<Utc>> {
    let (d, t) = s.split_once('_')?;
    if d.len() != 8 || t.len() != 6 || !d.bytes().chain(t.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let date = NaiveDate::from_ymd_opt(
        d[..4].parse().ok()?,
        d[4..6].parse().ok()?,
        d[6..].parse().ok()?,
    )?;
    let dt = date.and_hms_opt(
        t[..2].parse().ok()?,
        t[2..4].parse().ok()?,
        t[4..].parse().ok()?,
    )?;
    Some(dt.and_utc())
}

/// `wrs.20261214/` → (run, day).
fn parse_day_dir(name: &str) -> Option<(Run, NaiveDate)> {
    let name = name.strip_suffix('/')?;
    let (run, d) = name.split_once('.')?;
    let run = match run {
        "wrs" => Run::Wrs,
        "wfs" => Run::Wfs,
        _ => return None,
    };
    if d.len() != 8 {
        return None;
    }
    Some((
        run,
        NaiveDate::from_ymd_opt(
            d[..4].parse().ok()?,
            d[4..6].parse().ok()?,
            d[6..].parse().ok()?,
        )?,
    ))
}

/// `12/` → 12.
fn parse_cycle_dir(name: &str) -> Option<u32> {
    let h = name.strip_suffix('/')?;
    (h.len() == 2)
        .then(|| h.parse().ok())
        .flatten()
        .filter(|h| *h < 24)
}

/// `wrs.t12z.ipe05.20261214_151500.nc` → (run, cycle hour, valid time).
pub fn parse_file(name: &str) -> Option<(Run, u32, DateTime<Utc>)> {
    let parts: Vec<&str> = name.split('.').collect();
    if parts.len() != 5 || parts[2] != "ipe05" || parts[4] != "nc" {
        return None;
    }
    let run = match parts[0] {
        "wrs" => Run::Wrs,
        "wfs" => Run::Wfs,
        _ => return None,
    };
    let cyc: u32 = parts[1]
        .strip_prefix('t')?
        .strip_suffix('z')?
        .parse()
        .ok()?;
    if cyc >= 24 {
        return None;
    }
    Some((run, cyc, parse_stamp(parts[3])?))
}

/// The cycle a file belongs to when only its name is known: the latest cycle
/// time with that hour whose first output precedes the valid time (unambiguous
/// for the eight-hour real-time run).
pub fn deduce_cycle(run: Run, cycle_hour: u32, valid: DateTime<Utc>) -> DateTime<Utc> {
    let mut cycle = valid
        .date_naive()
        .and_hms_opt(cycle_hour, 0, 0)
        .expect("valid hour")
        .and_utc();
    while cycle + run.lead() >= valid {
        cycle -= Duration::days(1);
    }
    cycle
}

/// Choose the nowcast file and one file per hour of the current UTC day.
pub fn select(cands: &[Candidate], now: DateTime<Utc>) -> Option<Selection> {
    if cands.is_empty() {
        return None;
    }
    // Nowcast: among files valid within the last hour (or up to 2.5 minutes
    // ahead) the latest initialisation wins, then the latest valid time.
    let fresh = cands
        .iter()
        .filter(|c| {
            c.valid <= now + Duration::seconds(150) && c.valid >= now - Duration::minutes(60)
        })
        .max_by_key(|c| (c.init(), c.valid));
    let now_file = match fresh {
        Some(c) => c.clone(),
        None => {
            // Nothing fresh: the newest file not after now, else the earliest one after it.
            let past = cands
                .iter()
                .filter(|c| c.valid <= now)
                .max_by_key(|c| (c.valid, c.init()));
            match past {
                Some(c) => c.clone(),
                None => cands
                    .iter()
                    .min_by_key(|c| (c.valid, std::cmp::Reverse(c.init())))?
                    .clone(),
            }
        }
    };
    let today = now.date_naive();
    let hours = (0..24)
        .filter_map(|h| {
            let target = today.and_hms_opt(h, 0, 0)?.and_utc();
            cands
                .iter()
                .filter(|c| c.valid == target)
                .max_by_key(|c| c.init())
                .cloned()
        })
        .collect();
    Some(Selection {
        now: now_file,
        hours,
    })
}

/// Whether a cycle's output window can hold a file for today or for now.
pub fn cycle_overlaps(
    run: Run,
    cycle: DateTime<Utc>,
    today_start: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    let start = cycle + run.lead();
    let end = start + run.span();
    end >= today_start && start <= now + Duration::seconds(150)
}

/// Hours of `today` with a candidate, for the early stop while listing cycles.
fn covered_hours(cands: &[Candidate], today: NaiveDate) -> u32 {
    let mut mask = 0u32;
    for c in cands {
        if c.valid.date_naive() == today && c.valid.minute() == 0 && c.valid.second() == 0 {
            mask |= 1 << c.valid.hour();
        }
    }
    mask
}

fn list(url: &str) -> Result<Vec<String>, String> {
    Ok(hrefs(&realtime::get_text_timeout(
        url,
        4 << 20,
        std::time::Duration::from_secs(20),
    )?))
}

/// The NOMADS and iSWA base URLs; `TRAYZERS_NOMADS_URL` and `TRAYZERS_ISWA_URL`
/// override them so the fallback path can be exercised.
fn nomads_base() -> String {
    crate::identity::var("NOMADS_URL").unwrap_or_else(|_| NOMADS_PROD.to_owned())
}

fn iswa_base() -> String {
    crate::identity::var("ISWA_URL").unwrap_or_else(|_| ISWA_IPE05.to_owned())
}

/// List NOMADS: the two newest days of each run, cycles newest first, stopping
/// once every hour of today (and the nowcast) has a file from that run.
pub fn discover_nomads(now: DateTime<Utc>) -> Result<Vec<Candidate>, String> {
    let base = nomads_base();
    let root = list(&base)?;
    let today = now.date_naive();
    let yesterday = today - Duration::days(1);
    let mut cands = Vec::new();
    let mut errors = Vec::new();
    for run in [Run::Wrs, Run::Wfs] {
        let mut cycles: Vec<(NaiveDate, u32, String)> = Vec::new();
        for name in &root {
            let Some((r, day)) = parse_day_dir(name) else {
                continue;
            };
            if r != run || (day != today && day != yesterday) {
                continue;
            }
            let day_url = format!("{base}{name}");
            match list(&day_url) {
                Ok(entries) => {
                    for e in entries {
                        if let Some(h) = parse_cycle_dir(&e) {
                            cycles.push((day, h, format!("{day_url}{e}")));
                        }
                    }
                }
                Err(e) => errors.push(e),
            }
        }
        cycles.sort();
        cycles.reverse();
        let today_start = today.and_hms_opt(0, 0, 0).expect("midnight").and_utc();
        let mut from_run: Vec<Candidate> = Vec::new();
        for (day, hour, url) in cycles {
            let cycle = day.and_hms_opt(hour, 0, 0).expect("cycle hour").and_utc();
            if !cycle_overlaps(run, cycle, today_start, now) {
                continue;
            }
            let have = covered_hours(&from_run, today);
            let has_now = from_run
                .iter()
                .any(|c| c.valid <= now && c.valid >= now - Duration::minutes(30));
            if have == (1 << 24) - 1 && has_now {
                break;
            }
            let files = match list(&url) {
                Ok(f) => f,
                Err(e) => {
                    errors.push(e);
                    continue;
                }
            };
            for f in files {
                if let Some((r, ch, valid)) = parse_file(&f) {
                    if r == run && ch == hour {
                        from_run.push(Candidate {
                            url: format!("{url}{f}"),
                            run,
                            cycle,
                            valid,
                        });
                    }
                }
            }
        }
        cands.append(&mut from_run);
    }
    if cands.is_empty() {
        return Err(if errors.is_empty() {
            "NOMADS: no ipe05 files in the newest cycles".to_owned()
        } else {
            format!("NOMADS: {}", errors.join("; "))
        });
    }
    Ok(cands)
}

/// List the iSWA mirror for this month (and last month early in a month).
pub fn discover_iswa(now: DateTime<Utc>) -> Result<Vec<Candidate>, String> {
    let mut months = vec![(now.year(), now.month())];
    if now.day() <= 2 {
        let prev = now.date_naive() - Duration::days(3);
        months.insert(0, (prev.year(), prev.month()));
    }
    let mut cands = Vec::new();
    let mut errors = Vec::new();
    for (y, m) in months {
        let url = format!("{}{y:04}/{m:02}/", iswa_base());
        match list(&url) {
            Ok(files) => {
                for f in files {
                    if let Some((run, ch, valid)) = parse_file(&f) {
                        cands.push(Candidate {
                            url: format!("{url}{f}"),
                            run,
                            cycle: deduce_cycle(run, ch, valid),
                            valid,
                        });
                    }
                }
            }
            Err(e) => errors.push(e),
        }
    }
    if cands.is_empty() {
        return Err(if errors.is_empty() {
            "iSWA: no ipe05 files this month".to_owned()
        } else {
            format!("iSWA: {}", errors.join("; "))
        });
    }
    Ok(cands)
}

fn download(c: &Candidate) -> Result<IonoFile, String> {
    let bytes = realtime::get_bytes(&c.url, 4 << 20)?;
    let mut f = ncload::load_bytes(&bytes, c.url.rsplit('/').next().unwrap_or(&c.url))?;
    if f.valid.is_none() {
        f.valid = Some(c.valid);
    }
    f.init.get_or_insert_with(|| c.init());
    if f.run.is_none() {
        f.run = Some(c.label());
    }
    Ok(f)
}

impl Cache {
    /// Discover the run once for all layers and predictions.
    pub fn fetch(&mut self, publish: impl FnMut(&WamIpe)) -> Result<WamIpe, String> {
        let now = Utc::now();
        let mut notes = Vec::new();
        let (cands, source) = match discover_nomads(now) {
            Ok(c) => (c, "NOMADS"),
            Err(e) => {
                notes.push(format!("{e}; using the iSWA mirror"));
                (
                    discover_iswa(now).map_err(|e2| format!("{e}; {e2}"))?,
                    "iSWA mirror",
                )
            }
        };
        let sel = select(&cands, now).ok_or("no usable ipe05 files")?;
        self.refresh(sel, source, notes, publish)
    }

    fn refresh(
        &mut self,
        sel: Selection,
        source: &'static str,
        notes: Vec<String>,
        mut publish: impl FnMut(&WamIpe),
    ) -> Result<WamIpe, String> {
        let mut snapshot = self.fetch_maps(&sel, source, notes)?;
        if sel.now.url.starts_with(&iswa_base()) {
            snapshot
                .notes
                .push("iSWA provides peak maps only. Full profiles require NOMADS.".into());
            return Ok(snapshot);
        }

        // The first peak maps are useful immediately. Subsequent refreshes
        // publish the peak maps and matching density profile together.
        if self.profiles.is_empty() {
            publish(&snapshot);
        }
        self.refresh_profiles(&sel, &mut snapshot, publish)?;
        Ok(snapshot)
    }

    fn fetch_maps(
        &mut self,
        sel: &Selection,
        source: &'static str,
        mut notes: Vec<String>,
    ) -> Result<WamIpe, String> {
        use rayon::prelude::*;
        let mut wanted: Vec<&Candidate> = sel.hours.iter().collect();
        if !wanted.iter().any(|c| c.url == sel.now.url) {
            wanted.push(&sel.now);
        }
        let files = &mut self.maps;
        let missing: Vec<&Candidate> = wanted
            .iter()
            .copied()
            .filter(|c| !files.contains_key(&c.url))
            .collect();
        // NOMADS rate-limits concurrent requests. Limit network concurrency
        // independently of the size of the shared CPU pool.
        const MAP_CONNECTIONS: usize = 4;
        let fetched: Vec<(String, Result<IonoFile, String>)> = missing
            .par_iter()
            .with_min_len(missing.len().div_ceil(MAP_CONNECTIONS).max(1))
            .map(|c| {
                let name = format!("WAM-IPE map · {} · {} UTC", c.label(), c.valid.format("%H:%M"));
                let result = crate::job_log::download_task(name, || download(c));
                (c.url.clone(), result)
            })
            .collect();
        let mut failures = Vec::new();
        let n_new = fetched.len();
        for (url, r) in fetched {
            match r {
                Ok(f) => {
                    files.insert(url, Arc::new(f));
                }
                Err(e) => failures.push(e),
            }
        }
        // Keep only what this refresh uses.
        files.retain(|url, _| wanted.iter().any(|c| &c.url == url));
        let now_file = files.get(&sel.now.url).cloned().ok_or_else(|| {
            format!(
                "nowcast {} failed: {}",
                sel.now.url,
                failures.first().cloned().unwrap_or_default()
            )
        })?;
        let hours: Vec<Arc<IonoFile>> = sel
            .hours
            .iter()
            .filter_map(|c| files.get(&c.url).cloned())
            .collect();
        if !failures.is_empty() {
            notes.push(format!(
                "{} of {} downloads failed: {}",
                failures.len(),
                n_new,
                failures[0]
            ));
        }
        if n_new > 0 {
            notes.push(format!(
                "{n_new} new file{}",
                if n_new == 1 { "" } else { "s" }
            ));
        }
        log::info!(
            "WAM-IPE {source}: {} valid {} ({} hours, {n_new} new maps, {} failed)",
            sel.now.label(),
            sel.now.valid.format("%d %b %H:%M"),
            hours.len(),
            failures.len()
        );
        Ok(WamIpe {
            now: now_file,
            now_cycle: sel.now.cycle,
            now_label: sel.now.label(),
            hours,
            source,
            notes,
            profiles: None,
        })
    }

    fn refresh_profiles(
        &mut self,
        sel: &Selection,
        snapshot: &mut WamIpe,
        mut publish: impl FnMut(&WamIpe),
    ) -> Result<(), String> {
        use rayon::prelude::*;
        let (now_url, valid) = profile_url(&sel.now);
        let mut notes = Vec::new();
        if let Err(e) = self.ensure_now(&now_url, valid, sel.now.label()) {
            log::warn!("WAM-IPE nowcast profile: {e}");
            notes.push(format!("Nowcast profile unavailable. {e}"));
        }

        let hours: Vec<_> = sel
            .hours
            .iter()
            .map(|c| (profile_url(c), c.label()))
            .collect();
        self.profiles.retain(|url, entry| {
            if entry.maps.valid < valid {
                entry.chunks.clear();
            }
            url == &now_url || hours.iter().any(|((u, _), _)| u == url)
        });
        let missing: Vec<_> = hours
            .iter()
            .filter(|((url, _), _)| url != &now_url && !self.profiles.contains_key(url))
            .collect();
        let assemble = |files: &HashMap<String, CachedProfile>, notes: Vec<String>| {
            let current = files.get(&now_url).filter(|p| p.density.is_some());
            Arc::new(WamProfiles {
                now: current.map(|p| Arc::clone(&p.maps)),
                density: current.and_then(|p| p.density.clone()),
                hours: hours
                    .iter()
                    .filter_map(|((url, _), _)| files.get(url).map(|p| Arc::clone(&p.maps)))
                    .collect(),
                notes,
            })
        };
        if let Some(layout) = self.layout.as_ref().filter(|_| !missing.is_empty()) {
            // Publish the shared nowcast before the much larger hourly backfill.
            snapshot.profiles = Some(assemble(&self.profiles, notes.clone()));
            publish(snapshot);
            // Hourly profiles are larger and use fewer NOMADS connections.
            const PROFILE_CONNECTIONS: usize = 2;
            let fetched: Vec<_> = missing
                .par_iter()
                .with_min_len(missing.len().div_ceil(PROFILE_CONNECTIONS).max(1))
                .map(|((url, time), label)| {
                    let name = format!("WAM-IPE hourly density · {label} · {} UTC", time.format("%H:%M"));
                    let result = crate::job_log::download_task(name, || {
                        fetch_hour(url, layout, *time, label.clone(), *time > valid)
                    });
                    (url.clone(), result)
                })
                .collect();
            let mut failures = Vec::new();
            for (url, r) in fetched {
                match r {
                    Ok(profile) => {
                        self.profiles.insert(url, profile);
                    }
                    Err(e) => failures.push(e),
                }
            }
            if let Some(e) = failures.first() {
                notes.push(format!("{} hourly profiles failed. {e}", failures.len()));
            }
        }
        snapshot.profiles = Some(assemble(&self.profiles, notes));
        Ok(())
    }

    fn ensure_now(&mut self, url: &str, valid: DateTime<Utc>, label: String) -> Result<(), String> {
        let previous = self.profiles.get(url);
        if previous.is_some_and(|p| p.density.is_some()) {
            return Ok(());
        }
        let chunks = previous.map_or(&[][..], |p| p.chunks.as_slice());
        let (density, layout) = crate::job_log::download_task(format!("WAM-IPE density · {label}"), || {
            density::fetch(url, valid, label, chunks)
        })?;
        let data = CachedProfile::now(&layout, density);
        self.layout = Some(layout);
        self.profiles.insert(url.to_owned(), data);
        Ok(())
    }
}

// ---------------------------------------------------------------- ipe10 profiles

/// Top of the profile slab read from each ipe10 file: the E and F1 regions
/// and the F2 layer up to and just past its peak (34 of the 58 levels).
const PROFILE_TOP_KM: f64 = 500.0;
/// Ion species summed for the electron density below that height.
const PROFILE_IONS: [&str; 4] = [
    "O_plus_density",
    "NO_plus_density",
    "O2_plus_density",
    "N_plus_density",
];
const HM_E_NOMINAL: f64 = 110.0;
/// A ledge: the log-density gradient falls below this (per km) between 140 and 240 km.
const F1_LEDGE_GRADIENT: f64 = 0.004;

/// E and F1 layer parameters reduced from one ipe10 density profile set.
pub struct Profiles {
    pub valid: DateTime<Utc>,
    pub label: String,
    /// foE (MHz) and its height (km) from the E-region peak.
    pub fo_e: LatLonGrid,
    pub hm_e: LatLonGrid,
    /// foF1 (MHz) and ledge height (km); NaN where the profile has no F1 ledge.
    pub fo_f1: LatLonGrid,
    pub hm_f1: LatLonGrid,
    /// Semi-thickness (km) of the parabola that fits the F2 bottomside; NaN
    /// where the F2 peak is above the levels read.
    pub ym_f2: LatLonGrid,
    /// Lower and upper edges of the E layer (km): where the profile falls
    /// to half the E peak density, or the valley floor above when it rises
    /// again first ([`layer_extent`]).
    pub e_lo: LatLonGrid,
    pub e_hi: LatLonGrid,
    /// The same for the F1 ledge; above, also where the profile reaches
    /// twice the ledge density (the F2 layer taking over).
    pub f1_lo: LatLonGrid,
    pub f1_hi: LatLonGrid,
}

/// Where the ion densities sit inside an ipe10 file; identical across files of a run.
#[derive(Clone, Debug)]
pub struct Layout {
    pub file_len: u64,
    pub lon: Vec<f64>,
    pub lat: Vec<f64>,
    pub alt: Vec<f64>,
    /// Leading altitude levels up to `PROFILE_TOP_KM`.
    pub n_levels: usize,
    /// (name, byte offset, NetCDF type) of each summed ion variable.
    pub ions: Vec<(String, u64, u32)>,
}

impl Layout {
    /// Read the file header and coordinates from the first bytes of a file.
    pub fn from_head(head: &[u8], file_len: u64) -> Result<Layout, String> {
        let nc = NetCdf3::parse(head)?;
        let coord = |name: &str| -> Result<Vec<f64>, String> {
            let v = nc
                .var(name)
                .ok_or_else(|| format!("ipe10: no {name} variable"))?;
            nc.read_f64(v)
        };
        let (lon, lat, alt) = (coord("lon")?, coord("lat")?, coord("alt")?);
        let n_levels = alt.iter().take_while(|&&a| a <= PROFILE_TOP_KM).count();
        if n_levels < 6 || lat.len() < 2 || lon.len() < 2 {
            return Err("ipe10: unexpected grid".into());
        }
        let mut ions = Vec::new();
        for name in PROFILE_IONS {
            let v = nc
                .var(name)
                .ok_or_else(|| format!("ipe10: no {name} variable"))?;
            let shape = nc.shape(v);
            if shape != [alt.len(), lat.len(), lon.len()] {
                return Err(format!("ipe10: {name} has shape {shape:?}"));
            }
            ions.push((name.to_owned(), v.begin(), v.nc_type));
        }
        Ok(Layout {
            file_len,
            lon,
            lat,
            alt,
            n_levels,
            ions,
        })
    }

    /// Byte ranges holding the first `n_levels` levels of each ion variable.
    pub fn ranges(&self) -> Result<Vec<(u64, u64)>, String> {
        let cells = (self.n_levels * self.lat.len() * self.lon.len()) as u64;
        self.ions
            .iter()
            .map(|(_, begin, t)| Ok((*begin, *begin + cells * netcdf3::type_size(*t)? as u64 - 1)))
            .collect()
    }
}

/// Plasma frequency in MHz of an electron density in m⁻³.
fn plasma_mhz(n: f64) -> f32 {
    (8.98e-6 * n.max(0.0).sqrt()) as f32
}

/// Vertex of the parabola through three (height, density) points, kept inside
/// the outer heights; the middle point when the fit is not a maximum.
fn refine_peak(x: [f64; 3], y: [f64; 3]) -> (f64, f64) {
    let [x0, x1, x2] = x;
    let [y0, y1, y2] = y;
    let d = (x0 - x1) * (x0 - x2) * (x1 - x2);
    if d == 0.0 {
        return (y1, x1);
    }
    let a = (x2 * (y1 - y0) + x1 * (y0 - y2) + x0 * (y2 - y1)) / d;
    let b = (x2 * x2 * (y0 - y1) + x1 * x1 * (y2 - y0) + x0 * x0 * (y1 - y2)) / d;
    let c = (x1 * x2 * (x1 - x2) * y0 + x2 * x0 * (x2 - x0) * y1 + x0 * x1 * (x0 - x1) * y2) / d;
    if a >= 0.0 {
        return (y1, x1);
    }
    let h = (-b / (2.0 * a)).clamp(x0, x2);
    ((a * h * h + b * h + c).max(y1), h)
}

/// E-region peak (density, height): the largest local maximum between 95 and
/// 150 km, else the density at the level nearest 110 km with that height.
pub fn e_peak(alt: &[f64], ne: &[f64]) -> Option<(f64, f64)> {
    let n = alt.len().min(ne.len());
    let mut best: Option<(usize, f64)> = None;
    for k in 1..n.saturating_sub(1) {
        if alt[k] < 95.0 || alt[k] > 150.0 {
            continue;
        }
        if ne[k] >= ne[k - 1] && ne[k] >= ne[k + 1] && best.is_none_or(|(_, v)| ne[k] > v) {
            best = Some((k, ne[k]));
        }
    }
    match best {
        Some((k, _)) => Some(refine_peak(
            [alt[k - 1], alt[k], alt[k + 1]],
            [ne[k - 1], ne[k], ne[k + 1]],
        )),
        None => {
            let k = (0..n).min_by(|&a, &b| {
                (alt[a] - HM_E_NOMINAL)
                    .abs()
                    .partial_cmp(&(alt[b] - HM_E_NOMINAL).abs())
                    .unwrap()
            })?;
            (ne[k] > 0.0).then_some((ne[k], alt[k]))
        }
    }
}

/// F1 ledge (density, height): a local maximum between 140 and 240 km, or the
/// flattest part of the profile there when it is nearly level and denser than
/// the E peak.
pub fn f1_ledge(alt: &[f64], ne: &[f64], e_density: f64) -> Option<(f64, f64)> {
    let n = alt.len().min(ne.len());
    let in_win = |k: usize| alt[k] >= 140.0 && alt[k] <= 240.0;
    let mut best: Option<(usize, f64)> = None;
    for k in 1..n.saturating_sub(1) {
        if in_win(k)
            && ne[k] > ne[k - 1]
            && ne[k] >= ne[k + 1]
            && ne[k] > 1.2 * e_density
            && best.is_none_or(|(_, v)| ne[k] > v)
        {
            best = Some((k, ne[k]));
        }
    }
    if let Some((k, _)) = best {
        return Some(refine_peak(
            [alt[k - 1], alt[k], alt[k + 1]],
            [ne[k - 1], ne[k], ne[k + 1]],
        ));
    }
    let mut flattest: Option<(usize, f64)> = None;
    for k in 0..n.saturating_sub(1) {
        if !in_win(k) || !in_win(k + 1) || ne[k] <= 0.0 || ne[k + 1] <= 0.0 {
            continue;
        }
        let g = (ne[k + 1] / ne[k]).ln() / (alt[k + 1] - alt[k]);
        if flattest.is_none_or(|(_, v)| g < v) {
            flattest = Some((k, g));
        }
    }
    match flattest {
        Some((k, g)) if g < F1_LEDGE_GRADIENT && ne[k] > 1.2 * e_density => {
            Some((0.5 * (ne[k] + ne[k + 1]), 0.5 * (alt[k] + alt[k + 1])))
        }
        _ => None,
    }
}

/// Sun-to-zenith angle above which no F1 layer is taken (the sun is down).
const F1_MAX_ZENITH_DEG: f64 = 90.0;
/// How far an F1 ledge must sit under the F2 peak of the same profile, km.
const F1_BELOW_F2_KM: f64 = 30.0;

/// Whether an F1 ledge found at `h1` is kept: the sun must be up
/// (`zenith_deg` under 90°), and the ledge at least 30 km below the F2
/// peak of the same profile. With no F2 peak among the levels read (it is
/// above them) the ledge is well below it.
pub fn f1_kept(h1: f64, hm_f2: Option<f64>, zenith_deg: f64) -> bool {
    zenith_deg < F1_MAX_ZENITH_DEG && hm_f2.is_none_or(|hm| h1 <= hm - F1_BELOW_F2_KM)
}

/// F2 peak (density, height) and the semi-thickness of its bottomside: the
/// densest local maximum above 180 km, and the parabola
/// N = Nm·(1 − ((hm − h)/ym)²) through the height below the peak where the
/// density is half the peak's, so ym = (hm − h½)·√2. None when the densest
/// level is the top one read (the peak is higher) or there is no layer.
pub fn f2_peak(alt: &[f64], ne: &[f64]) -> Option<(f64, f64, Option<f64>)> {
    let n = alt.len().min(ne.len());
    let mut best: Option<(usize, f64)> = None;
    for k in 1..n.saturating_sub(1) {
        if alt[k] >= 180.0
            && ne[k] > ne[k - 1]
            && ne[k] >= ne[k + 1]
            && best.is_none_or(|(_, v)| ne[k] > v)
        {
            best = Some((k, ne[k]));
        }
    }
    let (k, _) = best?;
    let (nm, hm) = refine_peak(
        [alt[k - 1], alt[k], alt[k + 1]],
        [ne[k - 1], ne[k], ne[k + 1]],
    );
    if nm <= 0.0 {
        return None;
    }
    // Down from the peak to the first level at or under half its density.
    let half = 0.5 * nm;
    let mut ym = None;
    for j in (0..k).rev() {
        if ne[j] <= half {
            let (lo, hi) = (ne[j], ne[j + 1]);
            let f = if hi > lo { (half - lo) / (hi - lo) } else { 0.0 };
            let h_half = alt[j] + f.clamp(0.0, 1.0) * (alt[j + 1] - alt[j]);
            ym = Some((hm - h_half) * std::f64::consts::SQRT_2);
            break;
        }
    }
    Some((nm, hm, ym.filter(|y| *y > 5.0)))
}

/// Height where the profile crosses `level` between levels `a` and `b`.
fn cross(alt: &[f64], ne: &[f64], a: usize, b: usize, level: f64) -> f64 {
    let (na, nb) = (ne[a], ne[b]);
    if (nb - na).abs() < 1e-30 {
        return alt[b];
    }
    alt[a] + (level - na) / (nb - na) * (alt[b] - alt[a])
}

/// Edges of a layer peaking (or levelling off) at height `hm` with
/// density `nm`: below and above, the height where the profile falls to
/// half of `nm`, or where it turns to rise again first (a valley floor),
/// or, above, where it reaches `nm × up_limit` (the next layer taking
/// over). None where an edge is outside the levels read.
pub fn layer_extent(alt: &[f64], ne: &[f64], hm: f64, nm: f64, up_limit: f64) -> Option<(f64, f64)> {
    let n = alt.len().min(ne.len());
    if n < 3 || nm.is_nan() || nm <= 0.0 || !hm.is_finite() {
        return None;
    }
    let half = 0.5 * nm;
    // The first level above the peak height.
    let above = (0..n).find(|&k| alt[k] > hm)?;
    if above == 0 {
        return None;
    }
    // A valley often falls between two widely spaced profile levels.
    // Fit its minimum as we do for peaks, instead of snapping to a level.
    let valley = |k: usize| {
        if k == 0 || k + 1 >= n || ne[k] > ne[k - 1] || ne[k] > ne[k + 1] {
            return alt[k];
        }
        refine_peak(
            [alt[k - 1], alt[k], alt[k + 1]],
            [-ne[k - 1], -ne[k], -ne[k + 1]],
        )
        .1
    };
    let mut lo = None;
    let mut k = above - 1;
    while k > 0 {
        let j = k - 1;
        if ne[j] <= half {
            lo = Some(cross(alt, ne, k, j, half).min(hm));
            break;
        }
        if ne[j] > ne[k] {
            lo = Some(valley(k).min(hm));
            break;
        }
        k = j;
    }
    let mut hi = None;
    for k in above..n {
        if ne[k] <= half {
            hi = Some(cross(alt, ne, k - 1, k, half).max(hm));
            break;
        }
        if ne[k] >= up_limit * nm {
            hi = Some(cross(alt, ne, k - 1, k, up_limit * nm).max(hm));
            break;
        }
        if k > above && ne[k] > ne[k - 1] && ne[k - 1] < nm {
            hi = Some(valley(k - 1).max(hm));
            break;
        }
    }
    Some((lo?, hi?)).filter(|(l, h)| h > l)
}

/// Reduce decoded ion-density slabs (level-major, then latitude, then
/// longitude) to the E, F1 and F2 grids.
pub fn reduce(
    layout: &Layout,
    slabs: &[Vec<f64>],
    valid: DateTime<Utc>,
    label: String,
) -> Profiles {
    let cells = layout.lat.len() * layout.lon.len();
    reduce_density(layout, valid, label, |k, cell| {
        let idx = k * cells + cell;
        slabs
            .iter()
            .map(|s| s[idx])
            .filter(|x| x.is_finite())
            .sum::<f64>()
            .max(0.)
    })
}

fn reduce_density(
    layout: &Layout,
    valid: DateTime<Utc>,
    label: String,
    density: impl Fn(usize, usize) -> f64,
) -> Profiles {
    let (nlat, nlon, nl) = (layout.lat.len(), layout.lon.len(), layout.n_levels);
    let alt = &layout.alt[..nl];
    let mut fo_e = vec![f32::NAN; nlat * nlon];
    let mut hm_e = vec![f32::NAN; nlat * nlon];
    let mut fo_f1 = vec![f32::NAN; nlat * nlon];
    let mut hm_f1 = vec![f32::NAN; nlat * nlon];
    let mut ym_f2 = vec![f32::NAN; nlat * nlon];
    let mut e_lo = vec![f32::NAN; nlat * nlon];
    let mut e_hi = vec![f32::NAN; nlat * nlon];
    let mut f1_lo = vec![f32::NAN; nlat * nlon];
    let mut f1_hi = vec![f32::NAN; nlat * nlon];
    let mut ne = vec![0.0f64; nl];
    let subsolar = crate::sun::subsolar_point(valid);
    for i in 0..nlat {
        for j in 0..nlon {
            let cell = i * nlon + j;
            for (k, v) in ne.iter_mut().enumerate() {
                *v = density(k, cell);
            }
            let mut e_density = 0.0;
            if let Some((n, h)) = e_peak(alt, &ne) {
                fo_e[cell] = plasma_mhz(n);
                hm_e[cell] = h as f32;
                e_density = n;
                if let Some((lo, hi)) = layer_extent(alt, &ne, h, n, f64::INFINITY) {
                    e_lo[cell] = lo as f32;
                    e_hi[cell] = hi as f32;
                }
            }
            let f2 = f2_peak(alt, &ne);
            let zenith = crate::iono::solar_zenith_deg(crate::geo::LatLon::new(layout.lat[i], layout.lon[j]), subsolar);
            let f1 = f1_ledge(alt, &ne, e_density).filter(|&(_, h)| f1_kept(h, f2.map(|f| f.1), zenith));
            if let Some((n, h)) = f1 {
                fo_f1[cell] = plasma_mhz(n);
                hm_f1[cell] = h as f32;
                if let Some((lo, hi)) = layer_extent(alt, &ne, h, n, 2.0) {
                    f1_lo[cell] = lo as f32;
                    f1_hi[cell] = hi as f32;
                }
            }
            if let Some((_, _, Some(ym))) = f2 {
                ym_f2[cell] = ym as f32;
            }
        }
    }
    let grid = |values: Vec<f32>| LatLonGrid {
        nlat,
        nlon,
        lat0: layout.lat[0],
        dlat: layout.lat[1] - layout.lat[0],
        lon0: layout.lon[0],
        dlon: layout.lon[1] - layout.lon[0],
        values,
    };
    Profiles {
        valid,
        label,
        fo_e: grid(fo_e),
        hm_e: grid(hm_e),
        fo_f1: grid(fo_f1),
        hm_f1: grid(hm_f1),
        ym_f2: grid(ym_f2),
        e_lo: grid(e_lo),
        e_hi: grid(e_hi),
        f1_lo: grid(f1_lo),
        f1_hi: grid(f1_hi),
    }
}

/// The density valid time used by both live downloads and saved captures.
pub(crate) fn profile_time(valid: DateTime<Utc>) -> DateTime<Utc> {
    valid - Duration::minutes((valid.minute() % 10) as i64) - Duration::seconds(valid.second() as i64)
}

/// The ipe10 file matching an ipe05 candidate: same run and cycle, valid time
/// floored to the ten-minute cadence.
pub fn profile_url(c: &Candidate) -> (String, DateTime<Utc>) {
    let floor = profile_time(c.valid);
    let dir = c.url.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    (
        format!(
            "{dir}/{}.t{:02}z.ipe10.{}.nc",
            c.run.name(),
            c.cycle.hour(),
            floor.format("%Y%m%d_%H%M%S")
        ),
        floor,
    )
}

// A spin-up needs the full ipe10 field at its start, even across midnight.
// Hourly propagation slabs and ipe05 peak maps cannot initialize the solver.
fn initial_candidate(candidates: &[Candidate], valid: DateTime<Utc>) -> Option<&Candidate> {
    candidates
        .iter()
        .filter(|c| c.init() <= valid && profile_time(c.valid) == valid)
        .max_by_key(|c| (c.init(), c.run))
}

pub(crate) fn initial_density(
    start: DateTime<Utc>,
    current: Option<Arc<Density>>,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<Arc<Density>, String> {
    let valid = profile_time(start);
    if let Some(d) = current.filter(|v| v.valid == valid) {
        return Ok(d);
    }
    let stamp = valid.format("%Y-%m-%d %H:%M UTC");
    crate::job_log::download_task(format!("SAMI3 · WAM-IPE density · {stamp}"), || {
        let candidates = discover_nomads(start)
            .map_err(|e| format!("Could not find WAM-IPE density for {stamp}. {e}"))?;
        if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Generation cancelled.".to_owned());
        }
        let c = initial_candidate(&candidates, valid)
            .ok_or_else(|| format!("No WAM-IPE density available for {stamp}."))?;
        let (url, _) = profile_url(c);
        density::fetch(&url, valid, c.label(), &[])
            .map(|(density, _)| Arc::new(density))
            .map_err(|e| format!("Could not load WAM-IPE density for {stamp}. {e}"))
    })
}

/// Current rasters and raytraces use the very same decoded ion densities.
pub struct WamProfiles {
    pub now: Option<Arc<Profiles>>,
    pub density: Option<Arc<Density>>,
    /// Hourly propagation inputs, ascending valid time.
    pub hours: Vec<Arc<Profiles>>,
    pub notes: Vec<String>,
}

struct CachedProfile {
    maps: Arc<Profiles>,
    density: Option<Arc<Density>>,
    // A future hourly grid may become the nowcast. Keep its original slabs
    // until then so upgrading it only requests bytes we have never fetched.
    chunks: Vec<density::Chunk>,
}

impl CachedProfile {
    fn now(layout: &Layout, data: Density) -> Self {
        let maps = reduce_density(layout, data.valid, data.label.clone(), |k, cell| {
            data.levels[k].values[cell] as f64
        });
        Self {
            maps: Arc::new(maps),
            density: Some(Arc::new(data)),
            chunks: vec![],
        }
    }
}

/// Fetch only the E/F1/F2 slabs for the hourly propagation table.
fn fetch_hour(
    url: &str,
    layout: &Layout,
    valid: DateTime<Utc>,
    label: String,
    future: bool,
) -> Result<CachedProfile, String> {
    let ranges = layout.ranges()?;
    let (parts, total) = realtime::get_ranges(url, &ranges, 64 << 20)?;
    if total.is_some_and(|t| t != layout.file_len) {
        return Err(format!("{url}: layout changed"));
    }
    if parts.len() != ranges.len()
        || parts
            .iter()
            .zip(&ranges)
            .any(|(b, &(lo, hi))| b.len() as u64 != hi - lo + 1)
    {
        return Err(format!("{url}: incomplete hourly profile"));
    }
    let slabs: Vec<Vec<f64>> = parts
        .iter()
        .zip(&layout.ions)
        .map(|(bytes, (_, _, t))| netcdf3::decode(*t, bytes))
        .collect::<Result<_, _>>()?;
    let maps = Arc::new(reduce(layout, &slabs, valid, label));
    let chunks = if future {
        parts
            .into_iter()
            .zip(ranges)
            .map(|(bytes, (start, _))| density::Chunk { start, bytes })
            .collect()
    } else {
        vec![]
    };
    Ok(CachedProfile {
        maps,
        density: None,
        chunks,
    })
}

/// Deterministic feed snapshot for exercising the Library and the raytracers.
/// Use real ipe05 grids and a compact synthetic density field on native nodes.
#[cfg(test)]
pub(crate) fn capture_fixture() -> WamIpe {
    let now = ncload::load_bytes(include_bytes!("../tests/data/wrs.t12z.ipe05.20261214_151500.nc"), "ipe05").unwrap();
    let label = "wrs 12z".to_string();
    let layout = Layout {
        lat: (-2..=2).map(|i| 45. * i as f64).collect(),
        lon: (0..8).map(|i| 45. * i as f64).collect(),
        alt: vec![90., 96.5, 110., 125., 150., 200., 260., 300., 390., 600., 1002.],
        n_levels: 9,
        file_len: 0,
        ions: vec![],
    };
    let data = Density {
        valid: parse_stamp("20261214_151000").unwrap(),
        label: label.clone(),
        heights: layout.alt.clone(),
        levels: [1e8, 2e8, 3e10, 8e9, 5e9, 2e10, 6e11, 1.24e12, 4e11, 7e10, 1e10]
            .into_iter()
            .map(|n| LatLonGrid { nlat: 5, nlon: 8, lat0: -90., dlat: 45., lon0: 0., dlon: 45., values: vec![n; 40] })
            .collect(),
    };
    let profile = CachedProfile::now(&layout, data);
    WamIpe {
        now: Arc::new(now),
        now_cycle: parse_stamp("20261214_120000").unwrap(),
        now_label: label, source: "NOMADS", hours: vec![], notes: vec![],
        profiles: Some(Arc::new(WamProfiles {
            now: Some(profile.maps), density: profile.density, hours: vec![], notes: vec![],
        })),
    }
}

#[cfg(test)]
pub(crate) fn live_test_nowcast() -> WamIpe {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let now = Utc::now();
    let mut sel = select(&discover_nomads(now).unwrap(), now).unwrap();
    sel.hours.clear();
    Cache::default().refresh(sel, "NOMADS", vec![], |_| {}).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        parse_stamp(s).unwrap()
    }

    #[test]
    fn parses_index_pages() {
        let html = r#"<a href="/pub/data/nccf/com/wfs/">Parent</a> <a href="wfs.20261213/">wfs.20261213/</a>
            <a href="?C=M;O=A">Last modified</a><a href="wrs.t12z.ipe05.20261214_151500.nc">x</a>"#;
        assert_eq!(
            hrefs(html),
            vec!["wfs.20261213/", "wrs.t12z.ipe05.20261214_151500.nc"]
        );
        assert_eq!(
            parse_day_dir("wrs.20261214/"),
            Some((Run::Wrs, NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()))
        );
        assert_eq!(parse_day_dir("wfs.2026121/"), None);
        assert_eq!(parse_cycle_dir("06/"), Some(6));
        assert_eq!(parse_cycle_dir("wfs.20261214/"), None);
    }

    #[test]
    fn parses_file_names_and_cycles() {
        let (run, cyc, valid) = parse_file("wrs.t12z.ipe05.20261214_151500.nc").unwrap();
        assert_eq!((run, cyc), (Run::Wrs, 12));
        assert_eq!(valid, t("20261214_151500"));
        assert_eq!(deduce_cycle(run, cyc, valid), t("20261214_120000"));
        // A real-time file after midnight belongs to the previous day's 18z cycle.
        let (run, cyc, valid) = parse_file("wrs.t18z.ipe05.20261214_010000.nc").unwrap();
        assert_eq!(deduce_cycle(run, cyc, valid), t("20261213_180000"));
        // The forecast run starts three hours before its cycle time.
        let (run, cyc, valid) = parse_file("wfs.t12z.ipe05.20261214_090500.nc").unwrap();
        assert_eq!(deduce_cycle(run, cyc, valid), t("20261214_120000"));
        assert!(parse_file("wfs.t12z.ipe10.20261214_090500.nc").is_none());
        assert!(parse_file("wam_fixed_height.wfs.t12z.wam10.20261213_091000.nc").is_none());
        assert!(parse_file("wfs.t12z.input_parameters.nc").is_none());
    }

    fn cand(run: Run, cycle: &str, valid: &str) -> Candidate {
        Candidate {
            url: format!("{}/{}", cycle, valid),
            run,
            cycle: t(cycle),
            valid: t(valid),
        }
    }

    #[test]
    fn sami_initial_density_matches_start_across_midnight_and_never_uses_a_later_cycle() {
        let candidates = [
            cand(Run::Wrs, "20261229_180000", "20261229_235500"),
            cand(Run::Wfs, "20261229_180000", "20261229_235000"),
            cand(Run::Wfs, "20261230_000000", "20261229_235000"),
            cand(Run::Wrs, "20261230_060000", "20261230_115000"),
        ];
        let start = t("20261230_115931") - Duration::hours(12);
        let chosen = initial_candidate(&candidates, profile_time(start)).unwrap();
        assert_eq!(chosen, &candidates[0]);
        assert_eq!(profile_url(chosen).1, t("20261229_235000"));
        assert!(initial_candidate(&candidates, t("20261229_234000")).is_none());
    }

    #[test]
    fn selection_prefers_the_latest_initialisation() {
        let now = t("20261214_152400");
        let mut cands = Vec::new();
        // WFS 06z and 12z cover the whole day; WRS 06z covers 09–17, WRS 12z 15–23 (only up to 16:00 so far).
        for h in 0..24 {
            cands.push(cand(
                Run::Wfs,
                "20261214_060000",
                &format!("20261214_{h:02}0000"),
            ));
            cands.push(cand(
                Run::Wfs,
                "20261214_120000",
                &format!("20261214_{h:02}0000"),
            ));
        }
        for h in 9..=17 {
            cands.push(cand(
                Run::Wrs,
                "20261214_060000",
                &format!("20261214_{h:02}0000"),
            ));
        }
        for m in [5, 10, 15, 20, 25] {
            cands.push(cand(
                Run::Wrs,
                "20261214_120000",
                &format!("20261214_15{m:02}00"),
            ));
        }
        cands.push(cand(Run::Wrs, "20261214_120000", "20261214_160000"));
        cands.push(cand(Run::Wfs, "20261214_120000", "20261214_152500"));
        let sel = select(&cands, now).unwrap();
        // 15:25 is within 2.5 min of now; the real-time 12z run (init 15:00) beats the forecast run (init 12:00).
        assert_eq!(
            sel.now,
            cand(Run::Wrs, "20261214_120000", "20261214_152500")
        );
        assert_eq!(sel.hours.len(), 24);
        assert_eq!(
            sel.hours[16],
            cand(Run::Wrs, "20261214_120000", "20261214_160000")
        );
        // At 12:00 the forecast 12z run (initialised 12:00) beats the real-time 06z run (initialised 09:00).
        assert_eq!(
            sel.hours[12],
            cand(Run::Wfs, "20261214_120000", "20261214_120000")
        );
        assert_eq!(
            sel.hours[8],
            cand(Run::Wfs, "20261214_120000", "20261214_080000")
        );
    }

    #[test]
    fn selection_falls_back_to_stale_or_future_files() {
        let now = t("20261214_152400");
        let old = vec![
            cand(Run::Wrs, "20261214_060000", "20261214_120000"),
            cand(Run::Wrs, "20261214_060000", "20261214_130000"),
        ];
        assert_eq!(select(&old, now).unwrap().now.valid, t("20261214_130000"));
        let future = vec![
            cand(Run::Wfs, "20261214_120000", "20261214_180000"),
            cand(Run::Wfs, "20261214_120000", "20261214_170000"),
        ];
        assert_eq!(
            select(&future, now).unwrap().now.valid,
            t("20261214_170000")
        );
        assert!(select(&[], now).is_none());
    }

    #[test]
    fn cycle_windows() {
        let now = t("20261214_152400");
        let today = t("20261214_000000");
        // Yesterday's 18z real-time run (21:00–05:00) reaches into today; its 12z run (15:00–23:00) does not.
        assert!(cycle_overlaps(Run::Wrs, t("20261213_180000"), today, now));
        assert!(!cycle_overlaps(Run::Wrs, t("20261213_120000"), today, now));
        // Today's 18z real-time run starts at 21:00, after now.
        assert!(!cycle_overlaps(Run::Wrs, t("20261214_180000"), today, now));
        // Forecast runs from two days back still cover today; one starting after now does not.
        assert!(cycle_overlaps(Run::Wfs, t("20261213_000000"), today, now));
        // Tomorrow's 00z forecast run starts at 21:00 today, after now.
        assert!(!cycle_overlaps(Run::Wfs, t("20261215_000000"), today, now));
        assert!(cycle_overlaps(Run::Wfs, t("20261214_120000"), today, now));
    }

    #[test]
    fn covered_hours_mask() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let c = vec![
            cand(Run::Wfs, "20261214_000000", "20261214_000000"),
            cand(Run::Wfs, "20261214_000000", "20261214_230000"),
            cand(Run::Wfs, "20261214_000000", "20261214_120500"),
        ];
        assert_eq!(covered_hours(&c, today), 1 | (1 << 23));
    }

    fn chapman(h: f64, nm: f64, hm: f64, scale: f64) -> f64 {
        let z = (h - hm) / scale;
        nm * (1.0 - z - (-z).exp()).exp()
    }

    #[test]
    fn interpolates_profile_valley_between_levels() {
        let alt = [90., 100., 110., 120., 130., 140.];
        let ne = [1., 4., 10., 7.44, 6.04, 6.64];
        let (lo, hi) = layer_extent(&alt, &ne, 110., 10., f64::INFINITY).unwrap();
        assert!(lo > 100. && lo < 110.);
        assert!((hi - 132.).abs() < 1e-6);
    }

    #[test]
    fn reduces_profiles_to_e_and_f1_layers() {
        // Model levels like ipe10: 90 km upward in 5–8 km steps, to about
        // 490 km as read from the files (above the F2 peak).
        let alt: Vec<f64> = (0..62).map(|k| 90.0 + 6.5 * k as f64).collect();
        // Daytime: E peak at 112 km, an F1 ledge near 190 km under the F2 bottomside.
        let day: Vec<f64> = alt
            .iter()
            .map(|&h| {
                chapman(h, 1.6e11, 112.0, 8.0)
                    + chapman(h, 3.0e11, 190.0, 30.0)
                    + chapman(h, 1.2e12, 330.0, 50.0)
            })
            .collect();
        let (n, h) = e_peak(&alt, &day).unwrap();
        assert!((h - 112.0).abs() < 3.0, "hmE {h}");
        assert!((plasma_mhz(n) - 3.6).abs() < 0.3, "foE {}", plasma_mhz(n));
        let (n1, h1) = f1_ledge(&alt, &day, n).expect("F1 ledge");
        assert!((150.0..=240.0).contains(&h1), "hmF1 {h1}");
        assert!(
            (plasma_mhz(n1) - 5.0).abs() < 0.8,
            "foF1 {}",
            plasma_mhz(n1)
        );
        // Night: a weak E peak and a monotonic rise into F2, no ledge.
        let night: Vec<f64> = alt
            .iter()
            .map(|&h| chapman(h, 6.0e9, 110.0, 10.0) + chapman(h, 4.0e11, 320.0, 60.0))
            .collect();
        let (n, h) = e_peak(&alt, &night).unwrap();
        assert!(
            (h - 110.0).abs() < 4.0 && plasma_mhz(n) < 1.0,
            "night E {h} {}",
            plasma_mhz(n)
        );
        assert!(f1_ledge(&alt, &night, n).is_none());
        // Whole-grid reduction with the layout plumbing.
        let layout = Layout {
            file_len: 0,
            lon: vec![0.0, 4.0],
            lat: vec![-2.0, 0.0, 2.0],
            alt: alt.clone(),
            n_levels: alt.len(),
            ions: vec![("O_plus_density".into(), 0, 5)],
        };
        let mut slab = vec![0.0; alt.len() * 3 * 2];
        for (k, v) in day.iter().enumerate() {
            for cell in 0..6 {
                slab[k * 6 + cell] = *v;
            }
        }
        let p = reduce(&layout, &[slab.clone()], t("20261214_150000"), "wrs 12z".into());
        assert!((p.fo_e.sample(0.0, 4.0) - 3.6).abs() < 0.3);
        assert!((p.hm_e.sample(0.0, 0.0) - 112.0).abs() < 3.0);
        assert!(p.fo_f1.sample(0.0, 0.0) > 4.0);
        // The same profiles with the sun down there (03 UTC at 0° to 4° E):
        // no F1, the E layer as before.
        let night_p = reduce(&layout, &[slab], t("20261214_030000"), "wrs 00z".into());
        assert!(night_p.fo_f1.sample(0.0, 0.0).is_nan() && night_p.hm_f1.sample(0.0, 0.0).is_nan());
        assert!((night_p.hm_e.sample(0.0, 0.0) - 112.0).abs() < 3.0);
        // E edges about the 112 km peak, within a level of the half-density
        // points of the summed profile (one level is 6.5 km).
        let (elo, ehi) = (p.e_lo.sample(0.0, 0.0) as f64, p.e_hi.sample(0.0, 0.0) as f64);
        assert!((95.0..112.0).contains(&elo) && (112.0..150.0).contains(&ehi), "E {elo}..{ehi}");
        let (flo, fhi) = (p.f1_lo.sample(0.0, 0.0) as f64, p.f1_hi.sample(0.0, 0.0) as f64);
        let h1 = p.hm_f1.sample(0.0, 0.0) as f64;
        assert!(flo < h1 && h1 <= fhi && flo > ehi - 1.0, "F1 {flo}..{h1}..{fhi}");
        // Levels like the file's up to 489 km: the F2 peak and its bottomside.
        let alt: Vec<f64> = [
            90.0, 95.0, 100.0, 105.0, 111.0, 116.0, 122.0, 129.0, 136.0, 143.0, 150.0, 158.0,
            167.0, 175.0, 185.0, 194.0, 204.0, 215.0, 227.0, 238.0, 251.0, 264.0, 278.0, 293.0,
            308.0, 324.0, 341.0, 359.0, 378.0, 398.0, 419.0, 441.0, 464.0, 489.0,
        ]
        .to_vec();
        // A parabolic F2 layer: peak 1.2e12 at 330 km, semi-thickness 90 km.
        let para: Vec<f64> = alt
            .iter()
            .map(|&h| {
                let x: f64 = (330.0 - h) / 90.0;
                1.2e12 * (1.0 - x * x).max(0.02)
            })
            .collect();
        let (nm, hm, ym) = f2_peak(&alt, &para).unwrap();
        assert!((hm - 330.0).abs() < 8.0, "hmF2 {hm}");
        assert!((plasma_mhz(nm) - 9.84).abs() < 0.3, "foF2 {}", plasma_mhz(nm));
        assert!((ym.unwrap() - 90.0).abs() < 10.0, "ymF2 {ym:?}");
        // Still rising at the top level: the peak is above what was read.
        let rising: Vec<f64> = alt.iter().map(|&h| 1e9 * h).collect();
        assert!(f2_peak(&alt, &rising).is_none());
    }

    #[test]
    fn f1_needs_daylight_and_room_under_f2() {
        assert!(f1_kept(190.0, Some(330.0), 40.0));
        assert!(f1_kept(190.0, None, 40.0));
        // Sun down.
        assert!(!f1_kept(190.0, Some(330.0), 95.0));
        // Too close to (or at) the F2 peak: the F2 peak itself.
        assert!(!f1_kept(235.0, Some(250.0), 40.0));
        assert!(!f1_kept(240.0, Some(240.0), 40.0));
        assert!(f1_kept(220.0, Some(250.0), 40.0));
    }

    #[test]
    fn hourly_grid_nowcast_and_next_five_minute_map_share_one_profile() {
        let hour = Candidate {
            url: "https://example.invalid/wrs.t12z.ipe05.20261214_150000.nc".into(),
            run: Run::Wrs,
            cycle: t("20261214_120000"),
            valid: t("20261214_150000"),
        };
        let mut cache = Cache::default();
        let layout = Layout {
            file_len: 0,
            lon: vec![0., 180.],
            lat: vec![-90., 90.],
            alt: vec![90., 100., 110., 120., 200., 300., 1000.],
            n_levels: 6,
            ions: vec![],
        };
        let density = Density {
            valid: hour.valid,
            label: hour.label(),
            heights: layout.alt.clone(),
            levels: [1e9, 2e10, 1e11, 2e10, 5e11, 1e12, 1e10]
                .into_iter()
                .map(|n| LatLonGrid {
                    nlat: 2,
                    nlon: 2,
                    lat0: -90.,
                    dlat: 180.,
                    lon0: 0.,
                    dlon: 180.,
                    values: vec![n; 4],
                })
                .collect(),
        };
        let cached = CachedProfile::now(&layout, density);
        let original = cached.density.clone().unwrap();
        cache.profiles.insert(profile_url(&hour).0, cached);
        cache.layout = Some(layout);
        for minute in [0, 5] {
            let mut now = hour.clone();
            now.valid += Duration::minutes(minute);
            now.url = format!(
                "https://example.invalid/wrs.t12z.ipe05.{}.nc",
                now.valid.format("%Y%m%d_%H%M%S")
            );
            let mut file = ncload::load_bytes(
                include_bytes!("../tests/data/wrs.t12z.ipe05.20261214_151500.nc"),
                "map.nc",
            )
            .unwrap();
            file.valid = Some(now.valid);
            cache.maps.insert(now.url.clone(), Arc::new(file));
            let sel = Selection {
                now,
                hours: vec![hour.clone()],
            };
            let out = cache
                .refresh(sel, "NOMADS", vec![], |_| panic!("cache miss"))
                .unwrap();
            assert_eq!(out.now_cycle, hour.cycle);
            assert_eq!(out.now.init, Some(t("20261214_150000")));
            let p = out.profiles.unwrap();
            assert!(Arc::ptr_eq(p.density.as_ref().unwrap(), &original));
            let maps = p.now.as_ref().unwrap();
            assert!(Arc::ptr_eq(maps, &p.hours[0]));
            assert_eq!(maps.valid, original.valid);
            assert_eq!(
                maps.fo_e.values[0],
                plasma_mhz(original.levels[2].values[0] as f64)
            );
        }
    }

    #[test]
    fn profile_urls_follow_the_ten_minute_cadence() {
        let c = Candidate {
            url: "https://x/prod/wrs.20261214/12/wrs.t12z.ipe05.20261214_151500.nc".into(),
            run: Run::Wrs,
            cycle: t("20261214_120000"),
            valid: t("20261214_151500"),
        };
        let (u, v) = profile_url(&c);
        assert_eq!(
            u,
            "https://x/prod/wrs.20261214/12/wrs.t12z.ipe10.20261214_151000.nc"
        );
        assert_eq!(v, t("20261214_151000"));
    }

    /// Live check of one ipe10 profile set; `cargo test -- --ignored profiles_live --nocapture`.
    #[test]
    #[ignore]
    fn profiles_live() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let now = Utc::now();
        let cands = discover_nomads(now).unwrap();
        let sel = select(&cands, now).unwrap();
        let (url, valid) = profile_url(&sel.now);
        let t0 = std::time::Instant::now();
        let (density, layout) = density::fetch(&url, valid, sel.now.label(), &[]).unwrap();
        println!(
            "layout: {} levels to 500 km of {}, ions at {:?}",
            layout.n_levels,
            layout.alt.len(),
            layout.ions.iter().map(|i| i.1).collect::<Vec<_>>()
        );
        let p = CachedProfile::now(&layout, density).maps;
        println!(
            "fetched in {:.1} s; valid {}",
            t0.elapsed().as_secs_f64(),
            p.valid
        );
        for (lat, lon, name) in [
            (39.4f32, -76.7f32, "Maryland"),
            (0.0, -100.0, "equator noon side"),
            (0.0, 80.0, "equator night side"),
            (60.0, 10.0, "Norway"),
        ] {
            println!(
                "{name}: foE {:.2} MHz at {:.0} km, foF1 {:.2} at {:.0} km, ymF2 {:.0} km",
                p.fo_e.sample(lat, lon),
                p.hm_e.sample(lat, lon),
                p.fo_f1.sample(lat, lon),
                p.hm_f1.sample(lat, lon),
                p.ym_f2.sample(lat, lon),
            );
        }
        let n_f1 = p.fo_f1.values.iter().filter(|v| v.is_finite()).count();
        println!("cells with an F1 ledge: {n_f1} of {}", p.fo_f1.values.len());
        let mut ym: Vec<f32> = p.ym_f2.values.iter().copied().filter(|v| v.is_finite()).collect();
        ym.sort_by(|a, b| a.total_cmp(b));
        println!(
            "cells with an F2 thickness: {} of {}; 10/50/90 %: {:.0} {:.0} {:.0} km",
            ym.len(),
            p.ym_f2.values.len(),
            ym[ym.len() / 10],
            ym[ym.len() / 2],
            ym[ym.len() * 9 / 10]
        );
        assert!(p.fo_e.values.iter().all(|v| v.is_finite()));
    }

    /// Live check against NOMADS; run with `cargo test -- --ignored wamipe`.
    #[test]
    #[ignore]
    fn nomads_live() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let now = Utc::now();
        let cands = discover_nomads(now).unwrap();
        let sel = select(&cands, now).unwrap();
        println!(
            "now: {} valid {} ({} candidates, {} hours)",
            sel.now.url,
            sel.now.valid,
            cands.len(),
            sel.hours.len()
        );
        let f = download(&sel.now).unwrap();
        assert!(f.tec.is_some() && f.fof2.is_some() && f.hmf2.is_some());
        assert_eq!(f.valid, Some(sel.now.valid));
    }
}
