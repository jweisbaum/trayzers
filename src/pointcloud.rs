//! Point clouds for locations: LiDAR `.laz` (and uncompressed `.las`) files
//! read into a height grid that is laid over the map.
//!
//! A scan can hold tens of millions of points, so it is not kept point by
//! point. Each import is reduced to a grid of at most 2048 cells on its
//! longer side holding, per cell, the highest point (roofs, tree tops) and
//! the ground (the lowest point classified as ground, or the lowest point
//! when the file has no classification). The grid is what is saved with the
//! location, and what is drawn, shaded, to line the scan up with the map.
//!
//! A file that states a transverse Mercator coordinate system (every UTM
//! zone, many national and state grids) is placed on the map from it; any
//! other is placed at the location and moved into place by hand. The
//! placement is an [`Align`]: where the grid's centre is, how far its
//! northing axis is turned from true north, and metres per file unit.

use crate::geo::LatLon;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Most cells along the longer side of a grid.
pub const MAX_CELLS: usize = 2048;

/// WGS 84 / GRS 80 semi-major axis, metres, and flattening.
const WGS84_A: f64 = 6_378_137.0;
const WGS84_F: f64 = 1.0 / 298.257_223_563;

/// A transverse Mercator coordinate system.
#[derive(Clone, Debug, PartialEq)]
pub struct Crs {
    pub name: String,
    a: f64,
    f: f64,
    lat0_deg: f64,
    lon0_deg: f64,
    k0: f64,
    /// False easting and northing, in the system's linear unit.
    false_e: f64,
    false_n: f64,
    /// Metres per linear unit.
    pub unit_m: f64,
}

/// Krüger series terms shared by the forward and inverse projection.
struct Kruger {
    /// Rectifying radius, metres.
    big_a: f64,
    /// Second eccentricity-like term e' = 2√n / (1 + n).
    e: f64,
    alpha: [f64; 3],
    beta: [f64; 3],
    delta: [f64; 3],
}

impl Crs {
    /// UTM zone `zone` (1–60), north or south, on WGS 84 / GRS 80.
    pub fn utm(zone: u32, north: bool) -> Self {
        Self {
            name: format!("UTM zone {zone}{}", if north { "N" } else { "S" }),
            a: WGS84_A,
            f: WGS84_F,
            lat0_deg: 0.0,
            lon0_deg: zone as f64 * 6.0 - 183.0,
            k0: 0.9996,
            false_e: 500_000.0,
            false_n: if north { 0.0 } else { 10_000_000.0 },
            unit_m: 1.0,
        }
    }

    /// The UTM zone of an EPSG code: WGS 84 (326xx, 327xx), NAD83 (269xx)
    /// and NAD83(2011) (6330–6348).
    pub fn from_epsg(code: u32) -> Option<Self> {
        match code {
            32601..=32660 => Some(Self::utm(code - 32600, true)),
            32701..=32760 => Some(Self::utm(code - 32700, false)),
            26901..=26923 => Some(Self::utm(code - 26900, true)),
            6330..=6348 => Some(Self::utm(code - 6329, true)),
            _ => None,
        }
    }

    /// The projected system of an OGC WKT (version 1) string, when it is a
    /// transverse Mercator.
    pub fn from_wkt(wkt: &str) -> Option<Self> {
        let start = wkt.find("PROJCS[")?;
        let body = &wkt[start..];
        // The PROJCS element, to its closing bracket.
        let mut depth = 0usize;
        let mut end = body.len();
        for (i, c) in body.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
        }
        let body = &body[..end];
        let quoted = |s: &str| -> Option<String> {
            let a = s.find('"')? + 1;
            let b = a + s[a..].find('"')?;
            Some(s[a..b].to_string())
        };
        // Numbers that follow the quoted name of the element starting at `at`.
        let numbers = |at: usize| -> Vec<f64> {
            let s = &body[at..];
            let s = &s[..s.find(']').unwrap_or(s.len())];
            s.split(',')
                .skip(1)
                .filter_map(|x| x.trim().parse().ok())
                .collect()
        };
        let projection = quoted(&body[body.find("PROJECTION[")?..])?.to_lowercase();
        if !projection.contains("transverse_mercator") || projection.contains("south") {
            return None;
        }
        let param = |name: &str| -> Option<f64> {
            let mut from = 0;
            while let Some(i) = body[from..].find("PARAMETER[") {
                let at = from + i;
                if quoted(&body[at..])?.eq_ignore_ascii_case(name) {
                    return numbers(at).first().copied();
                }
                from = at + 10;
            }
            None
        };
        let spheroid = numbers(body.find("SPHEROID[")?);
        let (a, rf) = (*spheroid.first()?, *spheroid.get(1)?);
        // The last UNIT of the PROJCS is its linear unit (the first is the
        // angular unit of the geographic system inside it).
        let unit_m = body
            .rfind("UNIT[")
            .and_then(|at| numbers(at).first().copied())
            .filter(|u| *u > 1e-3 && *u < 1e4)
            .unwrap_or(1.0);
        Some(Self {
            name: quoted(body)?,
            a,
            f: if rf > 0.0 { 1.0 / rf } else { 0.0 },
            lat0_deg: param("latitude_of_origin").unwrap_or(0.0),
            lon0_deg: param("central_meridian")?,
            k0: param("scale_factor").unwrap_or(1.0),
            false_e: param("false_easting").unwrap_or(0.0),
            false_n: param("false_northing").unwrap_or(0.0),
            unit_m,
        })
    }

    fn kruger(&self) -> Kruger {
        let n = self.f / (2.0 - self.f);
        let (n2, n3) = (n * n, n * n * n);
        Kruger {
            big_a: self.a / (1.0 + n) * (1.0 + n2 / 4.0 + n2 * n2 / 64.0),
            e: 2.0 * n.sqrt() / (1.0 + n),
            alpha: [
                n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0,
                13.0 * n2 / 48.0 - 3.0 * n3 / 5.0,
                61.0 * n3 / 240.0,
            ],
            beta: [
                n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0,
                n2 / 48.0 + n3 / 15.0,
                17.0 * n3 / 480.0,
            ],
            delta: [
                2.0 * n - 2.0 * n2 / 3.0 - 2.0 * n3,
                7.0 * n2 / 3.0 - 8.0 * n3 / 5.0,
                56.0 * n3 / 15.0,
            ],
        }
    }

    /// (ξ, η) of a point `dlon` radians from the central meridian.
    fn xi_eta(k: &Kruger, lat: f64, dlon: f64) -> (f64, f64) {
        let s = lat.sin();
        let t = (s.atanh() - k.e * (k.e * s).atanh()).sinh();
        let xi1 = t.atan2(dlon.cos());
        let eta1 = (dlon.sin() / (1.0 + t * t).sqrt()).atanh();
        let (mut xi, mut eta) = (xi1, eta1);
        for (j, a) in k.alpha.iter().enumerate() {
            let m = 2.0 * (j + 1) as f64;
            xi += a * (m * xi1).sin() * (m * eta1).cosh();
            eta += a * (m * xi1).cos() * (m * eta1).sinh();
        }
        (xi, eta)
    }

    /// Easting and northing (in the system's unit) of a point.
    #[cfg(test)]
    pub fn forward(&self, p: LatLon) -> (f64, f64) {
        let k = self.kruger();
        let (xi0, _) = Self::xi_eta(&k, self.lat0_deg.to_radians(), 0.0);
        let dlon = crate::geo::normalize_lon(p.lon - self.lon0_deg).to_radians();
        let (xi, eta) = Self::xi_eta(&k, p.lat.to_radians(), dlon);
        let s = self.k0 * k.big_a / self.unit_m;
        (self.false_e + s * eta, self.false_n + s * (xi - xi0))
    }

    /// The point at an easting and northing (in the system's unit).
    pub fn inverse(&self, x: f64, y: f64) -> LatLon {
        let k = self.kruger();
        let (xi0, _) = Self::xi_eta(&k, self.lat0_deg.to_radians(), 0.0);
        let s = self.k0 * k.big_a / self.unit_m;
        let (xi, eta) = ((y - self.false_n) / s + xi0, (x - self.false_e) / s);
        let (mut xi1, mut eta1) = (xi, eta);
        for (j, b) in k.beta.iter().enumerate() {
            let m = 2.0 * (j + 1) as f64;
            xi1 -= b * (m * xi).sin() * (m * eta).cosh();
            eta1 -= b * (m * xi).cos() * (m * eta).sinh();
        }
        let chi = (xi1.sin() / eta1.cosh()).asin();
        let mut lat = chi;
        for (j, d) in k.delta.iter().enumerate() {
            lat += d * (2.0 * (j + 1) as f64 * chi).sin();
        }
        let lon = self.lon0_deg + eta1.sinh().atan2(xi1.cos()).to_degrees();
        LatLon::new(lat.to_degrees(), crate::geo::normalize_lon(lon))
    }
}

