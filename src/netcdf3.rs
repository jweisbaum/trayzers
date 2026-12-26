//! Pure-Rust reader for NetCDF classic files (CDF-1, CDF-2 with 64-bit
//! offsets and CDF-5 with 64-bit data), the format WAM-IPE publishes its
//! fixed-height products in.
//!
//! The whole file is held in memory; variables are decoded to `f64` with
//! `scale_factor`, `add_offset` and `_FillValue` applied, record variables
//! being gathered across all records.

use std::collections::HashMap;

const NC_DIMENSION: u32 = 0x0A;
const NC_VARIABLE: u32 = 0x0B;
const NC_ATTRIBUTE: u32 = 0x0C;

#[derive(Clone, Debug, PartialEq)]
pub enum AttrValue {
    Text(String),
    Numbers(Vec<f64>),
}

impl AttrValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            AttrValue::Numbers(v) => v.first().copied(),
            AttrValue::Text(t) => t.trim().parse().ok(),
        }
    }
    pub fn as_text(&self) -> Option<&str> {
        match self {
            AttrValue::Text(t) => Some(t),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // names are reported by the loader's diagnostics and tests
pub struct Dim {
    pub name: String,
    /// Length; the record dimension reports the number of records.
    pub len: usize,
    pub is_record: bool,
}

#[derive(Clone, Debug)]
pub struct Var {
    pub name: String,
    pub dims: Vec<usize>,
    pub nc_type: u32,
    pub attrs: HashMap<String, AttrValue>,
    vsize: usize,
    begin: u64,
}

impl Var {
    /// Byte offset of the variable's data in the file.
    pub fn begin(&self) -> u64 {
        self.begin
    }
}

#[allow(dead_code)] // `version` and the lookup helpers serve the tests and future callers
pub struct NetCdf3<'a> {
    data: &'a [u8],
    version: u8,
    pub dims: Vec<Dim>,
    pub attrs: HashMap<String, AttrValue>,
    pub vars: Vec<Var>,
    numrecs: usize,
    pub(crate) record_size: usize,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.data.len() {
            return Err("NetCDF header truncated".into());
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Result<u64, String> {
        let b = self.take(8)?;
        Ok(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    fn count(&mut self, version: u8) -> Result<usize, String> {
        Ok(if version == 5 {
            self.u64()? as usize
        } else {
            self.u32()? as usize
        })
    }
    fn pad(&mut self) {
        self.pos = (self.pos + 3) & !3;
    }
    fn name(&mut self, version: u8) -> Result<String, String> {
        let n = self.count(version)?;
        let s = self.take(n)?;
        self.pad();
        Ok(String::from_utf8_lossy(s).into_owned())
    }
}

pub(crate) fn type_size(nc_type: u32) -> Result<usize, String> {
    Ok(match nc_type {
        1 | 2 | 7 => 1,
        3 | 8 => 2,
        4 | 5 | 9 => 4,
        6 | 10 | 11 => 8,
        t => return Err(format!("unknown NetCDF type {t}")),
    })
}

/// Decode big-endian values of a NetCDF type (no packing applied).
pub(crate) fn decode(nc_type: u32, bytes: &[u8]) -> Result<Vec<f64>, String> {
    let sz = type_size(nc_type)?;
    Ok(bytes
        .chunks_exact(sz)
        .map(|c| match nc_type {
            1 => c[0] as i8 as f64,
            2 | 7 => c[0] as f64,
            3 => i16::from_be_bytes([c[0], c[1]]) as f64,
            8 => u16::from_be_bytes([c[0], c[1]]) as f64,
            4 => i32::from_be_bytes([c[0], c[1], c[2], c[3]]) as f64,
            9 => u32::from_be_bytes([c[0], c[1], c[2], c[3]]) as f64,
            5 => f32::from_be_bytes([c[0], c[1], c[2], c[3]]) as f64,
            6 => f64::from_be_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]),
            10 => i64::from_be_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) as f64,
            _ => u64::from_be_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) as f64,
        })
        .collect())
}

