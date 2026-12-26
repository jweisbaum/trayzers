use super::*;

struct Columns {
    separator: Option<char>,
    theta: usize,
    elevation: bool,
    phi: usize,
    rad: [bool; 2],
    gain: usize,
    hv: Option<(usize, usize)>,
    freq: Option<(usize, f64)>,
    scale: Scale,
    format: &'static str,
}
fn split(s: &str, sep: Option<char>) -> Vec<&str> {
    if let Some(c) = sep {
        s.split(c).map(|s| s.trim().trim_matches('"')).collect()
    } else {
        s.split_whitespace().collect()
    }
}
fn canon(s: &str) -> String {
    s.to_lowercase()
        .replace('θ', "theta")
        .replace(['φ', 'ϕ'], "phi")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}
fn header(s: &str, feko: bool) -> Option<Columns> {
    let s = s.trim_start_matches(['#', '%', ' ']);
    if feko {
        let label = canon(s);
        if !label.starts_with("thetaphi") {
            return None;
        }
        let scale = if label.contains("gaintotal") {
            Scale::Gain
        } else if label.contains("directivitytotal") {
            Scale::Directivity
        } else {
            return None;
        };
        return Some(Columns {
            separator: None,
            theta: 0,
            phi: 1,
            elevation: false,
            rad: [false; 2],
            gain: 8,
            hv: Some((6, 7)),
            freq: None,
            scale,
            format: "Altair FEKO · FFE",
        });
    }
    let sep = [';', '\t', ','].into_iter().find(|c| s.contains(*c));
    // CST pads units and component names with blanks inside the parentheses.
    let mut depth = 0;
    let clean: String = s
        .chars()
        .filter(|&c| {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                _ => {}
            }
            depth == 0 || !c.is_whitespace()
        })
        .collect();
    let clean = clean
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" [", "[")
        .replace(" (", "(");
    let clean = if sep == Some('\t') { s } else { clean.as_str() };
    let names: Vec<_> = split(clean, sep).into_iter().map(canon).collect();
    let axis = |key: &str| {
        names.iter().position(|n| {
            n.strip_prefix(key)
                .is_some_and(|r| matches!(r, "" | "deg" | "degrees" | "degree" | "rad" | "radians"))
        })
    };
    let theta = axis("theta")
        .or_else(|| axis("elevation"))
        .or_else(|| axis("el"))?;
    let phi = axis("phi")
        .or_else(|| axis("azimuth"))
        .or_else(|| axis("az"))?;
    let freq = names
        .iter()
        .enumerate()
        .find(|(_, v)| v.starts_with("freq") || v.starts_with("f") && unit(v).is_some())
        .and_then(|(i, v)| unit(v).map(|u| (i, u)));
    let power = |n: &str| {
        n.contains("db")
            && (n.contains("gain")
                || n.contains("directivity")
                || n.contains("absdir")
                || n.contains("dbdir")
                || n.starts_with("dbi")
                || matches!(n, "gdbi" | "gdb" | "ddbi"))
    };
    let gain = names.iter().position(|n| {
        power(n)
            && ![
                "theta",
                "phi",
                "phase",
                "rhcp",
                "lhcp",
                "horizontal",
                "vertical",
                "axial",
                "cross",
                "normalized",
                "relative",
            ]
            .iter()
            .any(|k| n.contains(k))
    })?;
    let component = |k: &str, alt: &str| {
        names.iter().position(|n| {
            !n.contains("phase") && n.contains("db") && (n.contains(k) || n.contains(alt))
        })
    };
    let hv = component("theta", "vertical").zip(component("phi", "horizontal"));
    let n = &names[gain];
    let scale = if n == "ddbi" || n.contains("dir") && !n.contains("gain") {
        Scale::Directivity
    } else {
        Scale::Gain
    };
    let format = if n.contains("emw") || n.contains("ewfd") {
        "COMSOL RF"
    } else if n.starts_with("db") && n.contains("total") {
        "Ansys HFSS"
    } else if n.starts_with("abs") {
        "CST Studio Suite"
    } else if s.to_lowercase().contains("an-sof") {
        "AN-SOF"
    } else {
        "Far-field table"
    };
    Some(Columns {
        separator: sep,
        theta,
        elevation: !names[theta].starts_with("theta"),
        phi,
        rad: [names[theta].contains("rad"), names[phi].contains("rad")],
        gain,
        hv,
        freq,
        scale,
        format,
    })
}
fn missing() -> String {
    "Missing frequency. Enter MHz under Import or include it in the filename, for example dipole_14.2MHz.csv.".into()
}

