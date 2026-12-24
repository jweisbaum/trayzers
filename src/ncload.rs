//! Load ionospheric model output (WAM-IPE or any similar NetCDF /
//! HDF5 product) into lat/lon grids the app can draw and calibrate against.
//!
//! The file is identified by its magic number and read with the pure-Rust
//! classic-NetCDF or HDF5 reader. Latitude and longitude coordinates are
//! found by name or by their `units`; data variables are matched by name:
//! total electron content (`tec`), peak density (`nmf2`, converted to foF2),
//! `fof2` and `hmf2`. A three-dimensional electron density with a height
//! coordinate yields NmF2 and hmF2 from the profile maximum. The last time
//! step is used.

use crate::hdf5::{AttrValue, Hdf5};
use crate::netcdf3::NetCdf3;
use crate::realtime::LatLonGrid;
use chrono::{DateTime, Utc};
use std::collections::HashMap;

pub struct IonoFile {
    pub variables: Vec<String>,
    pub tec: Option<LatLonGrid>,
    pub fof2: Option<LatLonGrid>,
    pub hmf2: Option<LatLonGrid>,
    pub notes: Vec<String>,
    /// Time the grids are valid for: WAM-IPE's `fcst_date` attribute or the
    /// last value of a `time` variable counted in seconds since 1970.
    pub valid: Option<DateTime<Utc>>,
    /// UTC initialization time from the original NetCDF/HDF attributes.
    pub init: Option<DateTime<Utc>>,
    /// Run label (`run_type` and `init_date` attributes), when present.
    pub run: Option<String>,
}

/// A variable read from either container.
struct VarData {
    name: String,
    dims: Vec<usize>,
    attrs: HashMap<String, AttrValue>,
    values: Vec<f64>,
}

fn lower(s: &str) -> String {
    s.to_lowercase()
}

type Attrs = HashMap<String, AttrValue>;

fn read_all(bytes: &[u8]) -> Result<(&'static str, Attrs, Vec<VarData>), String> {
    if NetCdf3::is_netcdf3(bytes) {
        let nc = NetCdf3::parse(bytes)?;
        let mut vars = Vec::new();
        for v in &nc.vars {
            let values = nc.read_f64(v)?;
            vars.push(VarData {
                name: v.name.clone(),
                dims: nc.shape(v),
                attrs: v.attrs.clone(),
                values,
            });
        }
        Ok(("NetCDF classic", nc.attrs.clone(), vars))
    } else if Hdf5::is_hdf5(bytes) {
        let h = Hdf5::open(bytes)?;
        let attrs = h.root_attrs().unwrap_or_default();
        let mut vars = Vec::new();
        for e in h.list()? {
            if e.is_group {
                continue;
            }
            let ds = match h.dataset(&e.path) {
                Ok(d) => d,
                Err(_) => continue,
            };
            // Skip NetCDF-4 dimension scales that are only placeholders and huge 4-D fields we cannot use.
            if ds.shape.iter().product::<u64>() > 200_000_000 {
                continue;
            }
            let values = match h.read_f64(&ds) {
                Ok(v) => v,
                Err(_) => continue,
            };
            vars.push(VarData {
                name: e.path.trim_start_matches('/').to_owned(),
                dims: ds.shape.iter().map(|&d| d as usize).collect(),
                attrs: ds.attrs,
                values,
            });
        }
        Ok(("NetCDF-4 / HDF5", attrs, vars))
    } else {
        Err("not a NetCDF or HDF5 file".into())
    }
}

/// `YYYYMMDD_HHMMSS` (WAM-IPE attributes) → time.
fn parse_stamp(s: &str) -> Option<DateTime<Utc>> {
    crate::wamipe::parse_stamp(s.trim())
}

/// The valid time of the last step: WAM-IPE's `fcst_date`, else a `time`
/// coordinate counted in seconds since 1970.
fn valid_time(attrs: &Attrs, vars: &[VarData]) -> Option<DateTime<Utc>> {
    if let Some(t) = attrs
        .get("fcst_date")
        .and_then(AttrValue::as_text)
        .and_then(parse_stamp)
    {
        return Some(t);
    }
    let time = vars
        .iter()
        .find(|v| lower(&v.name) == "time" && v.dims.len() == 1 && !v.values.is_empty())?;
    let units = time
        .attrs
        .get("units")
        .and_then(AttrValue::as_text)
        .map(lower)
        .unwrap_or_default();
    let last = *time.values.last()?;
    if !last.is_finite() {
        return None;
    }
    if units.starts_with("seconds since 1970") {
        DateTime::<Utc>::from_timestamp(last as i64, 0)
    } else {
        None
    }
}