/// Metres per degree of latitude and of longitude at `lat_deg` (WGS 84).
fn metres_per_degree(lat_deg: f64) -> (f64, f64) {
    let e2 = WGS84_F * (2.0 - WGS84_F);
    let (s, c) = lat_deg.to_radians().sin_cos();
    let w = (1.0 - e2 * s * s).sqrt();
    let meridian = WGS84_A * (1.0 - e2) / (w * w * w);
    let normal = WGS84_A / w;
    (meridian.to_radians(), (normal * c).to_radians())
}

/// Where a grid lies on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Align {
    /// Position of the grid's centre.
    pub center: LatLon,
    /// Bearing of the grid's northing (+y) axis, degrees clockwise from
    /// true north.
    pub rotation_deg: f64,
    /// Metres on the ground per file unit.
    pub m_per_unit: f64,
}

impl Align {
    /// The point `x` file units east and `y` north of the grid's centre
    /// (along the grid's own axes).
    pub fn locate(&self, x: f64, y: f64) -> LatLon {
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        let east = (x * c + y * s) * self.m_per_unit;
        let north = (-x * s + y * c) * self.m_per_unit;
        let (m_lat, m_lon) = metres_per_degree(self.center.lat);
        LatLon::new(
            (self.center.lat + north / m_lat).clamp(-90.0, 90.0),
            crate::geo::normalize_lon(self.center.lon + east / m_lon.max(1e-6)),
        )
    }

    /// Where a point lies in the grid: file units east and north of its
    /// centre along the grid's own axes. The inverse of [`Self::locate`].
    pub fn grid_xy(&self, p: LatLon) -> (f64, f64) {
        let (east, north) = self.offset_m(p);
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        let unit = self.m_per_unit.max(1e-9);
        ((east * c - north * s) / unit, (east * s + north * c) / unit)
    }

    /// Metres east and north of the grid's centre of a point.
    pub fn offset_m(&self, p: LatLon) -> (f64, f64) {
        let (m_lat, m_lon) = metres_per_degree(self.center.lat);
        (
            crate::geo::normalize_lon(p.lon - self.center.lon) * m_lon,
            (p.lat - self.center.lat) * m_lat,
        )
    }

    /// Move the centre by metres east and north.
    pub fn shift_m(&mut self, east: f64, north: f64) {
        let (m_lat, m_lon) = metres_per_degree(self.center.lat);
        self.center = LatLon::new(
            (self.center.lat + north / m_lat).clamp(-89.9, 89.9),
            crate::geo::normalize_lon(self.center.lon + east / m_lon.max(1e-6)),
        );
    }

    /// Placement of a grid centred on (`xc`, `yc`) of `crs`, `span` file
    /// units across.
    pub fn from_crs(crs: &Crs, xc: f64, yc: f64, span: f64) -> Self {
        let center = crs.inverse(xc, yc);
        let d = (span / 2.0).max(1.0);
        let mut a = Self {
            center,
            rotation_deg: 0.0,
            m_per_unit: 1.0,
        };
        // Where the grid's north lies: its turn from true north (the grid
        // convergence) and the ground distance of a file unit.
        let (e, n) = a.offset_m(crs.inverse(xc, yc + d));
        a.rotation_deg = e.atan2(n).to_degrees();
        a.m_per_unit = e.hypot(n) / d;
        a
    }
}

