//! openEMS NF2FF output, with either compound complex (theta, phi) or
//! legacy real and imaginary (phi, theta) datasets. Angles are radians.
use super::*;
use hdf5_reader::{Dataset, Datatype, Hdf5File};

fn err(e: impl std::fmt::Display) -> String {
    format!("openEMS NF2FF · {e}")
}
fn real(ds: Dataset, shape: Option<&[u64]>) -> Result<Vec<f64>, String> {
    if shape.map_or_else(
        || ds.shape().len() != 1 || ds.shape()[0] > MAX_POINTS as u64,
        |s| ds.shape() != s,
    ) {
        return Err(err("Unexpected dataset dimensions."));
    }
    match ds.dtype() {
        Datatype::FloatingPoint { size: 4, .. } => Ok(ds
            .read_array::<f32>()
            .map_err(err)?
            .iter()
            .map(|x| *x as f64)
            .collect()),
        Datatype::FloatingPoint { size: 8, .. } => Ok(ds
            .read_array::<f64>()
            .map_err(err)?
            .iter()
            .copied()
            .collect()),
        _ => Err(err("Expected floating-point samples.")),
    }
}
fn powers(file: &Hdf5File, dir: &str, i: usize, nt: usize, np: usize) -> Result<Vec<f64>, String> {
    let path = format!("/nf2ff/{dir}/FD/f{i}");
    if let Ok(ds) = file.dataset(&path) {
        let Datatype::Compound { fields, size } = ds.dtype() else {
            return Err(err("Expected complex field components."));
        };
        if ds.shape() != [nt as u64, np as u64]
            || !matches!(size, 8 | 16)
            || fields.len() != 2
            || fields.iter().enumerate().any(|(k, f)| {
                f.name != ["r", "i"][k]
                    || f.byte_offset as usize != k * (*size as usize / 2)
                    || !matches!(f.datatype,Datatype::FloatingPoint{size:n,..} if n as u32*2==*size)
            })
        {
            return Err(err("Unknown complex field layout."));
        }
        let bytes = ds.read_native_bytes().map_err(err)?;
        let part = |b: &[u8]| {
            if b.len() == 8 {
                f64::from_ne_bytes(b.try_into().unwrap())
            } else {
                f32::from_ne_bytes(b.try_into().unwrap()) as f64
            }
        };
        Ok(bytes
            .chunks_exact(*size as usize)
            .map(|b| {
                let (r, i) = b.split_at(b.len() / 2);
                part(r).hypot(part(i)).powi(2)
            })
            .collect())
    } else {
        let read = |part: &str| {
            real(
                file.dataset(&format!("{path}_{part}")).map_err(err)?,
                Some(&[np as u64, nt as u64]),
            )
        };
        let (r, im) = (read("real")?, read("imag")?);
        Ok((0..nt * np)
            .map(|k| {
                let l = k % np * nt + k / np;
                r[l].hypot(im[l]).powi(2)
            })
            .collect())
    }
}
pub(super) fn read(data: &[u8]) -> Result<Vec<Imported>, String> {
    let f = Hdf5File::from_bytes(data).map_err(err)?;
    let group = f
        .group("/nf2ff")
        .map_err(|_| err("Use CalcNF2FF results, not a raw field dump."))?;
    let attr = |name: &str| -> Result<Vec<f64>, String> {
        let a = group.attribute(name).map_err(err)?;
        match a.datatype {
            Datatype::FloatingPoint { size: 4, .. } => Ok(a
                .read_1d::<f32>()
                .map_err(err)?
                .into_iter()
                .map(f64::from)
                .collect()),
            Datatype::FloatingPoint { size: 8, .. } => a.read_1d::<f64>().map_err(err),
            _ => Err(err("Invalid frequency or directivity attribute.")),
        }
    };
    let freq = attr("Frequency")?;
    let dmax = attr("Dmax")?;
    let theta = real(f.dataset("/Mesh/theta").map_err(err)?, None)?;
    let phi = real(f.dataset("/Mesh/phi").map_err(err)?, None)?;
    let (nt, np) = (theta.len(), phi.len());
    if nt < 2
        || np < 3
        || nt.checked_mul(np).is_none_or(|n| n > MAX_POINTS)
        || freq.len() != dmax.len()
        || freq.is_empty()
        || freq.len() > 256
    {
        return Err(err("Unexpected grid dimensions or frequencies."));
    }
    freq.iter()
        .enumerate()
        .map(|(i, hz)| {
            let v = powers(&f, "E_theta", i, nt, np)?;
            let h = powers(&f, "E_phi", i, nt, np)?;
            if v.len() != nt * np || h.len() != v.len() {
                return Err(err("Truncated electric field."));
            }
            let mut grid = Grid::default();
            for (j, t) in theta.iter().enumerate() {
                for (k, a) in phi.iter().enumerate() {
                    let idx = j * np + k;
                    grid.add(
                        t.to_degrees(),
                        a.to_degrees(),
                        components(v[idx], h[idx]),
                        true,
                    )?;
                }
            }
            grid.finish("openEMS · NF2FF", hz * 1e-6, Scale::Dmax(dmax[i]))
        })
        .collect()
}
