//! The shared WAM-IPE nowcast. The feed reads the full ion-density block
//! once, reusing any lower levels already obtained for an hourly forecast.
use super::{parse_stamp, Layout};
use crate::netcdf3::{type_size, NetCdf3};
use crate::realtime::{self, LatLonGrid};
use chrono::{DateTime, Utc};

// ipe10 publishes these seven singly charged species, including the light
// ions important in the topside. Quasi-neutrality gives Ne from their sum.
const IONS: [&str; 7] = [
    "O_plus_density",
    "H_plus_density",
    "He_plus_density",
    "N_plus_density",
    "NO_plus_density",
    "O2_plus_density",
    "N2_plus_density",
];

pub struct Density {
    pub valid: DateTime<Utc>,
    pub label: String,
    /// Native, nonuniform WAM-IPE heights in km.
    pub heights: Vec<f64>,
    /// One latitude/longitude grid of electrons per cubic metre per height.
    pub levels: Vec<LatLonGrid>,
}

/// An hourly slab in the original NetCDF encoding and its file offset.
pub(super) struct Chunk {
    pub(super) start: u64,
    pub(super) bytes: Vec<u8>,
}

pub(super) fn fetch(
    url: &str,
    valid: DateTime<Utc>,
    label: String,
    cached: &[Chunk],
) -> Result<(Density, Layout), String> {
    let (bytes, total) = download(cached, |ranges, limit| {
        realtime::get_ranges(url, ranges, limit)
    })?;
    let layout = Layout::from_head(&bytes, total)?;
    Ok((Density::decode(&bytes, valid, label)?, layout))
}

/// Read the header, then fill just the holes up to the end of the ion
/// variables. Temperature and velocity fields follow them and are unused.
fn download(
    cached: &[Chunk],
    mut get: impl FnMut(&[(u64, u64)], u64) -> Result<(Vec<Vec<u8>>, Option<u64>), String>,
) -> Result<(Vec<u8>, u64), String> {
    let mut chunks: Vec<_> = cached.iter().collect();
    chunks.sort_unstable_by_key(|c| c.start);
    // The first ion slab normally begins inside the initial 64 KiB.
    let prefix = chunks.first().map_or(65_536, |c| c.start.min(65_536));
    if prefix == 0 {
        return Err("Invalid WAM-IPE slab offset".into());
    }
    let (mut parts, total) = get(&[(0, prefix - 1)], 1 << 20)?;
    let total = total.ok_or("Missing WAM-IPE Content-Range")?;
    let mut bytes = parts.pop().ok_or("Empty WAM-IPE header")?;
    if bytes.len() as u64 != prefix.min(total) {
        return Err("Incomplete WAM-IPE header".into());
    }
    let nc = NetCdf3::parse(&bytes)?;
    let mut end = 0;
    for name in IONS {
        let v = nc
            .var(name)
            .ok_or_else(|| format!("WAM-IPE is missing {name}"))?;
        let len = nc
            .shape(v)
            .into_iter()
            .try_fold(type_size(v.nc_type)?, usize::checked_mul)
            .ok_or("Invalid WAM-IPE variable size")?;
        end = end.max(
            v.begin()
                .checked_add(len as u64)
                .ok_or("Invalid WAM-IPE offset")?,
        );
    }
    if end > 64 << 20 {
        return Err("WAM-IPE ion data exceed the download limit".into());
    }
    if end > total {
        return Err("Truncated WAM-IPE file".into());
    }
    let mut next = bytes.len() as u64;
    bytes.resize(end as usize, 0);
    let mut gaps = Vec::new();
    for chunk in chunks {
        if chunk.start < next || chunk.start > end || chunk.bytes.len() as u64 > end - chunk.start {
            return Err("Invalid cached WAM-IPE slab".into());
        }
        if next < chunk.start {
            gaps.push((next, chunk.start - 1));
        }
        next = chunk.start + chunk.bytes.len() as u64;
        bytes[chunk.start as usize..next as usize].copy_from_slice(&chunk.bytes);
    }
    if next < end {
        gaps.push((next, end - 1));
    }
    if !gaps.is_empty() {
        let (parts, length) = get(&gaps, 64 << 20)?;
        if length != Some(total) || parts.len() != gaps.len() {
            return Err("WAM-IPE density ranges do not match the file".into());
        }
        for ((a, b), part) in gaps.into_iter().zip(parts) {
            if part.len() as u64 != b - a + 1 {
                return Err("Incomplete WAM-IPE density block".into());
            }
            bytes[a as usize..=b as usize].copy_from_slice(&part);
        }
    }
    Ok((bytes, total))
}

