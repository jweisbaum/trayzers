use super::*;

fn numbers(s: &str) -> Result<Vec<f64>, String> {
    s.split_whitespace()
        .map(|v| parse_num(v).ok_or_else(|| format!("Invalid numeric field {v:?}")))
        .collect()
}
fn axis(s: &str) -> Result<Vec<f64>, String> {
    let v = numbers(s)?;
    if v.len() == 3 && v[2] == 1. {
        return Err(
            "A single angular cut cannot define a 3D pattern. Export all theta and phi angles."
                .into(),
        );
    }
    if v.len() != 3 || v[2].fract() != 0. || !(2.0..=MAX_POINTS as f64).contains(&v[2]) {
        return Err("Expected axis start, stop and sample count.".into());
    }
    Ok((0..v[2] as usize)
        .map(|i| v[0] + (v[1] - v[0]) * i as f64 / (v[2] - 1.))
        .collect())
}
pub(super) fn hfss(text: &str, opts: Options) -> Result<Vec<Imported>, String> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .peekable();
    let theta = axis(lines.next().ok_or("Missing FFD theta range")?)?;
    let phi = axis(lines.next().ok_or("Missing FFD phi range")?)?;
    let n = theta
        .len()
        .checked_mul(phi.len())
        .filter(|v| *v <= MAX_POINTS)
        .ok_or("FFD grid too large")?;
    let mut result = vec![];
    let mut count = None;
    if let Some(s) = lines
        .peek()
        .filter(|s| s.to_ascii_lowercase().starts_with("frequencies"))
    {
        count = s
            .split_whitespace()
            .last()
            .and_then(|s| s.parse::<usize>().ok());
        lines.next();
    }
    while let Some(&header) = lines.peek() {
        let mhz = if header.to_ascii_lowercase().starts_with("frequency") {
            frequency(lines.next().unwrap(), Some(1e-6))
        } else {
            opts.missing_mhz
        }
        .ok_or("Missing HFSS frequency. Enter MHz in Import settings.")?;
        let mut grid = Grid::default();
        for i in 0..n {
            let v = numbers(lines.next().ok_or("Truncated HFSS grid")?)?;
            if v.len() != 4 {
                return Err("Expected complex rEtheta and rEphi in each FFD row.".into());
            }
            grid.add(theta[i / phi.len()], phi[i % phi.len()], field(&v), true)?;
        }
        result.push(grid.finish(
            "Ansys HFSS · FFD",
            mhz,
            opts.accepted_w.map_or(Scale::Normalize, Scale::Watts),
        )?);
        if result.len() > 256 {
            return Err("Export at most 256 frequency patterns at once.".into());
        }
    }
    if result.is_empty() || count.is_some_and(|c| c != result.len()) {
        return Err("FFD frequency count mismatch.".into());
    }
    Ok(result)
}

pub(super) fn cst(text: &str) -> Result<Vec<Imported>, String> {
    let mut grid = Grid::default();
    let mut result = Vec::new();
    let mut powers = Vec::new();
    let mut power_row = Vec::new();
    let mut reading = false;
    let mut key = String::new();
    let (mut power, mut mhz) = (None, None);
    let mut shape = None;
    let mut rows = 0;
    for s in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(label) = s.strip_prefix("//") {
            key = label.to_ascii_lowercase();
            reading = key.contains("phi") && key.contains("theta") && key.contains("re(");
            continue;
        }
        if reading {
            let a = numbers(s)?;
            if a.len() != 6 {
                return Err("Expected CST phi, theta and two complex field components.".into());
            }
            grid.add(a[1], a[0], field(&a[2..]), true)?;
            rows += 1;
            if Some(rows) == shape {
                let (f, w) = powers
                    .get(result.len())
                    .copied()
                    .or_else(|| Some((mhz?, power?)))
                    .ok_or("Missing CST frequency or accepted power.")?;
                result.push(std::mem::take(&mut grid).finish(
                    "CST Studio Suite · FFS",
                    f,
                    Scale::Watts(w),
                )?);
                if result.len() > 256 {
                    return Err("Too many frequency blocks in CST file.".into());
                }
                rows = 0;
            }
        } else if key.contains("samples") && key.contains("phi") && key.contains("theta") {
            let dims = numbers(s)?;
            if dims.len() != 2 || dims.iter().any(|v| v.fract() != 0. || *v < 2.) {
                return Err("Invalid FFS dimensions.".into());
            }
            shape = Some((dims[0] * dims[1]) as usize);
        } else if key.contains("accepted") && key.contains("frequency") {
            // Some versions put each of the four values on its own line.
            power_row.extend(numbers(s)?);
            if power_row.len() == 4 {
                powers.push((power_row[3] * 1e-6, power_row[1]));
                power_row.clear();
            } else if power_row.len() > 4 {
                return Err("Invalid CST power/frequency table.".into());
            }
        } else if key.contains("accepted power") {
            power = parse_num(s);
        } else if key.trim() == "frequency" {
            mhz = parse_num(s).map(|v| v * 1e-6);
        }
    }
    if !power_row.is_empty()
        || rows != 0
        || result.is_empty()
        || !powers.is_empty() && powers.len() != result.len()
    {
        return Err(
            "Incomplete CST far-field source. Export an FFS or far-field gain table.".into(),
        );
    }
    Ok(result)
}