fn read_attrs(c: &mut Cursor, version: u8) -> Result<HashMap<String, AttrValue>, String> {
    let tag = c.u32()?;
    let n = c.count(version)?;
    let mut out = HashMap::new();
    if tag == 0 {
        return Ok(out);
    }
    if tag != NC_ATTRIBUTE {
        return Err("bad NetCDF attribute list".into());
    }
    for _ in 0..n {
        let name = c.name(version)?;
        let nc_type = c.u32()?;
        let nelems = c.count(version)?;
        let sz = type_size(nc_type)?;
        let bytes = c.take(nelems * sz)?;
        c.pad();
        let value = if nc_type == 2 {
            AttrValue::Text(
                String::from_utf8_lossy(bytes)
                    .trim_end_matches('\0')
                    .to_owned(),
            )
        } else {
            AttrValue::Numbers(decode(nc_type, bytes)?)
        };
        out.insert(name, value);
    }
    Ok(out)
}

impl<'a> NetCdf3<'a> {
    /// True when `data` starts with a classic NetCDF magic number.
    pub fn is_netcdf3(data: &[u8]) -> bool {
        data.len() >= 4 && &data[..3] == b"CDF" && matches!(data[3], 1 | 2 | 5)
    }

    pub fn parse(data: &'a [u8]) -> Result<Self, String> {
        if !Self::is_netcdf3(data) {
            return Err("not a classic NetCDF file".into());
        }
        let version = data[3];
        let mut c = Cursor { data, pos: 4 };
        let numrecs = c.count(version)?;
        // Dimensions.
        let tag = c.u32()?;
        let ndims = c.count(version)?;
        let mut dims = Vec::new();
        if tag == NC_DIMENSION {
            for _ in 0..ndims {
                let name = c.name(version)?;
                let len = c.count(version)?;
                dims.push(Dim {
                    name,
                    len: if len == 0 { numrecs } else { len },
                    is_record: len == 0,
                });
            }
        } else if tag != 0 {
            return Err("bad NetCDF dimension list".into());
        }
        let attrs = read_attrs(&mut c, version)?;
        // Variables.
        let tag = c.u32()?;
        let nvars = c.count(version)?;
        let mut vars = Vec::new();
        if tag == NC_VARIABLE {
            for _ in 0..nvars {
                let name = c.name(version)?;
                let nd = c.count(version)?;
                if nd > data.len() / 4 { return Err("Invalid NetCDF rank".into()); }
                let mut vd = Vec::with_capacity(nd);
                for _ in 0..nd {
                    let id = c.count(version)?;
                    if id >= dims.len() { return Err("Invalid NetCDF dimension".into()); }
                    vd.push(id);
                }
                let vattrs = read_attrs(&mut c, version)?;
                let nc_type = c.u32()?;
                let vsize = c.count(version)?;
                let begin = if version == 1 {
                    c.u32()? as u64
                } else {
                    c.u64()?
                };
                vars.push(Var {
                    name,
                    dims: vd,
                    nc_type,
                    attrs: vattrs,
                    vsize,
                    begin,
                });
            }
        } else if tag != 0 {
            return Err("bad NetCDF variable list".into());
        }
        let record_vars: Vec<&Var> = vars
            .iter()
            .filter(|v| v.dims.first().is_some_and(|&d| dims[d].is_record))
            .collect();
        let record_size = if record_vars.len() == 1 {
            record_vars[0].vsize // a lone record variable is not padded
        } else {
            record_vars.iter().map(|v| v.vsize).sum()
        };
        Ok(Self {
            data,
            version,
            dims,
            attrs,
            vars,
            numrecs,
            record_size,
        })
    }

    #[allow(dead_code)]
    pub fn var(&self, name: &str) -> Option<&Var> {
        self.vars.iter().find(|v| v.name == name)
    }

    /// Shape of a variable in elements per dimension.
    pub fn shape(&self, v: &Var) -> Vec<usize> {
        v.dims.iter().map(|&d| self.dims[d].len).collect()
    }

    /// Dimension names of a variable.
    #[allow(dead_code)]
    pub fn dim_names(&self, v: &Var) -> Vec<&str> {
        v.dims.iter().map(|&d| self.dims[d].name.as_str()).collect()
    }