pub(super) fn parse(text: &str, opts: Options, feko: bool) -> Result<Vec<Imported>, String> {
    let mut meta = None;
    let mut heading = None;
    let mut grids = BTreeMap::new();
    let mut points = 0;
    let mut brand = None;
    for (k, s) in text.lines().enumerate() {
        let line = s.trim();
        if line.is_empty() || line.starts_with("---") {
            continue;
        }
        if !line.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | '"')) {
            let lower = line.to_ascii_lowercase();
            if lower.contains("an-sof") {
                brand = Some("AN-SOF")
            }
            if lower.contains("comsol") {
                brand = Some("COMSOL RF")
            }
            if feko && lower.starts_with("#coordinate system:") && !lower.contains("spherical") {
                return Err("Export spherical FEKO data in theta and phi.".into());
            }
            if lower.contains("freq") && !lower.contains("theta") && !lower.contains("phi") {
                if let Some(f) = frequency(line, if feko { Some(1e-6) } else { None }) {
                    meta = Some(f);
                    continue;
                }
            }
        }
        if !line.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.')) {
            if let Some(h) = header(line, feko) {
                heading = Some(h);
                continue;
            }
            if line.starts_with(['#', '%', '!', '/']) || !line.starts_with('"') {
                continue;
            }
        }
        let Some(h) = heading.as_ref() else { continue };
        let fields = split(line, h.separator);
        let get = |idx: usize| -> Result<f64, String> {
            let s = fields.get(idx).copied().unwrap_or("");
            let s = if h.separator == Some(';') {
                s.replace(',', ".")
            } else {
                s.to_string()
            };
            parse_num(&s)
                .ok_or_else(|| format!("Invalid field on line {}, column {}.", k + 1, idx + 1))
        };
        let power = |i: usize| -> Result<f64, String> {
            if fields.get(i).is_some_and(|s| {
                s.eq_ignore_ascii_case("-inf") || s.eq_ignore_ascii_case("-infinity")
            }) {
                Ok(0.)
            } else {
                get(i).map(linear)
            }
        };
        let ang = |i, rad| -> Result<f64, String> {
            let a = get(i)?;
            Ok(if rad { a.to_degrees() } else { a })
        };
        let theta = ang(h.theta, h.rad[0])?;
        let phi = ang(h.phi, h.rad[1])?;
        let mhz = match h.freq {
            Some((i, u)) => get(i)? * u,
            None => meta.or(opts.missing_mhz).ok_or_else(missing)?,
        };
        let mut g = [power(h.gain)?, 0., 0.];
        if let Some((v, w)) = h.hv {
            g[1] = power(v)?;
            g[2] = power(w)?
        }
        let (grid, scale, label) = grids
            .entry(mhz.to_bits())
            .or_insert_with(|| (Grid::default(), h.scale, h.format));
        if std::mem::discriminant(scale) != std::mem::discriminant(&h.scale) || *label != h.format {
            return Err("Mixed gain and directivity blocks.".into());
        }
        grid.add(
            if h.elevation { 90. - theta } else { theta },
            phi,
            g,
            h.hv.is_some(),
        )?;
        points += 1;
        if grids.len() > 256 || points > MAX_POINTS {
            return Err("Split this sweep into smaller frequency files.".into());
        }
    }
    if grids.is_empty() {
        return Err("Expected a 3D table with Theta, Phi and total Gain (dBi) or Directivity (dBi). Export rectangular spherical samples.".into());
    }
    grids
        .into_iter()
        .map(|(f, (g, s, b))| g.finish(brand.unwrap_or(b), f64::from_bits(f), s))
        .collect()
}

pub(super) fn nec_output(text: &str) -> Result<Vec<Imported>, String> {
    let mut freq = None;
    let mut current = None;
    let mut rows = Grid::default();
    let mut result = vec![];
    let mut scale = Scale::Gain;
    for line in text.lines().chain([""]) {
        if current.is_some() {
            let mut iter = line.split_whitespace().take(5).map(parse_num);
            if let Some(t) = iter.next().flatten() {
                let mut next = || iter.next().flatten().ok_or("Invalid NEC radiation row.");
                let (a, v, h, g) = (next()?, next()?, next()?, next()?);
                rows.add(t, a, [linear(g), linear(v), linear(h)], true)?;
                continue;
            }
            if !rows.values.is_empty() {
                result.push(std::mem::take(&mut rows).finish(
                    "NEC radiation pattern",
                    current.take().unwrap(),
                    scale,
                )?);
                if result.len() > 256 {
                    return Err("Too many NEC patterns".into());
                }
            }
        }
        let upper = line.to_ascii_uppercase();
        if upper.contains("FREQUENCY") && upper.contains("HZ") {
            freq = frequency(&upper, None)
        }
        if upper.contains("RADIATION PATTERNS") {
            scale = Scale::Gain;
            current = Some(freq.ok_or_else(missing)?)
        }
        if upper.contains("DIRECTIVE GAIN") {
            scale = Scale::Directivity
        }
    }
    if result.is_empty() {
        return Err("No complete NEC radiation patterns found.".into());
    }
    Ok(result)
}