/// The point cloud saved with a location: what it is and where it lies.
/// The grid itself is in its own file.
#[derive(Clone, Debug, PartialEq)]
pub struct CloudRef {
    /// File name of the grid within the point-cloud directory.
    pub file: String,
    /// File name of the scan it was imported from.
    pub source: String,
    pub n_points: u64,
    /// Name of the scan's coordinate system, when it was understood.
    pub crs: Option<String>,
    pub align: Align,
    /// Where the scan's own coordinate system puts it.
    pub georef: Option<Align>,
    /// Extent of the grid, file units.
    pub width: f64,
    pub height: f64,
    /// File name of the copy of the scan itself, in the same directory.
    pub raw: Option<String>,
}

fn align_json(a: &Align) -> serde_json::Value {
    serde_json::json!({
        "lat": a.center.lat,
        "lon": a.center.lon,
        "rotation_deg": a.rotation_deg,
        "m_per_unit": a.m_per_unit,
    })
}

fn align_from(v: &serde_json::Value) -> Option<Align> {
    let num = |k: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_f64)
            .filter(|x| x.is_finite())
    };
    Some(Align {
        center: LatLon::new(num("lat")?, num("lon")?),
        rotation_deg: num("rotation_deg")?,
        m_per_unit: num("m_per_unit").filter(|m| *m > 0.0)?,
    })
}

impl CloudRef {
    /// Ground size, metres.
    pub fn size_m(&self) -> (f64, f64) {
        (
            self.width * self.align.m_per_unit,
            self.height * self.align.m_per_unit,
        )
    }

    /// Corners on the map: north-west, north-east, south-east, south-west
    /// of the grid.
    pub fn corners(&self) -> [LatLon; 4] {
        let (w, h) = (self.width / 2.0, self.height / 2.0);
        [(-w, h), (w, h), (w, -h), (-w, -h)].map(|(x, y)| self.align.locate(x, y))
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "file": self.file,
            "source": self.source,
            "points": self.n_points,
            "crs": self.crs,
            "align": align_json(&self.align),
            "georef": self.georef.as_ref().map(align_json),
            "width": self.width,
            "height": self.height,
            "raw": self.raw,
        })
    }

    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        let text = |k: &str| {
            v.get(k)
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        };
        let num = |k: &str| {
            v.get(k)
                .and_then(serde_json::Value::as_f64)
                .filter(|x| *x > 0.0)
        };
        Some(Self {
            file: text("file")?,
            source: text("source").unwrap_or_default(),
            n_points: v
                .get("points")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0),
            crs: text("crs"),
            align: align_from(v.get("align")?)?,
            georef: v.get("georef").and_then(align_from),
            width: num("width")?,
            height: num("height")?,
            raw: text("raw"),
        })
    }
}

/// Highest and ground surface of a scan on a regular grid, in file units.
/// Row 0 is the northern edge; cells without points are NaN.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub nx: usize,
    pub ny: usize,
    /// Side of a cell.
    pub cell: f64,
    /// Western and southern edge, file coordinates.
    pub x0: f64,
    pub y0: f64,
    pub top: Vec<f32>,
    pub ground: Vec<f32>,
}

impl Grid {
    pub fn width(&self) -> f64 {
        self.nx as f64 * self.cell
    }

    pub fn height(&self) -> f64 {
        self.ny as f64 * self.cell
    }

    /// Centre, file coordinates.
    pub fn center(&self) -> (f64, f64) {
        (self.x0 + self.width() / 2.0, self.y0 + self.height() / 2.0)
    }

    /// Lowest and highest value of the top surface.
    pub fn z_range(&self) -> (f32, f32) {
        let mut r = (f32::INFINITY, f32::NEG_INFINITY);
        for z in self
            .top
            .iter()
            .chain(&self.ground)
            .filter(|z| z.is_finite())
        {
            r = (r.0.min(*z), r.1.max(*z));
        }
        if r.0 > r.1 {
            (0.0, 0.0)
        } else {
            r
        }
    }

    /// Write the grid: a header, then both surfaces as 16-bit steps of the
    /// height range, deflated.
    pub fn write_to(&self, path: &Path) -> io::Result<()> {
        let (z0, z1) = self.z_range();
        let step = ((z1 - z0) as f64 / 65_534.0).max(1e-6);
        let mut raw = Vec::with_capacity(self.top.len() * 4);
        for surface in [&self.top, &self.ground] {
            for z in surface {
                // 0 marks an empty cell.
                let q = if z.is_finite() {
                    (((*z - z0) as f64 / step).round() as u32).min(65_534) as u16 + 1
                } else {
                    0
                };
                raw.extend_from_slice(&q.to_le_bytes());
            }
        }
        let tmp = path.with_extension("tmp");
        {
            let mut f = io::BufWriter::new(std::fs::File::create(&tmp)?);
            f.write_all(b"AZPC1\n")?;
            f.write_all(&(self.nx as u32).to_le_bytes())?;
            f.write_all(&(self.ny as u32).to_le_bytes())?;
            for v in [self.cell, self.x0, self.y0, z0 as f64, step] {
                f.write_all(&v.to_le_bytes())?;
            }
            let mut z = flate2::write::DeflateEncoder::new(f, flate2::Compression::fast());
            z.write_all(&raw)?;
            z.finish()?.flush()?;
        }
        std::fs::rename(&tmp, path)
    }

    pub fn read_from(path: &Path) -> io::Result<Self> {
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
        let mut f = BufReader::new(std::fs::File::open(path)?);
        let mut magic = [0u8; 6];
        f.read_exact(&mut magic)?;
        if &magic != b"AZPC1\n" {
            return Err(bad("not a saved point cloud"));
        }
        let mut u = [0u8; 4];
        f.read_exact(&mut u)?;
        let nx = u32::from_le_bytes(u) as usize;
        f.read_exact(&mut u)?;
        let ny = u32::from_le_bytes(u) as usize;
        if nx == 0 || ny == 0 || nx > 4 * MAX_CELLS || ny > 4 * MAX_CELLS {
            return Err(bad("bad grid size"));
        }
        let mut num = || -> io::Result<f64> {
            let mut b = [0u8; 8];
            f.read_exact(&mut b)?;
            Ok(f64::from_le_bytes(b))
        };
        let (cell, x0, y0, z0, step) = (num()?, num()?, num()?, num()?, num()?);
        let mut raw = vec![0u8; nx * ny * 4];
        flate2::read::DeflateDecoder::new(f).read_exact(&mut raw)?;
        let surface = |bytes: &[u8]| -> Vec<f32> {
            bytes
                .chunks_exact(2)
                .map(|b| match u16::from_le_bytes([b[0], b[1]]) {
                    0 => f32::NAN,
                    q => (z0 + (q - 1) as f64 * step) as f32,
                })
                .collect()
        };
        let (top, ground) = raw.split_at(nx * ny * 2);
        Ok(Self {
            nx,
            ny,
            cell,
            x0,
            y0,
            top: surface(top),
            ground: surface(ground),
        })
    }

