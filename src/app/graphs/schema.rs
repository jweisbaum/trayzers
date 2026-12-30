//! Plot contracts. The picker and the builder use the same physical quantities.
//! In particular, matching units alone never makes a valid comparison.
use serde::{Deserialize, Serialize};

macro_rules! plots {
    ($($id:ident => ($group:literal, $label:literal, $hint:literal)),+ $(,)?) => {
        #[derive(Clone,Copy,PartialEq,Eq,Debug,Serialize,Deserialize)]
        pub(super) enum Kind { $($id),+ }
        impl Kind {
            pub const ALL: &'static [Self] = &[$(Self::$id),+];
            pub fn group(self)-> &'static str { match self { $(Self::$id => $group),+ } }
            pub fn label(self)-> &'static str { match self { $(Self::$id => $label),+ } }
            pub fn hint(self)-> &'static str { match self { $(Self::$id => $hint),+ } }
        }
    }
}

plots! {
 Section => ("Ray paths","Altitude vs ground range","Overlay traces along one station path. Add an electron density or plasma frequency background."),
 Curved => ("Ray paths","Curved Earth ray fan","Compare ray fans on a curved distance and altitude grid. Split panels share a scale."),
 Local3 => ("Ray paths","3D ground and cross range","Ground range, cross range and altitude in km. Requires a volume trace."),
 Geo3 => ("Ray paths","3D geographic ray paths","Longitude, latitude and altitude with a geographic base. Compare solvers or magnetic modes."),
 Ortho => ("Ray paths","Four ray projections","Plan, 3D, altitude vs longitude and altitude vs latitude for the same rays."),
 Iso => ("Ray paths","Isoionic surfaces and reflections","Choose volume rays and a 3D electron density model. Two plasma frequency surfaces, turning points and virtual heights."),
 Coast => ("Ray paths","3D rays and density profile","Geographic paths above coastlines and a logarithmic electron density profile at the transmitter."),
 Map => ("Maps and distributions","Geographic layer map","One panel per layer. Values use the original physical units or category names."),
 Polar => ("Maps and distributions","Polar coverage","Transmitter-centred projection of raytrace rasters. White cells have no data."),
 Flux => ("Maps and distributions","Polar power flux density","Requires power per unit area in dBW/m². Receiver power in dBW or dBm cannot supply this quantity."),
 Wedges => ("Maps and distributions","Penetrating elevation by azimuth","Eight 45° sectors per transmitter and one map per tracer. Only first-hop escapes count. Missing sectors stay blank."),
 Distribution => ("Maps and distributions","Layer histogram","Compare distributions of the same quantity. Each finite native grid cell contributes once."),
 Errors => ("Validation","Error maps and histograms","Choose a reference and compatible layers of the same physical quantity. Each map uses a ±40% scale. Histograms retain outliers."),
 Metrics => ("Validation","Ray error distributions","Compare matched first-hop returns against the first solver by group path, ground path, horizontal apex and vertical apex."),
 Dual => ("Validation","Group delay and relative error","Select reference and test returns at each frequency, in that order. The right axis shows absolute relative error in percent."),
 MufDiff => ("Validation","MUF difference histograms","Percentage of cases in 0.5 MHz bins. Choose matched MUF maps."),
 Reverse => ("Validation","Reversibility vs step size","Integration step in seconds vs return error in metres. Requires recorded step sizes and reverse integration errors."),
 Measured => ("Soundings","Measured ionogram and model overlay","Requires a measured intensity image indexed by frequency and virtual height."),
 Ionogram => ("Soundings","Synthetic ionogram","Synthetic O dots and X crosses. A plasma frequency profile can be added on height axes."),
 Stacked => ("Soundings","Measured and synthetic ionograms","Requires a measured intensity image and synthetic returns on shared axes."),
 Grid => ("Soundings","Ionograms over time","One panel per timestamp. Use synthesized soundings with the same vertical quantity."),
 Group => ("Soundings","Oblique group path and vertical height","Group path vs oblique frequency and virtual height vs vertical frequency. Select either or both."),
 Heights => ("Soundings","Real and virtual height","Frequency vs height with the plasma frequency profile. Model virtual heights use vertical, unmagnetized propagation."),
 Profile => ("Soundings","Electron density profile","Electron density vs altitude at the chosen site, with optional logarithmic density."),
 Time => ("Time and frequency","F2 comparison over time","Stacked h′F2 and foF2 panels. Requires a time series of measured virtual heights and critical frequencies."),
 Spectrum => ("Time and frequency","Doppler spectrogram","Requires measured intensity in dB over time and Doppler shift in Hz."),
 Muf => ("Time and frequency","MUF vs ground distance","Raytrace MUF by receiver distance."),
 Absorption => ("Time and frequency","Absorption by time of day","UTC hour vs absorption in dB. Modeled returns use crosses."),
 Scatter => ("Time and frequency","Ray measurements","Choose a pair of physical quantities recorded on the same ray."),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Metric {
    Elevation,
    Delay,
    Absorption,
    Loss,
    Power,
    Peak,
    Ground,
    Group,
}
impl Metric {
    pub const ALL: [Self; 8] = [
        Self::Elevation,
        Self::Delay,
        Self::Absorption,
        Self::Loss,
        Self::Power,
        Self::Peak,
        Self::Ground,
        Self::Group,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Elevation => "Launch elevation (°)",
            Self::Delay => "Group delay (ms)",
            Self::Absorption => "Absorption (dB)",
            Self::Loss => "Path loss (dB)",
            Self::Power => "Received power (dBm)",
            Self::Peak => "Apex height (km)",
            Self::Ground => "Ground path (km)",
            Self::Group => "Group path (km)",
        }
    }
    pub fn bit(self) -> u16 {
        1 << self as u16
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum Schema {
    Rays {
        volume: bool,
        pairs: u64,
        metrics: u16,
        vertical: bool,
        oblique: bool,
        escaped: bool,
        matched: bool,
        time: bool,
        route: String,
        keys: std::sync::Arc<Vec<ReturnKey>>,
    },
    Map {
        quantity: String,
        unit: String,
        categories: bool,
        polar: bool,
        site: String,
    },
    Volume,
    Band(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Meta {
    pub key: String,
    pub name: String,
    pub schema: Schema,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Options {
    pub kind: Kind,
    pub name: String,
    pub delay: bool,
    pub split: bool,
    pub plasma: bool,
    pub log: bool,
    pub by_mode: bool,
    pub bins: usize,
    pub cols: usize,
    pub alt: i32,
    pub low: f64,
    pub high: f64,
    pub muf: Option<f64>,
    pub x: Metric,
    pub y: Metric,
    pub site: [f64; 2],
    #[serde(default)]
    pub bearing: f64,
    #[serde(default)]
    pub launch: Option<u64>,
    #[serde(default = "full_sector")]
    pub sector: f64,
    #[serde(default = "all_elevations")]
    pub elevations: [f64; 2],
}
fn full_sector() -> f64 {
    360.
}
fn all_elevations() -> [f64; 2] {
    [0., 90.]
}
pub type ReturnKey = (i64, i64, u8, usize, Option<i64>);
impl Schema {
    pub fn frequency(&self) -> Option<i64> {
        if let Self::Rays { keys, .. } = self {
            keys.first().map(|k| k.0)
        } else {
            None
        }
    }
}
impl Options {
    pub fn new(kind: Kind, site: [f64; 2]) -> Self {
        Self {
            kind,
            name: String::new(),
            delay: kind == Kind::Stacked,
            split: kind == Kind::Curved,
            plasma: kind == Kind::Curved,
            log: true,
            by_mode: false,
            bins: 32,
            cols: if kind == Kind::Grid { 4 } else { 2 },
            alt: 300,
            low: 3.,
            high: 5.,
            muf: None,
            x: Metric::Elevation,
            y: Metric::Delay,
            site,
            bearing: 0.,
            launch: None,
            sector: full_sector(),
            elevations: all_elevations(),
        }
    }

    pub fn accepts(&self, source: &Schema) -> bool {
        use Kind::*;
        match source {
            Schema::Volume => {
                matches!(
                    self.kind,
                    Section
                        | Curved
                        | Iso
                        | Coast
                        | Map
                        | Profile
                        | Heights
                        | Group
                        | Distribution
                        | Errors
                ) || (matches!(self.kind, Ionogram | Grid) && !self.delay)
            }
            Schema::Band(_) => matches!(self.kind, Section | Curved),
            Schema::Rays {
                volume,
                pairs,
                metrics,
                vertical,
                oblique,
                escaped,
                matched,
                time,
                ..
            } => {
                let has = |m: Metric| metrics & m.bit() != 0;
                match self.kind {
                    Section | Curved => true,
                    Local3 | Geo3 | Ortho | Iso | Coast => *volume,
                    Ionogram | Grid => {
                        (self.kind != Grid || *time)
                            && if self.delay {
                                has(Metric::Delay)
                            } else {
                                *vertical
                            }
                    }
                    Heights => *vertical,
                    Group => *vertical || *oblique,
                    Metrics => *matched,
                    Dual => has(Metric::Delay),
                    Wedges => *escaped,
                    Absorption => *time && has(Metric::Absorption),
                    Scatter => {
                        self.x != self.y && pairs & (1u64 << (self.x as u8 * 8 + self.y as u8)) != 0
                    }
                    _ => false,
                }
            }
            Schema::Map {
                quantity,
                unit,
                categories,
                polar,
                ..
            } => match self.kind {
                Map => true,
                Polar => *polar,
                Distribution => !*categories,
                Muf | MufDiff => *polar && quantity == "MUF" && unit == "MHz",
                Errors => {
                    !*categories
                        && matches!(
                            unit.as_str(),
                            "MHz"
                                | "km"
                                | "m"
                                | "TECU"
                                | "el/m³"
                                | "m⁻³"
                                | "m³/m³"
                                | "W"
                                | "nT"
                                | "%"
                                | "°"
                        )
                        && !quantity.to_ascii_lowercase().contains("anomaly")
                }
                _ => false,
            },
        }
    }

    pub fn compatible(&self, a: &Schema, b: &Schema) -> bool {
        use Kind::*;
        use Schema::{Band, Map as Field, Rays, Volume};
        if !self.accepts(a) || !self.accepts(b) {
            return false;
        }
        match (a, b) {
            (
                Rays {
                    route: x, keys: k, ..
                },
                Rays {
                    route: y, keys: l, ..
                },
            ) if matches!(self.kind, Metrics | Dual) => {
                if self.kind == Dual && a.frequency() != b.frequency() {
                    return x == y;
                }
                x == y
                    && k.iter().any(|key| {
                        (self.kind != Metrics || key.3 == 1) && l.binary_search(key).is_ok()
                    })
            }
            (Rays { route: x, .. }, Rays { route: y, .. })
                if matches!(self.kind, Section | Curved | Local3 | Iso | Coast) =>
            {
                x == y
            }
            (Rays { route, .. }, Band(path)) | (Band(path), Rays { route, .. }) => {
                route.starts_with(path)
            }
            (
                Field {
                    quantity: x,
                    unit: u,
                    site: p,
                    ..
                },
                Field {
                    quantity: y,
                    unit: v,
                    site: q,
                    ..
                },
            ) if matches!(self.kind, Distribution | Errors | MufDiff) => x == y && u == v && p == q,
            (Volume, Volume) => !matches!(self.kind, Section | Curved | Iso | Coast),
            (Volume, Field { quantity, unit, .. }) | (Field { quantity, unit, .. }, Volume)
                if matches!(self.kind, Distribution | Errors) =>
            {
                quantity == "Electron density" && unit == "el/m³"
            }
            _ => true,
        }
    }

    pub fn validate(&self, list: &[Meta]) -> Result<(), String> {
        use Kind::*;
        if !(4..=200).contains(&self.bins) || !(1..=6).contains(&self.cols) {
            return Err("Choose 4 to 200 bins and 1 to 6 columns.".into());
        }
        if self.elevations[0] > self.elevations[1] {
            return Err("Minimum elevation must not exceed maximum elevation.".into());
        }
        if list.is_empty() {
            return Err("Select at least one data source.".into());
        }
        for (i, item) in list.iter().enumerate() {
            if !self.accepts(&item.schema)
                || list[..i]
                    .iter()
                    .any(|m| !self.compatible(&m.schema, &item.schema))
            {
                return Err(format!("Incompatible input for this graph · {}", item.name));
            }
        }
        let any = |f: fn(&Schema) -> bool| list.iter().any(|m| f(&m.schema));
        let ray = any(|s| matches!(s, Schema::Rays { .. }));
        let vol = any(|s| matches!(s, Schema::Volume));

        match self.kind {
            Iso | Coast if !ray || !vol => {
                Err("Select at least one 3D raytrace and one density model.".into())
            }
            Iso if self.low >= self.high => {
                Err("The second plasma frequency must be higher than the first.".into())
            }
            Dual if list.iter().any(|a| {
                list.iter()
                    .filter(|b| b.schema.frequency() == a.schema.frequency())
                    .count()
                    < 2
            }) =>
            {
                Err("Select a reference and a comparison for every frequency.".into())
            }
            Errors | MufDiff | Metrics if list.len() < 2 => {
                Err("Select a reference first, then a comparison.".into())
            }
            Measured | Stacked | Time | Reverse | Spectrum | Flux => {
                Err(self.kind.hint().to_owned())
            }
            _ => Ok(()),
        }
    }
}
