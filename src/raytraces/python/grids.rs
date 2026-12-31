//! Optional job-private snapshots. Preserve native density knots, including
//! nonuniform heights. Magnetic interpolation is an explicit approximation.
use super::super::medium::Atmosphere;
use hf_raytracers::{Control, DensitySource, Geo, Medium};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

fn write(out: &mut impl Write, values: &[f64]) -> io::Result<()> {
    for value in values {
        out.write_all(&value.to_le_bytes())?;
    }
    Ok(())
}

pub(super) fn snapshot(
    dir: &Path,
    name: &str,
    air: &Atmosphere,
    ctl: &Control,
) -> io::Result<Option<Value>> {
    let magnetic = name == "field";
    let mut file =
        BufWriter::with_capacity(256 * 1024, File::create(dir.join(format!("{name}.bin")))?);
    let check = || {
        if ctl.cancelled() {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Python grid preparation cancelled",
            ))
        } else {
            Ok(())
        }
    };
    let (ny, nx, z, axis) = if magnetic {
        let levels = (air.top_km() / 50.).ceil().max(1.) as usize;
        (
            91,
            180,
            (0..=levels)
                .map(|i| air.top_km() * i as f64 / levels as f64)
                .collect::<Vec<_>>(),
            [-90., 2., -180.],
        )
    } else {
        match air.device_density() {
            Some(DensitySource::Section {
                up,
                along,
                step_km,
                columns,
            }) => {
                let nz = columns[0].len();
                let z: Vec<_> = (0..nz).map(|k| k as f64 * step_km).collect();
                write(&mut file, &z)?;
                for col in columns {
                    check()?;
                    write(&mut file, col)?;
                }
                file.flush()?;
                return Ok(Some(json!({"shape":[1,columns.len(),nz],
                    "axis":[up.0,up.1,up.2,along.0,along.1,along.2]})));
            }
            Some(DensitySource::Grid(volume)) => {
                let (ny, nx, _) = volume.native_shape();
                if ny < 2 {
                    return Ok(None);
                }
                let axis = air
                    .native_axis
                    .unwrap_or([-90., 180. / (ny - 1) as f64, -180.]);
                (ny, nx, volume.heights_km().to_vec(), axis)
            }
            _ => return Ok(None),
        }
    };
    write(&mut file, &z)?;
    // The engine owns the original nodes. Sample its vertical columns at
    // their native knots, streaming a bounded block at a time, in grid order.
    let width = z.len() * if magnetic { 3 } else { 1 };
    let block = (262144 / width).clamp(1, 1024);
    for start in (0..ny * nx).step_by(block) {
        check()?;
        let n = block.min(ny * nx - start);
        let mut rows = vec![0.; n * width];
        rows.par_chunks_mut(width).enumerate().for_each(|(i, out)| {
            if ctl.cancelled() {
                return;
            }
            let i = i + start;
            let lat = axis[0] + (i / nx) as f64 * axis[1];
            let lon = axis[2] + (i % nx) as f64 * 360. / nx as f64;
            let geo = Geo::new(lat, lon);
            if magnetic {
                for (&h, v) in z.iter().zip(out.chunks_exact_mut(3)) {
                    let b = air.field(geo.ecef(h));
                    v.copy_from_slice(&[b.0, b.1, b.2]);
                }
            } else {
                air.ne_column(geo.ecef(0.).unit(), &z, out);
            }
        });
        check()?;
        write(&mut file, &rows)?;
    }
    file.flush()?;
    Ok(Some(json!({"shape":[ny,nx,z.len()],"axis":axis})))
}