    /// Picture of the top surface: coloured by height, shaded as lit from
    /// the north-west; empty cells are transparent.
    pub fn shade(&self) -> egui::ColorImage {
        let (lo, hi) = spread(
            self.top
                .iter()
                .step_by((self.top.len() / 200_000).max(1))
                .copied(),
        );
        let span = (hi - lo).max(1e-3);
        let cell = self.cell as f32;
        let at = |x: usize, y: usize| self.top[y * self.nx + x];
        let mut pixels = vec![egui::Color32::TRANSPARENT; self.nx * self.ny];
        for y in 0..self.ny {
            for x in 0..self.nx {
                let z = at(x, y);
                if !z.is_finite() {
                    continue;
                }
                let or = |v: f32| if v.is_finite() { v } else { z };
                let west = or(at(x.saturating_sub(1), y));
                let east = or(at((x + 1).min(self.nx - 1), y));
                let north = or(at(x, y.saturating_sub(1)));
                let south = or(at(x, (y + 1).min(self.ny - 1)));
                // Slope east and north; light from the north-west, 45° up.
                let (dzdx, dzdy) = ((east - west) / (2.0 * cell), (north - south) / (2.0 * cell));
                let (lx, ly, lz) = (-0.5f32, 0.5f32, 0.707f32);
                let light = ((-dzdx * lx - dzdy * ly + lz)
                    / (dzdx * dzdx + dzdy * dzdy + 1.0).sqrt())
                .clamp(0.0, 1.0);
                let shade = 0.35 + 0.65 * (light / 0.707).min(1.4);
                let [r, g, b] = ramp((z - lo) / span, shade);
                pixels[y * self.nx + x] = egui::Color32::from_rgb(r, g, b);
            }
        }
        egui::ColorImage::new([self.nx, self.ny], pixels)
    }
}

/// What the header of a LAS/LAZ file says.
struct Header {
    point_offset: u64,
    format: u8,
    record_len: usize,
    n_points: u64,
    scale: [f64; 3],
    offset: [f64; 3],
    /// min x, max x, min y, max y.
    bounds: [f64; 4],
    laz: Option<laz::LazVlr>,
    crs: Option<Crs>,
}

fn read_header<R: Read + Seek>(r: &mut R) -> Result<Header, String> {
    let io = |e: io::Error| format!("cannot read the file: {e}");
    let mut h = [0u8; 227];
    r.read_exact(&mut h).map_err(io)?;
    if &h[..4] != b"LASF" {
        return Err("this is not a LAS or LAZ point cloud file".into());
    }
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let f64_at = |b: &[u8], i: usize| f64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    let minor = h[25];
    let header_size = u16_at(&h, 94) as u64;
    let point_offset = u32_at(&h, 96) as u64;
    let n_vlr = u32_at(&h, 100);
    let compressed = h[104] & 0x80 != 0;
    let format = h[104] & 0x3F;
    let record_len = u16_at(&h, 105) as usize;
    let mut n_points = u32_at(&h, 107) as u64;
    if minor >= 4 && header_size >= 255 {
        let mut ext = [0u8; 28];
        r.read_exact(&mut ext).map_err(io)?;
        let n = u64::from_le_bytes(ext[20..28].try_into().unwrap());
        if n > 0 {
            n_points = n;
        }
    }
    if format > 10 || record_len < 20 {
        return Err(format!("point format {format} is not supported"));
    }
    let mut laz = None;
    let mut wkt = None;
    let mut epsg = None;
    r.seek(SeekFrom::Start(header_size)).map_err(io)?;
    for _ in 0..n_vlr.min(1000) {
        let mut v = [0u8; 54];
        if r.read_exact(&mut v).is_err() {
            break;
        }
        let user = String::from_utf8_lossy(&v[2..18]);
        let user = user.trim_end_matches('\0');
        let (record, len) = (u16_at(&v, 18), u16_at(&v, 20) as usize);
        let mut data = vec![0u8; len];
        if r.read_exact(&mut data).is_err() {
            break;
        }
        match (user, record) {
            ("laszip encoded", 22204) => {
                laz = Some(
                    laz::LazVlr::from_buffer(&data)
                        .map_err(|e| format!("cannot read the LAZ compression record: {e}"))?,
                );
            }
            ("LASF_Projection", 2112) => {
                wkt = Some(
                    String::from_utf8_lossy(&data)
                        .trim_end_matches('\0')
                        .to_string(),
                );
            }
            ("LASF_Projection", 34735) => {
                // GeoTIFF key directory: ProjectedCSTypeGeoKey (3072) held
                // in the entry itself.
                for key in data.chunks_exact(8).skip(1) {
                    if u16_at(key, 0) == 3072 && u16_at(key, 2) == 0 {
                        epsg = Some(u16_at(key, 6) as u32);
                    }
                }
            }
            _ => {}
        }
    }
    if compressed && laz.is_none() {
        return Err("the file is marked compressed but has no LAZ record".into());
    }
    let crs = wkt
        .as_deref()
        .and_then(Crs::from_wkt)
        .or_else(|| epsg.and_then(Crs::from_epsg));
    Ok(Header {
        point_offset,
        format,
        record_len,
        n_points,
        scale: [f64_at(&h, 131), f64_at(&h, 139), f64_at(&h, 147)],
        offset: [f64_at(&h, 155), f64_at(&h, 163), f64_at(&h, 171)],
        bounds: [
            f64_at(&h, 187),
            f64_at(&h, 179),
            f64_at(&h, 203),
            f64_at(&h, 195),
        ],
        laz,
        crs,
    })
}

