//! Numeric subset shared by 4nec2 SY and AutoEZ. Never run a workbook, macro
//! or shell command. Unknown identifiers and unsupported functions are errors.
use std::collections::HashMap;
pub(super) type Vars = HashMap<String, f64>;

pub(super) fn awg(n: f64) -> f64 {
    0.000127 * 92_f64.powf((36. - n) / 39.)
}

pub(super) fn eval(s: &str, vars: &Vars, excel: bool) -> Result<f64, String> {
    if let Some(v) = super::parse_num(s) {
        return Ok(v);
    }
    if s.len() > 2048 {
        return Err("formula too long".into());
    }
    let s = s
        .trim()
        .trim_start_matches('=')
        .replace('$', "")
        .to_ascii_uppercase();
    let mut p = Parser { s: &s, vars, excel };
    let result = p.expr(0, 0)?;
    if !p.s.trim().is_empty() {
        return Err(format!("unexpected text {:?}", p.s));
    }
    Ok(result)
}

struct Parser<'a> {
    s: &'a str,
    vars: &'a Vars,
    excel: bool,
}
impl Parser<'_> {
    fn take(&mut self, tok: &str) -> bool {
        self.s = self.s.trim_start();
        if let Some(s) = self.s.strip_prefix(tok) {
            self.s = s;
            true
        } else {
            false
        }
    }
    fn expr(&mut self, min: u8, d: u8) -> Result<f64, String> {
        if d > 48 {
            return Err("formula nested too deeply".into());
        }
        let mut a = if self.take("-") {
            -self.expr(4, d + 1)?
        } else if self.take("+") {
            self.expr(4, d + 1)?
        } else if self.take("(") {
            let a = self.expr(0, d + 1)?;
            if !self.take(")") {
                return Err("missing closing parenthesis".into());
            }
            a
        } else if self.excel && self.take("\"X\"") {
            1.
        } else if self.excel && self.take("\"\"") {
            0.
        } else if self
            .s
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        {
            let end = self
                .s
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(self.s.len());
            let name = &self.s[..end];
            self.s = &self.s[end..];
            if self.take("(") {
                let mut args = vec![];
                if !self.take(")") {
                    loop {
                        args.push(self.expr(0, d + 1)?);
                        if self.take(")") {
                            break;
                        }
                        if !self.take(",") {
                            return Err(format!("invalid arguments to {name}"));
                        }
                    }
                }
                self.function(name, &args)?
            } else {
                match name {
                    "PI" => std::f64::consts::PI,
                    "TRUE" => 1.,
                    "FALSE" => 0.,
                    _ => *self
                        .vars
                        .get(name)
                        .ok_or_else(|| format!("unknown variable {name}"))?,
                }
            }
        } else {
            let mut len = 0;
            let b = self.s.as_bytes();
            while b.get(len).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                len += 1
            }
            if len == 0 {
                return Err(format!("expected a number near {:?}", self.s));
            }
            if matches!(b.get(len), Some(b'E' | b'D')) {
                len += 1;
                if matches!(b.get(len), Some(b'+' | b'-')) {
                    len += 1
                }
                while b.get(len).is_some_and(u8::is_ascii_digit) {
                    len += 1
                }
            }
            let v = super::parse_num(&self.s[..len]).ok_or("invalid number")?;
            self.s = &self.s[len..];
            let mut v = v;
            if !self.excel {
                for (unit, scale) in [
                    ("MM", 0.001),
                    ("CM", 0.01),
                    ("FT", 0.3048),
                    ("IN", 0.0254),
                    ("PF", 1e-12),
                    ("NF", 1e-9),
                    ("UH", 1e-6),
                    ("NH", 1e-9),
                    ("M", 1.),
                ] {
                    if let Some(t) = self.s.strip_prefix(unit) {
                        self.s = t;
                        v *= scale;
                        break;
                    }
                }
            }
            v
        };
        loop {
            self.s = self.s.trim_start();
            let Some((op, prec)) = [
                ("<>", 1),
                ("<=", 1),
                (">=", 1),
                ("=", 1),
                (">", 1),
                ("<", 1),
                ("+", 2),
                ("-", 2),
                ("*", 3),
                ("/", 3),
                ("^", 4),
            ]
            .into_iter()
            .find(|(op, _)| self.s.starts_with(op)) else {
                break;
            };
            if prec < min {
                break;
            }
            self.s = &self.s[op.len()..];
            let b = self.expr(prec + u8::from(op != "^"), d + 1)?;
            a = match op {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" => a / b,
                "^" => a.powf(b),
                "=" => (a == b) as u8 as f64,
                "<>" => (a != b) as u8 as f64,
                ">" => (a > b) as u8 as f64,
                "<" => (a < b) as u8 as f64,
                "<=" => (a <= b) as u8 as f64,
                _ => (a >= b) as u8 as f64,
            };
        }
        if !a.is_finite() {
            return Err("non-finite formula result".into());
        }
        Ok(a)
    }
    fn function(&self, name: &str, args: &[f64]) -> Result<f64, String> {
        let rad = |x: f64| if self.excel { x } else { x.to_radians() };
        let angle = |x: f64| if self.excel { x } else { x.to_degrees() };
        Ok(match (name, args) {
            ("PI", []) => std::f64::consts::PI,
            ("SQRT" | "SQR", [x]) => x.sqrt(),
            ("ABS", [x]) => x.abs(),
            ("SIN", [x]) => rad(*x).sin(),
            ("COS", [x]) => rad(*x).cos(),
            ("TAN", [x]) => rad(*x).tan(),
            ("ASIN", [x]) => angle(x.asin()),
            ("ACOS", [x]) => angle(x.acos()),
            ("ATAN" | "ATN", [x]) => angle(x.atan()),
            ("RADIANS", [x]) => x.to_radians(),
            ("DEGREES", [x]) => x.to_degrees(),
            ("INT", [x]) => x.floor(),
            ("ROUND", [x]) => x.round(),
            ("ROUND", [x, d]) => {
                let p = 10f64.powf(*d);
                (x * p).round() / p
            }
            ("CEILING", [x, b]) => (x / b).ceil() * b,
            ("FLOOR", [x, b]) => (x / b).floor() * b,
            ("IF", [c, a, b]) => {
                if *c != 0. {
                    *a
                } else {
                    *b
                }
            }
            ("MIN", [_, ..]) => args.iter().copied().fold(f64::INFINITY, f64::min),
            ("MAX", [_, ..]) => args.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            ("OR", [_, ..]) => args.iter().any(|x| *x != 0.) as u8 as f64,
            ("AND", [_, ..]) => args.iter().all(|x| *x != 0.) as u8 as f64,
            ("LOG", [x]) => x.log10(),
            ("LN", [x]) => x.ln(),
            ("EXP", [x]) => x.exp(),
            ("AWG", [x]) if !self.excel => awg(*x) / 2.,
            _ => return Err(format!("unsupported function or arguments for {name}")),
        })
    }
}

// Commas within functions and whitespace within grouped expressions are
// distinct from separators between NEC fields.
pub(super) fn fields(s: &str, space: bool) -> Vec<&str> {
    let mut depth = 0;
    s.split(|c: char| match c {
        '(' => {
            depth += 1;
            false
        }
        ')' => {
            depth -= 1;
            false
        }
        _ if depth == 0 => {
            if space {
                c.is_whitespace()
            } else {
                c == ','
            }
        }
        _ => false,
    })
    .collect()
}