fn run_label(attrs: &Attrs) -> Option<String> {
    let run = attrs
        .get("run_type")
        .and_then(AttrValue::as_text)?
        .trim()
        .to_owned();
    let init = attrs
        .get("init_date")
        .and_then(AttrValue::as_text)
        .and_then(parse_stamp);
    Some(match init {
        Some(t) => format!("{run} init {}", t.format("%d %b %H:%M")),
        None => run,
    })
}

fn find_coord<'a>(vars: &'a [VarData], names: &[&str], unit_hint: &str) -> Option<&'a VarData> {
    vars.iter()
        .filter(|v| v.dims.len() == 1 && v.values.len() >= 2)
        .find(|v| {
            let n = lower(v.name.rsplit('/').next().unwrap_or(&v.name));
            names.contains(&n.as_str())
                || v.attrs
                    .get("units")
                    .and_then(AttrValue::as_text)
                    .is_some_and(|u| lower(u).starts_with(unit_hint))
        })
}

/// Build a grid from a (lat, lon) or (lon, lat) slab, flipping to ascending latitude.
fn grid_from(slab: &[f64], lat: &[f64], lon: &[f64], lat_first: bool) -> Option<LatLonGrid> {
    let (nlat, nlon) = (lat.len(), lon.len());
    if slab.len() != nlat * nlon || nlat < 2 || nlon < 2 {
        return None;
    }
    let dlat = (lat[nlat - 1] - lat[0]) / (nlat - 1) as f64;
    let dlon = (lon[nlon - 1] - lon[0]) / (nlon - 1) as f64;
    if dlat == 0.0 || dlon == 0.0 {
        return None;
    }
    let mut values = vec![f32::NAN; nlat * nlon];
    for i in 0..nlat {
        for j in 0..nlon {
            let v = if lat_first {
                slab[i * nlon + j]
            } else {
                slab[j * nlat + i]
            };
            let row = if dlat > 0.0 { i } else { nlat - 1 - i };
            values[row * nlon + j] = v as f32;
        }
    }
    let (lat0, step) = if dlat > 0.0 {
        (lat[0], dlat)
    } else {
        (lat[nlat - 1], -dlat)
    };
    let (lon0, dlon_abs, values) = if dlon > 0.0 {
        (lon[0], dlon, values)
    } else {
        // Reverse longitude order too.
        let mut rev = vec![f32::NAN; nlat * nlon];
        for i in 0..nlat {
            for j in 0..nlon {
                rev[i * nlon + j] = values[i * nlon + (nlon - 1 - j)];
            }
        }
        (lon[nlon - 1], -dlon, rev)
    };
    Some(LatLonGrid {
        nlat,
        nlon,
        lat0,
        dlat: step,
        lon0,
        dlon: dlon_abs,
        values,
    })
}

/// The last (lat, lon) slab of a variable whose trailing dimensions match the coordinates.
fn last_slab(v: &VarData, nlat: usize, nlon: usize) -> Option<(&[f64], bool)> {
    let d = &v.dims;
    if d.len() < 2 {
        return None;
    }
    let (a, b) = (d[d.len() - 2], d[d.len() - 1]);
    let lat_first = if a == nlat && b == nlon {
        true
    } else if a == nlon && b == nlat {
        false
    } else {
        return None;
    };
    let n = nlat * nlon;
    if v.values.len() < n {
        return None;
    }
    // Leading dims: take the last index of each (last time step, last level).
    Some((&v.values[v.values.len() - n..], lat_first))
}

