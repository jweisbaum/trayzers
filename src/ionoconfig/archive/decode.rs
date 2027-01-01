use super::*;
use crate::{netcdf3::NetCdf3, realtime::LatLonGrid};
use chrono::Timelike;
use std::{
    io::{Read, Write},
    time::Duration,
};

type Result<T, E = String> = std::result::Result<T, E>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) fn prepare(
    dir: tempfile::TempDir,
    mut request: Selection,
    local: Option<PathBuf>,
    progress: &Progress,
) -> Result<Prepared> {
    let source = request.source;
    let raw = dir.path().join(source.raw_name());
    let imported = local.is_some();
    if let Some(path) = local {
        progress.show("Copying original file…");
        if source == Source::Icon {
            // An already archived day can supply another epoch without a second transfer.
            fs::hard_link(&path, &raw).map_err(err)?;
        } else {
            if fs::metadata(&path).map_err(err)?.len() > 512 << 20 {
                return Err("Unexpected input size.".into());
            }
            fs::copy(path, &raw).map_err(err)?;
        }
    } else {
        download(&request, &raw, progress)?;
    }
    progress.checkpoint()?;
    progress.show("Reading full density grid…");
    let density = match source {
        Source::Icon => icon(&raw, &request, progress)?,
        Source::Gis => {
            // TACC fileFormats_trops/GIS.xml. The NetCDF itself omits
            // coordinate variables and stores Ne in 10^5 electrons/cm³.
            let bytes = fs::read(raw.as_path()).map_err(err)?;
            gis_grid(&NetCdf3::parse(&bytes)?, &request)?
        }
        Source::Wam => {
            let data = fs::read(&raw).map_err(err)?;
            let nc = NetCdf3::parse(&data)?;
            if imported {
                request.valid = nc
                    .attrs
                    .get("fcst_date")
                    .and_then(|s| s.as_text())
                    .and_then(crate::wamipe::parse_stamp)
                    .ok_or("Missing ipe10 valid time.")?;
            }
            // Verify the entire file, including variables after the ions.
            for v in &nc.vars {
                let end = nc
                    .shape(v)
                    .iter()
                    .try_fold(crate::netcdf3::type_size(v.nc_type)?, |n, &k| {
                        n.checked_mul(k)
                    })
                    .and_then(|n| v.begin().checked_add(n as u64));
                if !end.is_some_and(|e| e <= data.len() as u64) {
                    return Err("Incomplete WAM-IPE file.".into());
                }
            }
            Density::decode(&data, request.valid, request.label)?
        }
    };
    progress.checkpoint()?;
    validate(&density)?;
    let snapshot = Arc::new(Snapshot {
        source,
        density,
        origin: request.url,
        bytes: fs::metadata(&raw).map_err(err)?.len(),
    });
    progress.show("Saving grid and source metadata…");
    storage::write(dir.path(), &snapshot).map_err(err)?;
    Ok(Prepared { dir, snapshot })
}

fn download(s: &Selection, path: &Path, p: &Progress) -> Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .user_agent("Trayzers/0.1")
        .build()
        .into();
    let client = crate::priority::http(agent)?;
    let mut response = client
        .get(&s.url)
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(err)?;
    let total = response.body().content_length();
    let max = if s.source == Source::Icon {
        12u64 << 30
    } else {
        512 << 20
    };
    if total.is_some_and(|n| n > max) {
        return Err("Unexpected archive file size.".into());
    }
    let mut input = response.body_mut().as_reader();
    let mut out = fs::File::create(path).map_err(err)?;
    let mut buf = vec![0; 1 << 20];
    let mut count = 0;
    let end = total
        .map(|n| format!(" of {:.1} MB", n as f64 / 1e6))
        .unwrap_or_default();
    loop {
        p.checkpoint()?;
        let n = input.read(&mut buf).map_err(err)?;
        p.checkpoint()?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > max {
            return Err("Unexpected archive file size.".into());
        }
        out.write_all(&buf[..n]).map_err(err)?;
        p.show(format!("Downloaded {:.1} MB{end}", count as f64 / 1e6));
    }
    if count == 0 || total.is_some_and(|n| n != count) {
        return Err("Incomplete archive response.".into());
    }
    out.flush().map_err(err)
}

