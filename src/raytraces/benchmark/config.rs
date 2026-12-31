//! Each test owns its solver options. Only enabled tests participate in validation.
use super::*;
use serde::Deserializer;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(in crate::raytraces) enum Kind {
    #[default]
    Single,
    Sweep,
    Fan,
    Homing,
    Ranges,
}

impl Kind {
    pub(super) const ALL: [Self; 5] = [
        Self::Single,
        Self::Sweep,
        Self::Fan,
        Self::Homing,
        Self::Ranges,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Single => "3D single frequency",
            Self::Sweep => "3D frequency sweep",
            Self::Fan => "2D ray fan",
            Self::Homing => "2D homing solver",
            Self::Ranges => "2D homing ranges",
        }
    }

    pub(super) fn mode(self) -> Option<RunMode> {
        match self {
            Self::Single | Self::Sweep => None,
            Self::Fan => Some(RunMode::Fan),
            Self::Homing => Some(RunMode::Homing),
            Self::Ranges => Some(RunMode::Ranges),
        }
    }
}

impl Route {
    pub(in crate::raytraces) fn policy(self) -> PathPolicy {
        match self {
            Self::GreatCircle => PathPolicy::GreatCircleOnly,
            Self::OffCircle => PathPolicy::OffGreatCircleOnly,
            Self::Either => PathPolicy::Automatic,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::GreatCircle => "Great-circle only",
            Self::OffCircle => "Non-great-circle only",
            Self::Either => "Either",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::raytraces) struct Coverage {
    pub launch: Launch,
    pub bearings: usize,
    pub columns: usize,
    pub rows: usize,
    pub radius: f64,
    pub route: Route,
    pub threshold_km: f64,
}

impl Default for Coverage {
    fn default() -> Self {
        Self {
            launch: Launch::default(),
            bearings: super::super::DEFAULT_BEARINGS,
            columns: 8,
            rows: 4,
            radius: 180.,
            route: Route::Either,
            threshold_km: super::super::OffGreatCircle::default().threshold_km,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Slice {
    pub launch: Launch,
    pub long: bool,
    pub route: Route,
    pub threshold_km: f64,
    pub miss_km: f64,
}

impl Default for Slice {
    fn default() -> Self {
        let o = Options::default();
        Self {
            launch: Launch::default(),
            long: false,
            route: Route::GreatCircle,
            threshold_km: o.off_gc.threshold_km,
            miss_km: o.miss_km,
        }
    }
}

pub(super) type Methods = [bool; Method::ALL.len()];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Tests {
    pub enabled: [bool; 5],
    pub maps: [Coverage; 2],
    pub slices: [Slice; 3],
    pub sweep: ranges::Settings,
    pub ranges: ranges::Settings,
    #[serde(default)]
    pub python: Vec<u64>,
    #[serde(default)]
    pub python_overrides: [Vec<u64>; 5],
    #[serde(default)]
    pub method_overrides: [Option<Methods>; 5],
}

impl Default for Tests {
    fn default() -> Self {
        Self {
            enabled: [true, false, true, false, false],
            maps: Default::default(),
            slices: Default::default(),
            sweep: Default::default(),
            ranges: Default::default(),
            python: vec![],
            python_overrides: Default::default(),
            method_overrides: Default::default(),
        }
    }
}

// Plans and embedded history snapshots used to share one map and one
// slice configuration. Copy both, preserving the original task order.
pub(super) fn read_tests<'de, D: Deserializer<'de>>(d: D) -> Result<Tests, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Empty {}
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Current(Tests),
        // No legacy fields are emitted with the shared menu editor.
        Menu(Empty),
        Old {
            map: Launch,
            bearings: usize,
            columns: usize,
            rows: usize,
            radius: f64,
            custom: bool,
            sweep: ranges::Settings,
            slice: Launch,
            modes: [bool; 3],
            route: Route,
            long: bool,
            ranges: ranges::Settings,
        },
    }
    Ok(match Stored::deserialize(d)? {
        Stored::Current(t) => t,
        Stored::Menu(_) => Tests::default(),
        Stored::Old {
            map,
            bearings,
            columns,
            rows,
            radius,
            custom,
            sweep,
            slice,
            modes,
            route,
            long,
            ranges,
        } => {
            let map = Coverage {
                launch: map,
                bearings,
                columns,
                rows,
                radius,
                ..Default::default()
            };
            let slice = Slice {
                launch: slice,
                route,
                long,
                ..Default::default()
            };
            Tests {
                enabled: [!custom, custom, modes[0], modes[1], modes[2]],
                maps: [map.clone(), map],
                slices: [slice.clone(), slice.clone(), slice],
                sweep,
                ranges,
                python: vec![],
                python_overrides: Default::default(),
                method_overrides: Default::default(),
            }
        }
    })
}

impl Tests {
    pub fn map(&self, sweep: bool) -> &Coverage {
        &self.maps[usize::from(sweep)]
    }

    pub fn slice(&self, mode: RunMode) -> &Slice {
        &self.slices[Self::slice_index(mode)]
    }
    pub fn slice_index(mode: RunMode) -> usize {
        match mode {
            RunMode::Fan => 0,
            RunMode::Homing => 1,
            RunMode::Ranges => 2,
        }
    }
    pub fn frequencies(&self, kind: Kind) -> Option<&ranges::Settings> {
        match kind {
            Kind::Sweep => Some(&self.sweep),
            Kind::Ranges => Some(&self.ranges),
            _ => None,
        }
    }
    pub fn enabled(&self) -> impl Iterator<Item = Kind> + '_ {
        Kind::ALL
            .into_iter()
            .filter(|&kind| self.enabled[kind as usize])
    }
}

impl Plan {
    pub(super) fn methods_for(&self, kind: Kind) -> impl Iterator<Item = Method> {
        let i = kind as usize;
        let selected = if self.tests.method_overrides[i].is_some() {
            &self.tests.python_overrides[i]
        } else {
            &self.tests.python
        };
        let registered = super::super::python::registered();
        let external: Vec<_> = selected
            .iter()
            .map(|&key| {
                registered
                    .iter()
                    .find(|r| r.key == key)
                    .map(|r| r.method())
                    .unwrap_or(Method::External(key, false))
            })
            .collect();
        let mask = self.tests.method_overrides[kind as usize].unwrap_or(self.methods);
        Method::ALL
            .into_iter()
            .zip(mask)
            .filter_map(|(method, on)| on.then_some(method))
            .chain(external)
    }

    pub(super) fn validate_tests(&self) -> Result<(), String> {
        if !self.tests.enabled.contains(&true) {
            return Err("Select at least one benchmark type.".into());
        }
        for kind in self.tests.enabled() {
            let error = |reason: &str| format!("{} · {reason}", kind.label());
            if self.methods_for(kind).next().is_none() {
                return Err(error("Select at least one raytracer."));
            }
            let (launch, threshold) = if let Some(mode) = kind.mode() {
                let s = self.tests.slice(mode);
                if !(0.0001..=500.).contains(&s.miss_km) {
                    return Err(error("Check the target tolerance."));
                }
                if kind == Kind::Fan && s.launch.start > s.launch.end {
                    return Err(error("Check the elevation range."));
                }
                if mode != RunMode::Fan {
                    let search = hf_raytracers::Search {
                        elevation_deg: Some([s.launch.start, s.launch.end]),
                        step_deg: s.launch.search,
                        ..Default::default()
                    };
                    search.validate_elevations().map_err(|_| {
                        error("Use elevations from 0° to 90°, start at or below stop, and an increment of 0.05° to 90°.")
                    })?;
                }
                if kind == Kind::Ranges {
                    self.tests.ranges.frequencies().map_err(error)?;
                }
                (&s.launch, s.threshold_km)
            } else {
                let sweep = kind == Kind::Sweep;
                self.validate_map(sweep).map_err(|e| error(&e))?;
                let map = self.tests.map(sweep);
                (&map.launch, map.threshold_km)
            };
            if !(0.01..=2000.).contains(&threshold) {
                return Err(error("Check the cross-track threshold."));
            }
            if self.tests.frequencies(kind).is_none() && !(0.01..=70.).contains(&launch.mhz) {
                return Err(error("Check the frequency."));
            }
            if kind != Kind::Ranges && !(0.0..=1500.).contains(&launch.watts) {
                return Err(error("Check the transmit power."));
            }
        }
        Ok(())
    }
}

// Preserve the historical format for archived reports. Never write the
// old launch defaults alongside a new setup, where they could disagree.
impl Serialize for Plan {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Legacy<'a> {
            model: &'a str,
            terrain: bool,
            methods: Methods,
            #[serde(flatten)]
            tests: &'a Tests,
        }
        #[derive(Serialize)]
        struct Stored<'a> {
            name: &'a str,
            stations: &'a [String; 2],
            placements: &'a [Option<String>; 2],
            utc: &'a Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            trace: Option<&'a map::Draft>,
            #[serde(flatten)]
            legacy: Option<Legacy<'a>>,
        }
        Stored {
            name: &self.name,
            stations: &self.stations,
            placements: &self.placements,
            utc: &self.utc,
            trace: self.trace.as_ref(),
            legacy: self.trace.is_none().then_some(Legacy {
                model: &self.model,
                terrain: self.terrain,
                methods: self.methods,
                tests: &self.tests,
            }),
        }
        .serialize(serializer)
    }
}