pub fn load_bytes(bytes: &[u8], source: &str) -> Result<IonoFile, String> {
    let (container, attrs, vars) = read_all(bytes).map_err(|e| format!("{source}: {e}"))?;
    let title = attrs
        .get("title")
        .and_then(AttrValue::as_text)
        .unwrap_or("")
        .to_owned();
    let mut notes = vec![if title.is_empty() {
        container.to_owned()
    } else {
        format!("{container}, \"{title}\"")
    }];
    let lat = find_coord(
        &vars,
        &["lat", "latitude", "glat", "geo_lat", "lats"],
        "degrees_north",
    )
    .ok_or("no latitude coordinate found")?;
    let lon = find_coord(
        &vars,
        &["lon", "longitude", "glon", "geo_lon", "lons"],
        "degrees_east",
    )
    .ok_or("no longitude coordinate found")?;
    let (nlat, nlon) = (lat.values.len(), lon.values.len());
    let mut out = IonoFile {
        variables: vars
            .iter()
            .map(|v| format!("{} {:?}", v.name, v.dims))
            .collect(),
        tec: None,
        fof2: None,
        hmf2: None,
        notes: Vec::new(),
        valid: valid_time(&attrs, &vars),
        init: attrs.get("init_date").and_then(AttrValue::as_text).and_then(parse_stamp),
        run: run_label(&attrs),
    };
    let height = find_coord(
        &vars,
        &["height", "hlevs", "alt", "altitude", "z", "lev", "level"],
        "km",
    );
    for v in &vars {
        let name = lower(v.name.rsplit('/').next().unwrap_or(&v.name));
        let units = v
            .attrs
            .get("units")
            .and_then(AttrValue::as_text)
            .map(lower)
            .unwrap_or_default();
        if name.contains("tec") && out.tec.is_none() {
            if let Some((slab, lf)) = last_slab(v, nlat, nlon) {
                out.tec = grid_from(slab, &lat.values, &lon.values, lf);
                notes.push(format!("TEC from {}", v.name));
            }
        } else if name.contains("nmf2") && out.fof2.is_none() {
            if let Some((slab, lf)) = last_slab(v, nlat, nlon) {
                let per_m3 = if units.contains("cm") { 1e6 } else { 1.0 };
                let fo: Vec<f64> = slab
                    .iter()
                    .map(|n| {
                        if n.is_finite() && *n > 0.0 {
                            (n * per_m3 / 1.24e10).sqrt()
                        } else {
                            f64::NAN
                        }
                    })
                    .collect();
                out.fof2 = grid_from(&fo, &lat.values, &lon.values, lf);
                notes.push(format!("foF2 from {} (√(N/1.24e10))", v.name));
            }
        } else if name.contains("fof2") && out.fof2.is_none() {
            if let Some((slab, lf)) = last_slab(v, nlat, nlon) {
                out.fof2 = grid_from(slab, &lat.values, &lon.values, lf);
                notes.push(format!("foF2 from {}", v.name));
            }
        } else if name.contains("hmf2") && out.hmf2.is_none() {
            if let Some((slab, lf)) = last_slab(v, nlat, nlon) {
                let km: Vec<f64> = slab
                    .iter()
                    .map(|h| if units == "m" { h / 1000.0 } else { *h })
                    .collect();
                out.hmf2 = grid_from(&km, &lat.values, &lon.values, lf);
                notes.push(format!("hmF2 from {}", v.name));
            }
        } else if (name.contains("electron")
            || name == "ne"
            || name == "dene"
            || name.contains("e_density"))
            && out.fof2.is_none()
        {
            // 3-D density: (…, height, lat, lon) → peak and its height.
            if let Some(h) = height {
                let nh = h.values.len();
                let d = &v.dims;
                if d.len() >= 3
                    && d[d.len() - 3] == nh
                    && d[d.len() - 2] == nlat
                    && d[d.len() - 1] == nlon
                    && v.values.len() >= nh * nlat * nlon
                {
                    let base = v.values.len() - nh * nlat * nlon;
                    let per_m3 = if units.contains("cm") { 1e6 } else { 1.0 };
                    let mut fo = vec![f64::NAN; nlat * nlon];
                    let mut hm = vec![f64::NAN; nlat * nlon];
                    for i in 0..nlat {
                        for j in 0..nlon {
                            let mut best = f64::NEG_INFINITY;
                            let mut best_h = f64::NAN;
                            for k in 0..nh {
                                let n = v.values[base + (k * nlat + i) * nlon + j];
                                if n.is_finite() && n > best {
                                    best = n;
                                    best_h = h.values[k];
                                }
                            }
                            if best > 0.0 {
                                fo[i * nlon + j] = (best * per_m3 / 1.24e10).sqrt();
                                hm[i * nlon + j] =
                                    if h.attrs.get("units").and_then(AttrValue::as_text)
                                        == Some("m")
                                    {
                                        best_h / 1000.0
                                    } else {
                                        best_h
                                    };
                            }
                        }
                    }
                    out.fof2 = grid_from(&fo, &lat.values, &lon.values, true);
                    out.hmf2 = grid_from(&hm, &lat.values, &lon.values, true);
                    notes.push(format!("foF2 and hmF2 from the peak of {}", v.name));
                }
            }
        }
    }
    if out.tec.is_none() && out.fof2.is_none() && out.hmf2.is_none() {
        return Err(format!("no TEC, NmF2, foF2, hmF2 or electron density variable on a {nlat}×{nlon} grid; variables: {}", out.variables.join(", ")));
    }
    out.notes = notes;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_synthetic_hdf5_fields() {
        let f = load_bytes(include_bytes!("../tests/data/h5_latest.h5"), "h5_latest").unwrap();
        assert_eq!(f.notes[0], "NetCDF-4 / HDF5, \"synthetic ipe\"");
        let tec = f.tec.as_ref().expect("tec grid");
        assert_eq!((tec.nlat, tec.nlon), (7, 6));
        // Last time step: 100 + i*10 + j
        assert!((tec.sample(-90.0, -180.0) - 100.0).abs() < 1e-4);
        assert!((tec.sample(90.0, 120.0) - 165.0).abs() < 1e-4);
        let fo = f.fof2.as_ref().expect("foF2 from NmF2");
        // NmF2 = ((100+i*10+j) * 1e10 * 2 + 1) at the last step
        let n = ((134f32 * 1e10f32) as f64) * 2.0 + 1.0;
        assert!((fo.sample(0.0, 60.0) as f64 - (n / 1.24e10).sqrt()).abs() < 1e-3);
        assert!(f
            .hmf2
            .as_ref()
            .is_some_and(|h| (h.sample(0.0, 0.0) - 300.0).abs() < 1e-4));
    }

    /// A real NOMADS `ipe05` file (real-time run, 12z cycle, valid 15:15 UT);
    /// reference values from `ncdump`.
    #[test]
    fn loads_wam_ipe_ipe05() {
        let f = load_bytes(
            include_bytes!("../tests/data/wrs.t12z.ipe05.20261214_151500.nc"),
            "ipe05",
        )
        .unwrap();
        assert_eq!(f.notes[0], "NetCDF classic");
        assert_eq!(f.init.unwrap().to_rfc3339(), "2026-12-14T15:00:00+00:00");
        assert_eq!(f.valid.unwrap().to_rfc3339(), "2026-12-14T15:15:00+00:00");
        assert_eq!(f.run.as_deref(), Some("wrs init 14 Dec 15:00"));
        let tec = f.tec.as_ref().unwrap();
        assert_eq!((tec.nlat, tec.nlon), (91, 90));
        assert_eq!(
            (tec.lat0, tec.dlat, tec.lon0, tec.dlon),
            (-90.0, 2.0, 0.0, 4.0)
        );
        assert!((tec.sample(0.0, 0.0) - 45.75668).abs() < 1e-3);
        assert!((tec.sample(-90.0, 0.0) - 9.650604).abs() < 1e-3);
        let hm = f.hmf2.as_ref().unwrap();
        assert!((hm.sample(0.0, 0.0) - 438.8186).abs() < 1e-2);
        let fo = f.fof2.as_ref().unwrap();
        // NmF2 = 1.323599e12 m⁻³ → foF2 = √(N / 1.24e10)
        assert!((fo.sample(0.0, 0.0) as f64 - (1.323599e12f64 / 1.24e10).sqrt()).abs() < 1e-2);
        // Longitude wraps: 358° lies between the 356° and 0° columns.
        let w = tec.sample(0.0, 358.0);
        assert!((w - 0.5 * (tec.sample(0.0, 356.0) + tec.sample(0.0, 0.0))).abs() < 1e-3);
    }
}