fn axis(start: f64, step: f64, count: usize) -> Vec<f64> {
    (0..count).map(|i| start + step * i as f64).collect()
}
fn coord(nc: &NetCdf3, name: &str) -> Result<Vec<f64>> {
    let v = nc
        .var(name)
        .ok_or_else(|| format!("Missing coordinate {name}."))?;
    if !matches!(nc.shape(v).as_slice(), [2..=4096]) {
        return Err("Invalid coordinate vector.".into());
    }
    nc.read_f64(v)
}

fn gis_grid(nc: &NetCdf3, s: &Selection) -> Result<Density> {
    let heights = axis(0., 20., 51);
    let (nlat, nlon) = (73, 72);
    let v = nc.var("Ne").ok_or("No Ne variable in the selected file.")?;
    if nc.dim_names(v) != ["nalt", "nlat", "nlon"] || nc.shape(v) != [heights.len(), nlat, nlon] {
        return Err("Unexpected archived density grid shape.".into());
    }
    let levels = nc
        .read_f64(v)?
        .chunks_exact(nlat * nlon)
        .map(|slab| LatLonGrid {
            nlat,
            nlon,
            lat0: -90.,
            lon0: -180.,
            dlat: 180. / (nlat - 1) as f64,
            dlon: 360. / nlon as f64,
            values: slab.iter().map(|&v| (v * 1e11) as f32).collect(),
        })
        .collect();
    Ok(Density {
        valid: s.valid,
        label: s.label.clone(),
        heights,
        levels,
    })
}

pub(super) fn validate(d: &Density) -> Result<()> {
    let g = d.levels.first().ok_or("No density levels.")?;
    if d.heights.len() != d.levels.len()
        || d.heights.len() < 3
        || d.heights[0] < 0.
        || !d
            .heights
            .windows(2)
            .all(|w| w[0].is_finite() && w[1].is_finite() && w[1] > w[0])
        || g.nlat < 2
        || g.nlon < 2
        || !g.lon0.is_finite()
        || (g.lat0 + 90.).abs() > 1e-3
        || (g.dlat * (g.nlat - 1) as f64 - 180.).abs() > 1e-3
        || (g.dlon * g.nlon as f64 - 360.).abs() > 1e-3
    {
        return Err("Invalid or incomplete geographic grid.".into());
    }
    let mut covered = vec![false; g.nlat * g.nlon];
    for l in &d.levels {
        if l.values.len() != covered.len() {
            return Err("Incomplete density layer.".into());
        }
        for (seen, &v) in covered.iter_mut().zip(&l.values) {
            if !(0.0..1e20).contains(&v) {
                return Err("Archive includes invalid density samples.".into());
            }
            *seen |= v > 0.;
        }
    }
    if !covered.iter().all(|&v| v) {
        return Err("Archive includes empty density columns.".into());
    }
    Ok(())
}