    /// Read a whole variable as f64 (row-major, record dimension first), with
    /// packing attributes applied and fill values turned into NaN.
    pub fn read_f64(&self, v: &Var) -> Result<Vec<f64>, String> {
        let sz = type_size(v.nc_type)?;
        let shape = self.shape(v);
        let is_record = v.dims.first().is_some_and(|&d| self.dims[d].is_record);
        let mut raw = Vec::new();
        if is_record {
            let per_rec = shape.iter().skip(1).product::<usize>() * sz;
            for r in 0..self.numrecs {
                let start = v.begin as usize + r * self.record_size;
                if start + per_rec > self.data.len() {
                    return Err(format!("variable {} runs past the end of the file", v.name));
                }
                raw.extend_from_slice(&self.data[start..start + per_rec]);
            }
        } else {
            let n = shape.iter().product::<usize>() * sz;
            let start = v.begin as usize;
            if start + n > self.data.len() {
                return Err(format!("variable {} runs past the end of the file", v.name));
            }
            raw.extend_from_slice(&self.data[start..start + n]);
        }
        self.decode_raw(v, &raw)
    }

    /// Decode raw bytes of (part of) a variable with its packing attributes
    /// applied and fill values turned into NaN.
    pub fn decode_raw(&self, v: &Var, raw: &[u8]) -> Result<Vec<f64>, String> {
        let mut vals = decode(v.nc_type, raw)?;
        let fill = v
            .attrs
            .get("_FillValue")
            .and_then(AttrValue::as_f64)
            .or_else(|| v.attrs.get("missing_value").and_then(AttrValue::as_f64));
        let scale = v
            .attrs
            .get("scale_factor")
            .and_then(AttrValue::as_f64)
            .unwrap_or(1.0);
        let offset = v
            .attrs
            .get("add_offset")
            .and_then(AttrValue::as_f64)
            .unwrap_or(0.0);
        for x in &mut vals {
            if fill.is_some_and(|f| *x == f) {
                *x = f64::NAN;
            } else {
                *x = *x * scale + offset;
            }
        }
        Ok(vals)
    }

    #[allow(dead_code)]
    pub fn version(&self) -> u8 {
        self.version
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny CDF-1 file written by hand: dims lat(2), lon(3), time(record);
    /// variables lat(lat) float, tec(time, lat, lon) short with scale 0.1,
    /// two records.
    fn sample() -> Vec<u8> {
        let mut b = Vec::new();
        let u32be = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_be_bytes());
        let name = |b: &mut Vec<u8>, s: &str| {
            u32be(b, s.len() as u32);
            b.extend_from_slice(s.as_bytes());
            while !b.len().is_multiple_of(4) {
                b.push(0);
            }
        };
        b.extend_from_slice(b"CDF\x01");
        u32be(&mut b, 2); // numrecs
        u32be(&mut b, NC_DIMENSION);
        u32be(&mut b, 3);
        name(&mut b, "lat");
        u32be(&mut b, 2);
        name(&mut b, "lon");
        u32be(&mut b, 3);
        name(&mut b, "time");
        u32be(&mut b, 0);
        // global attributes: title
        u32be(&mut b, NC_ATTRIBUTE);
        u32be(&mut b, 1);
        name(&mut b, "title");
        u32be(&mut b, 2);
        u32be(&mut b, 4);
        b.extend_from_slice(b"test");
        // variables
        u32be(&mut b, NC_VARIABLE);
        u32be(&mut b, 2);
        // lat
        name(&mut b, "lat");
        u32be(&mut b, 1);
        u32be(&mut b, 0);
        u32be(&mut b, 0);
        u32be(&mut b, 0); // no attrs
        u32be(&mut b, 5); // float
        u32be(&mut b, 8); // vsize
        let lat_begin_pos = b.len();
        u32be(&mut b, 0); // begin, patched below
                          // tec
        name(&mut b, "tec");
        u32be(&mut b, 3);
        u32be(&mut b, 2);
        u32be(&mut b, 0);
        u32be(&mut b, 1);
        u32be(&mut b, NC_ATTRIBUTE);
        u32be(&mut b, 2);
        name(&mut b, "scale_factor");
        u32be(&mut b, 6);
        u32be(&mut b, 1);
        b.extend_from_slice(&0.1f64.to_be_bytes());
        name(&mut b, "_FillValue");
        u32be(&mut b, 3);
        u32be(&mut b, 1);
        b.extend_from_slice(&(-1i16).to_be_bytes());
        b.extend_from_slice(&[0, 0]); // pad
        u32be(&mut b, 3); // short
        u32be(&mut b, 12); // vsize: 6 shorts = 12 bytes per record
        let tec_begin_pos = b.len();
        u32be(&mut b, 0);
        // data
        let lat_begin = b.len() as u32;
        b.extend_from_slice(&10.0f32.to_be_bytes());
        b.extend_from_slice(&20.0f32.to_be_bytes());
        let tec_begin = b.len() as u32;
        for v in [1i16, 2, 3, 4, 5, -1, 10, 20, 30, 40, 50, 60] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        b[lat_begin_pos..lat_begin_pos + 4].copy_from_slice(&lat_begin.to_be_bytes());
        b[tec_begin_pos..tec_begin_pos + 4].copy_from_slice(&tec_begin.to_be_bytes());
        b
    }