/// A finished import.
pub struct Imported {
    pub grid: Grid,
    pub image: egui::ColorImage,
    /// File name of the scan.
    pub source: String,
    /// Points used (noise and withheld points are left out).
    pub n_points: u64,
    /// Name of the file's coordinate system, when it was understood.
    pub crs: Option<String>,
    /// Where the file's coordinate system puts the grid.
    pub georef: Option<Align>,
    /// A sample of the points for the 3-D view.
    pub points: crate::cloud3d::Points,
}

/// Most points kept for the 3-D view.
pub const MAX_VIEW_POINTS: u64 = 3_000_000;

/// Colours of the height ramp, low to high.
const RAMP: [[f32; 3]; 5] = [
    [58.0, 92.0, 120.0],
    [70.0, 140.0, 110.0],
    [150.0, 180.0, 95.0],
    [225.0, 200.0, 110.0],
    [250.0, 245.0, 235.0],
];

/// Colour of the ramp at `t` (0–1), times `shade`.
fn ramp(t: f32, shade: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0) * (RAMP.len() - 1) as f32;
    let i = (t as usize).min(RAMP.len() - 2);
    let k = t - i as f32;
    [0, 1, 2]
        .map(|c| ((RAMP[i][c] + (RAMP[i + 1][c] - RAMP[i][c]) * k) * shade).clamp(0.0, 255.0) as u8)
}

/// The 2nd and 98th percentile of `values`, so stray values do not flatten
/// a colour scale.
fn spread(values: impl Iterator<Item = f32>) -> (f32, f32) {
    let mut v: Vec<f32> = values.filter(|z| z.is_finite()).collect();
    v.sort_by(f32::total_cmp);
    match v.len() {
        0 => (0.0, 1.0),
        n => (v[n * 2 / 100], v[(n * 98 / 100).min(n - 1)]),
    }
}