// Read a single hourly slab from the regular geographic I-2 member. Keep
// the entire original ZIP, including field-aligned I-0 and magnetic I-1.
// Stream past other records to bound memory and check the member's CRC.
fn icon(path: &Path, s: &Selection, p: &Progress) -> Result<Density> {
    let mut zip = zip::ZipArchive::new(io::BufReader::new(fs::File::open(path).map_err(err)?))
        .map_err(err)?;
    let find = |i| {
        let prefix = format!("ICON_L4-4_SAMI3_I-{i}_{}_", s.valid.date_naive());
        zip.file_names()
            .find(|n| n.starts_with(&prefix) && n.ends_with(".NC"))
            .map(str::to_owned)
            .ok_or_else(|| format!("Missing ICON I-{i} for the requested day."))
    };
    find(0)?;
    find(1)?;
    let name = find(2)?;
    let mut file = zip.by_name(&name).map_err(err)?;
    let size = file.size();
    if size > 4 << 30 {
        return Err("Unexpected ICON grid size.".into());
    }
    let mut head = vec![0; 65536];
    file.read_exact(&mut head).map_err(err)?;
    let nc = NetCdf3::parse(&head)?;
    let heights = coord(&nc, "alt_2")?;
    let lat = coord(&nc, "lat_2")?;
    let lon = coord(&nc, "lon_2")?;
    let v = nc.var("dene_2").ok_or("Missing ICON dene_2.")?;
    let time = nc.var("time").ok_or("Missing ICON time.")?;
    if nc.shape(v) != [25, 144, 100, 90]
        || nc.dim_names(v) != ["nt", "nl", "ny", "nx"]
        || nc.shape(time) != [25]
        || v.nc_type != 5
        || time.nc_type != 5
        || v.attrs.get("units").and_then(|a| a.as_text()) != Some("cm-3")
        || heights.len() != 100
        || lat.len() != 90
        || lon.len() != 144
        || lat
            .iter()
            .zip(axis(-90., 180. / 89., 90))
            .any(|(a, b)| (a - b).abs() > 1e-3)
        || lon != axis(0., 2.5, 144)
    {
        return Err("Unexpected ICON geographic coordinates or density units.".into());
    }
    let offset = (s.valid.hour() as u64)
        .checked_mul(nc.record_size as u64)
        .ok_or("Bad record stride.")?;
    let mut raw = vec![0; 144 * 100 * 90 * 4];
    let mut stamp = [0; 4];
    let mut pos = head.len() as u64;
    let mut buf = vec![0; 1 << 20];
    for (start, dst) in [
        (v.begin(), raw.as_mut_slice()),
        (time.begin(), stamp.as_mut_slice()),
    ] {
        let target = start.checked_add(offset).ok_or("Bad record offset.")?;
        if target < pos || target > size {
            return Err("Bad ICON time record.".into());
        }
        let mut filled = 0;
        while filled < dst.len() {
            p.checkpoint()?;
            if pos < target {
                let n = (target - pos).min(buf.len() as u64) as usize;
                file.read_exact(&mut buf[..n]).map_err(err)?;
                pos += n as u64;
            } else {
                let n = file.read(&mut dst[filled..]).map_err(err)?;
                if n == 0 {
                    return Err("Truncated ICON field.".into());
                }
                filled += n;
                pos += n as u64;
            }
            p.show(format!(
                "Reading ICON geographic record · {}%",
                pos * 100 / size
            ));
        }
    }
    // The time variable is in simulated hours, typically a few seconds
    // short of the published UTC hour due to solver stepping.
    let actual = f32::from_be_bytes(stamp);
    if !actual.is_finite() || (actual - s.valid.hour() as f32).abs() > 0.01 {
        return Err("ICON time record mismatch.".into());
    }
    loop {
        p.checkpoint()?;
        let n = file.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        pos += n as u64;
        p.show(format!("Checking ICON I-2 · {}%", pos * 100 / size));
    }
    if pos != size {
        return Err("Incomplete ICON member.".into());
    }
    let ne = nc.decode_raw(v, &raw)?;
    let levels = (0..100)
        .map(|k| {
            let mut values = vec![0.; 90 * 144];
            for j in 0..144 {
                for i in 0..90 {
                    values[i * 144 + j] = (ne[(j * 100 + k) * 90 + i] * 1e6) as f32;
                }
            }
            LatLonGrid {
                nlat: 90,
                nlon: 144,
                lat0: lat[0],
                lon0: lon[0],
                dlat: 180. / 89.,
                dlon: 2.5,
                values,
            }
        })
        .collect();
    Ok(Density {
        valid: s.valid,
        label: s.label.clone(),
        heights,
        levels,
    })
}