    #[test]
    fn parses_hand_made_classic_file() {
        let bytes = sample();
        let nc = NetCdf3::parse(&bytes).unwrap();
        assert_eq!(nc.version(), 1);
        assert_eq!(nc.dims.len(), 3);
        assert_eq!(
            nc.attrs.get("title").and_then(AttrValue::as_text),
            Some("test")
        );
        let lat = nc.var("lat").unwrap();
        assert_eq!(nc.read_f64(lat).unwrap(), vec![10.0, 20.0]);
        let tec = nc.var("tec").unwrap();
        assert_eq!(nc.shape(tec), vec![2, 2, 3]);
        assert_eq!(nc.dim_names(tec), vec!["time", "lat", "lon"]);
        let v = nc.read_f64(tec).unwrap();
        assert_eq!(v.len(), 12);
        assert!((v[0] - 0.1).abs() < 1e-9 && (v[4] - 0.5).abs() < 1e-9);
        assert!(v[5].is_nan());
        assert!((v[11] - 6.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_other_formats() {
        assert!(NetCdf3::parse(b"\x89HDF\r\n\x1a\n").is_err());
        assert!(!NetCdf3::is_netcdf3(b"CDF\x03"));
    }
}

#[cfg(test)]
mod wam_tests {
    use super::*;

    /// Checks the reader against a real WAM-IPE `wam_fixed_height` file whose
    /// values were taken with scipy; run with
    /// `TRAYZERS_WAM_SAMPLE=/path/to/file.nc cargo test -- --ignored wam_file`.
    #[test]
    #[ignore]
    fn wam_file_matches_reference_values() {
        let Ok(path) =
            std::env::var("TRAYZERS_WAM_SAMPLE").or_else(|_| std::env::var("AZD_WAM_SAMPLE"))
        else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let nc = NetCdf3::parse(&bytes).unwrap();
        assert_eq!(nc.version(), 1);
        let names: Vec<&str> = nc.dims.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["lon", "lat", "hlevs", "time"]);
        let lon = nc.read_f64(nc.var("lon").unwrap()).unwrap();
        assert_eq!(&lon[..3], &[0.0, 4.0, 8.0]);
        let lat = nc.read_f64(nc.var("lat").unwrap()).unwrap();
        assert_eq!(lat[0], -90.0);
        let den_var = nc.var("den").unwrap();
        assert_eq!(nc.shape(den_var), vec![1, 91, 91, 90]);
        assert_eq!(
            den_var.attrs.get("units").and_then(AttrValue::as_text),
            Some("kg m^-3")
        );
        let den = nc.read_f64(den_var).unwrap();
        let at = |h: usize, i: usize, j: usize| den[(h * 91 + i) * 90 + j];
        assert!(
            (at(0, 45, 0) - 4.121623646824446e-07).abs() < 1e-13,
            "{}",
            at(0, 45, 0)
        );
        assert!(
            (at(50, 10, 20) - 8.105637065410412e-14).abs() < 1e-20,
            "{}",
            at(50, 10, 20)
        );
        assert_eq!(at(90, 90, 89), 0.0);
        let time = nc.read_f64(nc.var("time").unwrap()).unwrap();
        assert!((time[0] - 20798.88194444).abs() < 1e-6);
    }
}