/// Sampled points (east, north, up of the centre, and intensity) as
/// vertices coloured by height and shaded by return intensity.
fn view_points(sample: &[[f32; 4]], width: f64, height: f64) -> crate::cloud3d::Points {
    let step = (sample.len() / 200_000).max(1);
    let (z_lo, z_hi) = spread(sample.iter().step_by(step).map(|p| p[2]));
    let (i_lo, i_hi) = spread(sample.iter().step_by(step).map(|p| p[3]));
    let (z_span, i_span) = ((z_hi - z_lo).max(1e-3), i_hi - i_lo);
    let mut data = Vec::with_capacity(sample.len() * crate::cloud3d::VERTEX_BYTES);
    for p in sample {
        // Up is measured from the low end of the heights, so the camera's
        // target sits on the ground.
        for v in [p[0], p[1], p[2] - z_lo] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        let shade = if i_span > 0.0 {
            0.45 + 0.65 * ((p[3] - i_lo) / i_span).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let [r, g, b] = ramp((p[2] - z_lo) / z_span, shade);
        data.extend_from_slice(&[r, g, b, 255]);
    }
    let mut points = crate::cloud3d::Points::new(
        data,
        ((width * height).max(1e-6) / sample.len().max(1) as f64).sqrt() as f32,
    );
    points.base = z_lo;
    points
}

/// Read `path` into a grid. `done` counts points read, of `total`.
pub fn import(
    path: &Path,
    done: &AtomicU64,
    total: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<Imported, String> {
    let io = |e: io::Error| format!("cannot read the file: {e}");
    let mut file = BufReader::with_capacity(1 << 20, std::fs::File::open(path).map_err(io)?);
    let h = read_header(&mut file)?;
    if h.n_points == 0 {
        return Err("the file holds no points".into());
    }
    total.store(h.n_points, Ordering::Relaxed);
    let [x_min, x_max, y_min, y_max] = h.bounds;
    let (w, hgt) = (x_max - x_min, y_max - y_min);
    if !(w.is_finite() && hgt.is_finite()) || w < 0.0 || hgt < 0.0 || w.max(hgt) <= 0.0 {
        return Err("the file's header gives no extent".into());
    }
    let cell = w.max(hgt) / MAX_CELLS as f64;
    let nx = ((w / cell).ceil() as usize).clamp(1, MAX_CELLS);
    let ny = ((hgt / cell).ceil() as usize).clamp(1, MAX_CELLS);
    let mut top = vec![f32::NAN; nx * ny];
    let mut lowest = vec![f32::NAN; nx * ny];
    let mut classed = vec![f32::NAN; nx * ny];

    file.seek(SeekFrom::Start(h.point_offset)).map_err(io)?;
    let len = h.record_len;
    enum Points<R: Read + Seek + Send> {
        Laz(laz::ParLasZipDecompressor<R>),
        Plain(R),
    }
    let mut points = match h.laz {
        Some(vlr) => {
            if vlr.items_size() as usize != len {
                return Err("the LAZ record does not match the point records".into());
            }
            Points::Laz(
                laz::ParLasZipDecompressor::new(file, vlr)
                    .map_err(|e| format!("cannot start reading the LAZ data: {e}"))?,
            )
        }
        None => Points::Plain(file),
    };
    const BATCH: u64 = 1_000_000;
    let mut buf = vec![0u8; BATCH as usize * len];
    let mut read = 0u64;
    let mut used = 0u64;
    let mut any_ground = false;
    // Every `stride`-th point is kept for the 3-D view.
    let stride = h.n_points.div_ceil(MAX_VIEW_POINTS).max(1);
    let (xc, yc) = (x_min + w / 2.0, y_min + hgt / 2.0);
    let mut sample: Vec<[f32; 4]> = Vec::with_capacity((h.n_points / stride) as usize + 1);
    // Classification byte and the withheld flag differ by format family.
    let new_format = h.format >= 6;
    while read < h.n_points {
        if cancel.load(Ordering::Relaxed) || crate::priority::active() {
            return Err("cancelled".into());
        }
        let n = (h.n_points - read).min(BATCH) as usize;
        let chunk = &mut buf[..n * len];
        match &mut points {
            Points::Laz(z) => z
                .decompress_many(chunk)
                .map_err(|e| format!("the LAZ data is damaged: {e}"))?,
            Points::Plain(f) => f.read_exact(chunk).map_err(io)?,
        }
        for p in chunk.chunks_exact(len) {
            let coord =
                |i: usize| i32::from_le_bytes(p[i * 4..i * 4 + 4].try_into().unwrap()) as f64;
            let (class, withheld) = if new_format {
                (p[16], p[15] & 0x04 != 0)
            } else {
                (p[15] & 0x1F, p[15] & 0x80 != 0)
            };
            // 7 and 18 are low and high noise.
            if withheld || class == 7 || class == 18 {
                continue;
            }
            let x = coord(0) * h.scale[0] + h.offset[0];
            let y = coord(1) * h.scale[1] + h.offset[1];
            let z = (coord(2) * h.scale[2] + h.offset[2]) as f32;
            let (cx, cy) = (((x - x_min) / cell).floor(), ((y_max - y) / cell).floor());
            if cx < 0.0 || cy < 0.0 || cx >= nx as f64 + 1.0 || cy >= ny as f64 + 1.0 {
                continue;
            }
            // A point on the far edge belongs to the last cell.
            let i = (cy as usize).min(ny - 1) * nx + (cx as usize).min(nx - 1);
            if top[i].is_nan() || top[i] < z {
                top[i] = z;
            }
            if lowest[i].is_nan() || lowest[i] > z {
                lowest[i] = z;
            }
            if class == 2 {
                any_ground = true;
                if classed[i].is_nan() || classed[i] > z {
                    classed[i] = z;
                }
            }
            if used.is_multiple_of(stride) {
                let intensity = u16::from_le_bytes([p[12], p[13]]) as f32;
                sample.push([(x - xc) as f32, (y - yc) as f32, z, intensity]);
            }
            used += 1;
        }
        read += n as u64;
        done.store(read, Ordering::Relaxed);
    }
    if used == 0 {
        return Err("no usable points were found in the file".into());
    }
    let grid = Grid {
        nx,
        ny,
        cell,
        x0: x_min,
        y0: y_max - ny as f64 * cell,
        top,
        ground: if any_ground { classed } else { lowest },
    };
    let (xc, yc) = grid.center();
    let georef = h
        .crs
        .as_ref()
        .map(|c| Align::from_crs(c, xc, yc, grid.height()))
        .filter(|a| a.center.lat.is_finite() && a.center.lon.is_finite() && a.m_per_unit > 0.0);
    Ok(Imported {
        points: view_points(&sample, w, hgt),
        image: grid.shade(),
        grid,
        source: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        n_points: used,
        crs: georef.and(h.crs.map(|c| c.name)),
        georef,
    })
}

/// An import running on its own thread.
pub struct ImportJob {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Result<Imported, String>>>>,
}

impl ImportJob {
    pub fn start(path: std::path::PathBuf, repaint: impl Fn() + Send + Sync + 'static) -> Self {
        let job = Self {
            done: Arc::default(),
            total: Arc::default(),
            cancel: Arc::default(),
            result: Arc::default(),
        };
        let (done, total, cancel, result) = (
            Arc::clone(&job.done),
            Arc::clone(&job.total),
            Arc::clone(&job.cancel),
            Arc::clone(&job.result),
        );
        std::thread::Builder::new()
            .name("point cloud import".into())
            .spawn(move || {
                // Keep the progress bar moving while the reader works.
                let ticking = Arc::new(AtomicBool::new(true));
                let r = std::thread::scope(|s| {
                    let t = Arc::clone(&ticking);
                    let repaint = &repaint;
                    s.spawn(move || {
                        while t.load(Ordering::Relaxed) {
                            repaint();
                            std::thread::sleep(std::time::Duration::from_millis(150));
                        }
                    });
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let r = crate::priority::retry(|| {
                        let activity = crate::job_log::Job::start(format!("Point cloud import · {name}"));
                        done.store(0, Ordering::Relaxed);
                        let r = import(&path, &done, &total, &cancel);
                        activity.complete(&r, cancel.load(Ordering::Relaxed) || crate::priority::active());
                        r
                    });
                    ticking.store(false, Ordering::Relaxed);
                    r
                });
                if let Err(e) = &r {
                    log::warn!("point cloud: {e}");
                }
                *result.lock().unwrap() = Some(r);
                repaint();
            })
            .expect("spawn point cloud import thread");
        job
    }

    /// Fraction of the points read so far.
    pub fn progress(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            0.0
        } else {
            (self.done.load(Ordering::Relaxed) as f64 / total as f64) as f32
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// The result, once, when the import has finished.
    pub fn take(&self) -> Option<Result<Imported, String>> {
        self.result.lock().unwrap().take()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn grid_xy_undoes_locate() {
        let a = super::Align {
            center: crate::geo::LatLon::new(40.0, -75.0),
            rotation_deg: 12.5,
            m_per_unit: 0.3048,
        };
        let (x, y) = a.grid_xy(a.locate(130.0, -45.0));
        assert!((x - 130.0).abs() < 1e-6 && (y + 45.0).abs() < 1e-6, "{x} {y}");
    }

    use super::*;

    const WKT: &str = r#"COMPD_CS["NAD83(2011) / UTM zone 18N + NAVD88 height",PROJCS["NAD83(2011) / UTM Zone 18N",GEOGCS["NAD83(2011)",DATUM["NAD83 National Spatial Reference System 2011",SPHEROID["GRS 1980",6378137,298.257222101],TOWGS84[0,0,0,0,0,0,0]],PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433]],PROJECTION["Transverse_Mercator"],PARAMETER["latitude_of_origin",0],PARAMETER["central_meridian",-75],PARAMETER["scale_factor",0.9996],PARAMETER["false_easting",500000],PARAMETER["false_northing",0],UNIT["metre",1],AXIS["X",EAST],AXIS["Y",NORTH]],VERT_CS["NAVD88 height",VERT_DATUM["NAVD88",2005],UNIT["metre",1]]]"#;

    #[test]
    fn transverse_mercator_matches_known_utm_values() {
        let crs = Crs::from_wkt(WKT).unwrap();
        assert_eq!(crs.name, "NAD83(2011) / UTM Zone 18N");
        assert!((crs.lon0_deg + 75.0).abs() < 1e-12 && (crs.k0 - 0.9996).abs() < 1e-12);
        // On the central meridian at 40° N the northing is the meridian
        // arc (4 429 529.03 m) times 0.9996.
        let (e, n) = crs.forward(LatLon::new(40.0, -75.0));
        assert!((e - 500_000.0).abs() < 1e-6, "{e}");
        assert!((n - 4_427_757.22).abs() < 0.05, "{n}");
        // Forward and inverse agree away from the meridian, in both
        // hemispheres and with a foot unit.
        let mut feet = Crs::utm(33, false);
        feet.unit_m = 0.3048;
        for (c, p) in [
            (&crs, LatLon::new(39.4, -76.68)),
            (&Crs::from_epsg(32633).unwrap(), LatLon::new(52.5, 13.4)),
            (&feet, LatLon::new(-33.9, 18.4)),
        ] {
            let (x, y) = c.forward(p);
            let q = c.inverse(x, y);
            assert!(
                (q.lat - p.lat).abs() < 1e-7 && (q.lon - p.lon).abs() < 1e-7,
                "{q:?}"
            );
        }
        assert_eq!(Crs::from_epsg(6347).unwrap().lon0_deg, -75.0);
        assert_eq!(Crs::from_epsg(26918).unwrap().lon0_deg, -75.0);
        assert!(Crs::from_epsg(4326).is_none());
        assert!(Crs::from_wkt("GEOGCS[\"WGS 84\"]").is_none());
    }

    #[test]
    fn a_grid_is_placed_from_its_coordinate_system() {
        let crs = Crs::utm(18, true);
        // West of the central meridian grid north points west of true north.
        let a = Align::from_crs(&crs, 355_500.0, 4_362_500.0, 1000.0);
        assert!((a.center.lat - 39.40).abs() < 0.01 && (a.center.lon + 76.678).abs() < 0.01);
        assert!(
            a.rotation_deg < -0.9 && a.rotation_deg > -1.2,
            "{}",
            a.rotation_deg
        );
        assert!((a.m_per_unit - 1.0).abs() < 1e-3);
        // Corners placed through the alignment match the projection.
        for (dx, dy) in [(500.0, 500.0), (-500.0, 500.0), (-500.0, -500.0)] {
            let want = crs.inverse(355_500.0 + dx, 4_362_500.0 + dy);
            let (e, n) = a.offset_m(a.locate(dx, dy));
            let (we, wn) = a.offset_m(want);
            assert!((e - we).hypot(n - wn) < 0.05, "{dx} {dy}");
        }
        // Moving and turning by hand.
        let mut b = a;
        b.shift_m(30.0, -40.0);
        let (e, n) = a.offset_m(b.center);
        assert!((e - 30.0).abs() < 1e-6 && (n + 40.0).abs() < 1e-6);
        b.rotation_deg = 90.0;
        let (e, n) = b.offset_m(b.locate(0.0, 100.0));
        assert!((e - 100.0 * b.m_per_unit).abs() < 1e-6 && n.abs() < 1e-6);
    }

    /// A LAS 1.2 file (format 0) with the given points as (x, y, z, class).
    fn las_bytes(points: &[(f64, f64, f64, u8)], vlrs: &[(&str, u16, Vec<u8>)]) -> Vec<u8> {
        let vlr_len: usize = vlrs.iter().map(|v| 54 + v.2.len()).sum();
        let mut h = vec![0u8; 227];
        h[..4].copy_from_slice(b"LASF");
        h[24] = 1;
        h[25] = 2;
        h[94..96].copy_from_slice(&227u16.to_le_bytes());
        h[96..100].copy_from_slice(&((227 + vlr_len) as u32).to_le_bytes());
        h[100..104].copy_from_slice(&(vlrs.len() as u32).to_le_bytes());
        h[104] = 0;
        h[105..107].copy_from_slice(&20u16.to_le_bytes());
        h[107..111].copy_from_slice(&(points.len() as u32).to_le_bytes());
        for i in 0..3 {
            h[131 + i * 8..139 + i * 8].copy_from_slice(&0.01f64.to_le_bytes());
        }
        let ext = |f: fn(f64, f64) -> f64, k: usize| {
            points.iter().map(|p| [p.0, p.1, p.2][k]).reduce(f).unwrap()
        };
        for (k, at) in [(0, 179), (1, 195), (2, 211)] {
            h[at..at + 8].copy_from_slice(&ext(f64::max, k).to_le_bytes());
            h[at + 8..at + 16].copy_from_slice(&ext(f64::min, k).to_le_bytes());
        }
        for (user, id, data) in vlrs {
            let mut v = vec![0u8; 54];
            v[2..2 + user.len()].copy_from_slice(user.as_bytes());
            v[18..20].copy_from_slice(&id.to_le_bytes());
            v[20..22].copy_from_slice(&(data.len() as u16).to_le_bytes());
            h.extend(v);
            h.extend(data);
        }
        for p in points {
            let mut r = vec![0u8; 20];
            for (k, v) in [p.0, p.1, p.2].into_iter().enumerate() {
                r[k * 4..k * 4 + 4].copy_from_slice(&((v * 100.0).round() as i32).to_le_bytes());
            }
            r[15] = p.3;
            h.extend(r);
        }
        h
    }

    fn import_bytes(name: &str, bytes: &[u8]) -> Result<Imported, String> {
        let dir = std::env::temp_dir().join(format!("azpc_test_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scan.las");
        std::fs::write(&path, bytes).unwrap();
        let r = import(
            &path,
            &AtomicU64::new(0),
            &AtomicU64::new(0),
            &AtomicBool::new(false),
        );
        let _ = std::fs::remove_dir_all(&dir);
        r
    }

    #[test]
    fn a_las_file_becomes_a_grid() {
        let points = [
            (355_000.0, 4_362_000.0, 10.0, 2),
            (355_000.0, 4_362_000.0, 18.0, 5),
            (355_100.0, 4_362_050.0, 12.0, 2),
            (355_100.0, 4_362_050.0, 500.0, 18),
            (355_050.0, 4_362_025.0, 11.0, 1),
        ];
        let got = import_bytes(
            "grid",
            &las_bytes(
                &points,
                &[("LASF_Projection", 2112, WKT.as_bytes().to_vec())],
            ),
        )
        .unwrap();
        let g = &got.grid;
        assert_eq!((g.nx, g.ny), (MAX_CELLS, MAX_CELLS / 2));
        assert_eq!(got.n_points, 4);
        assert_eq!(got.source, "scan.las");
        // Every point is in the 3-D sample: east, north, up, colour.
        assert_eq!(got.points.count, 4);
        assert_eq!(got.points.data.len(), 4 * crate::cloud3d::VERTEX_BYTES);
        let f =
            |i: usize| f32::from_le_bytes(got.points.data[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!((f(0), f(1), f(2)), (-50.0, -25.0, 0.0));
        assert_eq!(got.points.data[15], 255);
        assert_eq!(got.crs.as_deref(), Some("NAD83(2011) / UTM Zone 18N"));
        // South-west corner: the tree top over the ground point.
        let sw = (g.ny - 1) * g.nx;
        assert_eq!((g.top[sw], g.ground[sw]), (18.0, 10.0));
        // North-east corner: the noise point is left out.
        assert_eq!(g.top[g.nx - 1], 12.0);
        // The unclassified point is on top but is not ground.
        let mid = (g.ny / 2) * g.nx + g.nx / 2;
        assert!(g.top[mid] == 11.0 && g.ground[mid].is_nan());
        assert_eq!(g.z_range(), (10.0, 18.0));
        let a = got.georef.unwrap();
        assert!((a.center.lat - 39.395).abs() < 0.01 && (a.center.lon + 76.683).abs() < 0.01);
        // The picture is transparent where there are no points.
        assert_eq!(got.image.pixels().len(), g.nx * g.ny);
        assert_eq!(got.image.pixels()[1], egui::Color32::TRANSPARENT);
        assert_ne!(got.image.pixels()[sw], egui::Color32::TRANSPARENT);

        // Saved and read back to within a step of the height range.
        let dir = std::env::temp_dir().join(format!("azpc_test_{}_save", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("g.azpc");
        g.write_to(&path).unwrap();
        let back = Grid::read_from(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            (back.nx, back.ny, back.cell, back.x0, back.y0),
            (g.nx, g.ny, g.cell, g.x0, g.y0)
        );
        assert!((back.top[sw] - 18.0).abs() < 1e-3 && (back.ground[sw] - 10.0).abs() < 1e-3);
        assert!(back.top[1].is_nan() && back.ground[mid].is_nan());
    }

    #[test]
    fn the_saved_reference_survives_a_save_and_load() {
        let align = Align {
            center: LatLon::new(39.4, -76.68),
            rotation_deg: -1.07,
            m_per_unit: 1.0001,
        };
        let r = CloudRef {
            file: "home.azpc".into(),
            source: "scan.laz".into(),
            n_points: 20_278_824,
            crs: Some("UTM zone 18N".into()),
            align: Align {
                rotation_deg: 3.0,
                ..align
            },
            georef: Some(align),
            width: 1000.0,
            height: 500.0,
            raw: Some("home.laz".into()),
        };
        assert_eq!(CloudRef::from_json(&r.to_json()), Some(r.clone()));
        let (w, h) = r.size_m();
        assert!((w - 1000.1).abs() < 1e-6 && (h - 500.05).abs() < 1e-6);
        // The north-west corner is north and west of the centre.
        let (e, n) = r.align.offset_m(r.corners()[0]);
        assert!(e < -480.0 && n > 220.0, "{e} {n}");
        assert!(CloudRef::from_json(&serde_json::json!({"file": "x"})).is_none());
    }

    #[test]
    fn files_without_a_known_system_or_points_are_handled() {
        let points = [(10.0, 10.0, 1.0, 0), (20.0, 30.0, 2.0, 0)];
        // No classification: the lowest point of a cell is its ground.
        let got = import_bytes("plain", &las_bytes(&points, &[])).unwrap();
        assert!(got.georef.is_none() && got.crs.is_none());
        assert_eq!(got.grid.ground[(got.grid.ny - 1) * got.grid.nx], 1.0);
        // A UTM code in the GeoTIFF keys places the grid too.
        let mut keys = Vec::new();
        for v in [1u16, 1, 0, 1, 3072, 0, 1, 32618] {
            keys.extend(v.to_le_bytes());
        }
        let got = import_bytes(
            "keys",
            &las_bytes(&points, &[("LASF_Projection", 34735, keys)]),
        )
        .unwrap();
        assert_eq!(got.crs.as_deref(), Some("UTM zone 18N"));
        assert!(import_bytes("junk", b"not a point cloud at all, just text that is long enough to hold a header........................................................................................................................................................................................").is_err());
    }

    /// Reads the file named by `TRAYZERS_TEST_LAZ`; run with `--ignored`.
    #[test]
    #[ignore]
    fn example_file_imports() {
        let path = crate::identity::var("TEST_LAZ").expect("set TRAYZERS_TEST_LAZ");
        let t = std::time::Instant::now();
        let got = import(
            Path::new(&path),
            &AtomicU64::new(0),
            &AtomicU64::new(0),
            &AtomicBool::new(false),
        )
        .unwrap();
        let filled = got.grid.top.iter().filter(|z| z.is_finite()).count();
        println!(
            "{} points in {:.1} s, grid {}x{} cell {:.3}, {:.0}% filled, z {:?}, crs {:?}, {:?}",
            got.n_points,
            t.elapsed().as_secs_f64(),
            got.grid.nx,
            got.grid.ny,
            got.grid.cell,
            100.0 * filled as f64 / got.grid.top.len() as f64,
            got.grid.z_range(),
            got.crs,
            got.georef
        );
        assert!(got.georef.is_some());
        assert!(got.points.count as u64 <= MAX_VIEW_POINTS && got.points.count > 1_000_000);
        // With TRAYZERS_TEST_SAVE_TO (a config directory) the cloud is
        // saved to that library's "Home" location.
        if let Ok(dir) = crate::identity::var("TEST_SAVE_TO") {
            let mut store = crate::locations::LocationStore::open(Some(dir.into()));
            let i = store.find("Home").expect("a location named Home");
            let cloud = CloudRef {
                file: String::new(),
                source: got.source.clone(),
                n_points: got.n_points,
                crs: got.crs.clone(),
                align: got.georef.unwrap(),
                georef: got.georef,
                width: got.grid.width(),
                height: got.grid.height(),
                raw: None,
            };
            store
                .set_point_cloud(i, cloud, Some((&got.grid, Path::new(&path))))
                .unwrap();
            assert!(store.point_cloud_scan(i).is_some());
        }
    }
}