impl Density {
    pub(crate) fn decode(
        bytes: &[u8],
        valid: DateTime<Utc>,
        label: String,
    ) -> Result<Self, String> {
        let nc = NetCdf3::parse(bytes)?;
        let forecast = nc
            .attrs
            .get("fcst_date")
            .and_then(|v| v.as_text())
            .and_then(parse_stamp);
        if forecast != Some(valid) {
            return Err("WAM-IPE profile time differs from the selected nowcast.".into());
        }
        let coord = |name: &str| {
            let v = nc
                .var(name)
                .ok_or_else(|| format!("WAM-IPE is missing {name}"))?;
            nc.read_f64(v)
        };
        let lat = coord("lat")?;
        let lon = coord("lon")?;
        let heights = coord("alt")?;
        let (nlat, nlon) = (lat.len(), lon.len());
        if nlat < 2 || nlon < 2 || heights.len() < 2 || !heights.windows(2).all(|w| w[0] < w[1]) {
            return Err("Unexpected WAM-IPE density grid.".into());
        }
        let cells = nlat * nlon;
        let mut ne = vec![0.; heights.len() * cells];
        for name in IONS {
            let v = nc
                .var(name)
                .ok_or_else(|| format!("WAM-IPE is missing {name}"))?;
            if nc.shape(v) != [heights.len(), nlat, nlon]
                || v.attrs.get("units").and_then(|u| u.as_text()) != Some("m-3")
            {
                return Err(format!("Unexpected WAM-IPE shape or units for {name}."));
            }
            // read_f64 handles packed data and declared fill values. Also
            // reject default NetCDF floating-point fill (~9.97e36).
            for (sum, n) in ne.iter_mut().zip(nc.read_f64(v)?) {
                if !(0.0..1e36).contains(&n) {
                    return Err(format!("WAM-IPE profile contains invalid {name} data."));
                }
                *sum += n;
            }
        }
        let levels = ne
            .chunks_exact(cells)
            .map(|row| LatLonGrid {
                nlat,
                nlon,
                lat0: lat[0],
                dlat: lat[1] - lat[0],
                lon0: lon[0],
                dlon: lon[1] - lon[0],
                values: row.iter().map(|&n| n as f32).collect(),
            })
            .collect();
        Ok(Self {
            valid,
            label,
            heights,
            levels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAMP: &str = "20261221_205000";

    /// Minimal 2 × 2 × 2 CDF-1 with all seven density variables. Give each
    /// species a different contribution, and change it with altitude.
    fn sample() -> Vec<u8> {
        fn words(b: &mut Vec<u8>, values: &[u32]) {
            b.extend(values.iter().flat_map(|n| n.to_be_bytes()));
        }
        fn text(b: &mut Vec<u8>, s: &str) {
            words(b, &[s.len() as u32]);
            b.extend(s.as_bytes());
            b.resize(b.len().next_multiple_of(4), 0);
        }
        fn attribute(b: &mut Vec<u8>, key: &str, value: &str) {
            words(b, &[12, 1]);
            text(b, key);
            words(b, &[2]);
            text(b, value);
        }

        let mut b = b"CDF\x01".to_vec();
        words(&mut b, &[0, 10, 3]);
        let axes = ["alt", "lat", "lon"];
        for name in axes {
            text(&mut b, name);
            words(&mut b, &[2]);
        }
        attribute(&mut b, "fcst_date", STAMP);
        words(&mut b, &[11, 10]);
        let mut starts = Vec::new();
        for (i, name) in axes.into_iter().chain(IONS).enumerate() {
            text(&mut b, name);
            if i < 3 {
                words(&mut b, &[1, i as u32, 0, 0, 5, 8]);
            } else {
                words(&mut b, &[3, 0, 1, 2]);
                attribute(&mut b, "units", "m-3");
                words(&mut b, &[5, 32]);
            }
            starts.push(b.len());
            words(&mut b, &[0]);
        }
        for (i, start) in starts.into_iter().enumerate() {
            let offset = b.len() as u32;
            b[start..start + 4].copy_from_slice(&offset.to_be_bytes());
            let n = (i as f32) - 2.;
            let values = match i {
                0 => vec![90., 1002.],
                1 => vec![-90., 90.],
                2 => vec![0., 180.],
                _ => [vec![n; 4], vec![n * 10.; 4]].concat(),
            };
            b.extend(values.iter().flat_map(|x| x.to_be_bytes()));
        }
        b
    }

    #[test]
    fn all_species_and_levels_are_used() {
        let valid = parse_stamp(STAMP).unwrap();
        let data = Density::decode(&sample(), valid, "wrs 12z".into()).unwrap();
        assert_eq!(data.heights, [90., 1002.]);
        assert_eq!(data.levels[0].values, [28.; 4]);
        assert_eq!(data.levels[1].values, [280.; 4]);
    }

    #[test]
    fn nowcast_fills_only_gaps_between_cached_hourly_slabs() {
        let file = sample();
        let nc = NetCdf3::parse(&file).unwrap();
        let mut reads = vec![0; file.len()];
        // The four lower slabs are not in file order, and the first starts
        // inside the default header request.
        let cached = [4, 0, 5, 3].map(|i| {
            let start = nc.var(IONS[i]).unwrap().begin() as usize;
            reads[start..start + 16].fill(1);
            Chunk {
                start: start as u64,
                bytes: file[start..start + 16].to_vec(),
            }
        });
        let mut requests = 0;
        let (bytes, total) = download(&cached, |ranges, _| {
            requests += 1;
            let mut parts = Vec::new();
            for &(a, b) in ranges {
                let span = a as usize..=b as usize;
                assert!(reads[span.clone()].iter().all(|&n| n == 0));
                reads[span.clone()].fill(1);
                parts.push(file[span].to_vec());
            }
            Ok((parts, Some(file.len() as u64)))
        })
        .unwrap();
        assert_eq!(requests, 2);
        assert_eq!(total as usize, file.len());
        assert_eq!(bytes, file);
        assert!(reads.iter().all(|&n| n == 1));
    }

    #[test]
    fn rejects_mismatched_time_and_incomplete_ion_data() {
        let valid = parse_stamp(STAMP).unwrap();
        let mut bytes = sample();
        assert!(
            Density::decode(&bytes, valid + chrono::Duration::hours(1), String::new()).is_err()
        );
        let end = bytes.len();
        bytes[end - 4..].copy_from_slice(&9.969_21e36_f32.to_be_bytes());
        assert!(Density::decode(&bytes, valid, String::new()).is_err());
        assert!(Density::decode(&bytes[..end - 4], valid, String::new()).is_err());
    }
}
