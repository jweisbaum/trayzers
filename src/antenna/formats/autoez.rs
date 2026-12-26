//! AutoEZ MultiNEC tab-delimited saved models. Only the numeric design at
//! the saved frequency is evaluated. Never execute Excel or load add-ins.
use super::{decode_text, expr, eznec};
use crate::antenna::model::*;

fn units(s: &str) -> Option<f64> {
    Some(match s.to_ascii_lowercase().as_str() {
        "m" => 1.,
        "cm" => 0.01,
        "mm" => 0.001,
        "in" => 0.0254,
        "ft" => 0.3048,
        _ => return None,
    })
}
fn cell(v: &str) -> String {
    let v = v.trim();
    let v = v
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(v);
    v.strip_prefix('_')
        .unwrap_or(v)
        .trim()
        .replace("\"\"", "\"")
}
fn value<'a>(row: &'a [String], i: usize) -> &'a str {
    row.get(i).map_or("", |v| v.as_str())
}
pub(super) fn import(name: &str, data: &[u8]) -> Result<AntennaModel, String> {
    read(data).map_err(|e| {
        format!("{name} · {e}. For advanced AutoEZ models use Save Model As → EZNEC (.ez).")
    })
}
fn read(data: &[u8]) -> Result<AntennaModel, String> {
    let text = decode_text(data);
    let rows: Vec<Vec<_>> = text
        .lines()
        .map(|l| l.trim_end().split('\t').map(cell).collect())
        .collect();
    let head = rows.first().ok_or("empty AutoEZ file")?;
    let ctrl = rows
        .iter()
        .position(|r| value(r, 0) == "Controls")
        .ok_or("missing AutoEZ controls")?;
    if value(head, 0) != "MultiNEC" || ctrl < 115 || value(head, 4) != "SLT30" {
        return Err("unsupported AutoEZ layout".into());
    }
    let mhz = super::parse_num(value(head, 1)).ok_or("missing design frequency")?;
    let scale = units(value(head, 2)).ok_or("unknown coordinate units")?;
    let diam = units(value(head, 3)).ok_or("unknown wire diameter units")?;
    let first = ctrl - 90;
    let mut vars = expr::Vars::new();
    vars.insert("F".into(), mhz);
    vars.insert("W".into(), C0_M_S / 1e6 / mhz / scale);
    let mut pending = Vec::new();
    for (i, c) in "ABDEGHIJKLMNOPQSTUVXYZ".chars().enumerate() {
        let row = &rows[i + 1];
        pending.push((c.to_string(), value(row, 0)));
        pending.push((format!("A{}", (b'A' + i as u8) as char), value(row, 10)));
    }
    // Formulas can reference a later variable. Ignore unreferenced notes or
    // worksheet-only expressions but require every value used by the model.
    loop {
        let n = pending.len();
        pending.retain(|(k, s)| {
            let v = if let Some(g) = s.strip_prefix('#') {
                super::parse_num(g).map(|g| expr::awg(g) / diam)
            } else {
                expr::eval(s, &vars, true).ok()
            };
            if let Some(x) = v {
                vars.insert(k.clone(), x);
                false
            } else {
                true
            }
        });
        if pending.len() == n {
            break;
        }
    }
    let mut wires = Vec::new();
    let mut index = Vec::new();
    let mut notes=vec!["AutoEZ saved design values. Spreadsheet sweeps, optimizations, conductor coatings and worksheet transformations are omitted.".into()];
    for (line, row) in rows.iter().enumerate().take(first).skip(24) {
        if (2..=8).all(|i| value(row, i).is_empty())
            || value(row, 7).is_empty() && value(row, 2).is_empty()
        {
            continue;
        }
        let skip = value(row, 0);
        if !skip.is_empty()
            && (skip.eq_ignore_ascii_case("x") || expr::eval(skip, &vars, true)? != 0.)
        {
            index.push(None);
            continue;
        }
        let get = |i| {
            expr::eval(value(row, i), &vars, true)
                .map_err(|e| format!("wire row {} column {} · {e}", line + 1, i + 1))
        };
        let r = if let Some(n) = value(row, 7).strip_prefix('#') {
            expr::awg(expr::eval(n, &vars, true)?) / 2.
        } else {
            get(7)? * diam / 2.
        };
        let mut wire = Wire {
            a: [get(1)? * scale, get(2)? * scale, get(3)? * scale],
            b: [get(4)? * scale, get(5)? * scale, get(6)? * scale],
            radius_m: r,
            segments: 0,
            conductivity: None,
        };
        vars.insert("WIRELEN".into(), wire.length_m() / scale);
        if !value(row, 8).is_empty() {
            let n = expr::eval(value(row, 8), &vars, true)?;
            if !(0.0..=100000.).contains(&n) {
                return Err("invalid AutoEZ segment count".into());
            }
            wire.segments = n.round() as usize;
        }
        index.push(Some(wires.len()));
        wires.push(wire);
    }
    let place = |row: &[String]| -> Result<Place, String> {
        let n = expr::eval(value(row, 0), &vars, true)?;
        let i = (n as usize)
            .checked_sub(1)
            .and_then(|i| index.get(i))
            .copied()
            .flatten()
            .ok_or("unavailable wire number")?;
        let pct = expr::eval(value(row, 1), &vars, true)?;
        if !(0.0..=100.).contains(&pct) {
            return Err("invalid position on wire".into());
        }
        let seg = wires[i].segments;
        Ok(if seg == 0 {
            Place {
                wire: i,
                t: pct / 100.,
            }
        } else {
            Place::segment_centre(i, eznec::ez_segment(pct, seg), seg)
        })
    };
    let mut sources = vec![];
    let mut loads = vec![];
    for row in &rows[first..first + 30] {
        let kind = match value(row, 4) {
            "I" => SourceKind::Current,
            "V" => SourceKind::Voltage,
            _ => continue,
        };
        if value(row, 0).starts_with('V') {
            return Err("virtual feed networks need an EZNEC export".into());
        }
        let at = place(row)?;
        let magnitude = expr::eval(value(row, 2), &vars, true)?;
        let phase_deg = if value(row, 3).is_empty() {
            0.
        } else {
            expr::eval(value(row, 3), &vars, true)?
        };
        sources.push(Source {
            at,
            kind,
            magnitude,
            phase_deg,
        });
    }
    for row in &rows[first + 30..first + 60] {
        if value(row, 1).is_empty() {
            continue;
        }
        let skip = value(row, 12);
        if !skip.is_empty() && (skip == "X" || expr::eval(skip, &vars, true)? != 0.) {
            continue;
        }
        let at = place(row)?;
        let val = |i| {
            if value(row, i).is_empty() {
                Ok(0.)
            } else {
                expr::eval(value(row, i), &vars, true)
            }
        };
        let (r, l_h, c_f) = (val(2)?, val(3)? * 1e-6, val(4)? * 1e-12);
        let kind = match value(row, 6) {
            "Ser" => LoadKind::SeriesRlc { r, l_h, c_f },
            "Par" => LoadKind::ParallelRlc { r, l_h, c_f },
            _ => return Err("unsupported AutoEZ load".into()),
        };
        loads.push(Load { at, kind });
    }
    if rows[first + 60..ctrl]
        .iter()
        .any(|r| !value(r, 1).is_empty())
    {
        return Err("transmission lines need an EZNEC export".into());
    }
    let ground = match value(&rows[ctrl], 3) {
        "2" => Ground::FreeSpace,
        "4" => {
            notes.push("Using average real ground for this AutoEZ model.".into());
            Ground::Real {
                eps_r: 13.,
                sigma: 0.005,
            }
        }
        _ => return Err("unknown AutoEZ ground setting".into()),
    };
    Ok(AntennaModel {
        title: value(&rows[23], 1).into(),
        freq_mhz: mhz,
        wires,
        sources,
        loads,
        lines: vec![],
        ground,
        conductivity: None,
        notes,
    })
}

#[cfg(test)]
#[test]
fn saved_weq_design() {
    let mut rows = vec![""; 116];
    rows[0] = "MultiNEC\t14.2\tft\tin\tSLT30";
    rows[2] = "_16";
    rows[23] = "\t_Test dipole";
    rows[24] = "\t_= -B\t_0\t_12\t_=B\t_0\t_12\t_#12\t_21";
    rows[25] = "_1\t_50\t_1\t_0\t_V";
    rows[115] = "Controls\tFALSE\tTRUE\t2";
    let m = import("x.weq", rows.join("\n").as_bytes()).unwrap();
    m.validate().unwrap();
    assert_eq!(m.title, "Test dipole");
    assert_eq!(m.wires[0].length_m(), 32. * 0.3048);
    assert_eq!(m.sources[0].at.t, 0.5);
    rows[24] = "\t_=MACRO()\t_0\t_12\t_=B\t_0\t_12\t_#12\t_21";
    assert!(import("x.weq", rows.join("\n").as_bytes()).is_err());
}
