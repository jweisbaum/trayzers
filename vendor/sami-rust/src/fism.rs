//! Explicit FISM spectra in the 105-band SAMI3 cross-section table order.
use crate::{chemistry::InvalidState, inputs::Epoch, sami3_photo::SolarEuv};
pub const BANDS: usize = 105;
/// Band-integrated photon flux, photons cm^-2 s^-1; not spectral energy irradiance.
#[derive(Clone, Debug)]
pub struct Spectrum([f64; BANDS]);
impl Spectrum {
    pub fn new(values: &[f64]) -> Result<Self, InvalidState> {
        let values: [f64; BANDS] = values
            .try_into()
            .map_err(|_| InvalidState("FISM requires exactly 105 photon-flux bands"))?;
        if values.iter().any(|v| !v.is_finite() || *v < 0.) {
            return Err(InvalidState(
                "FISM photon flux must be finite and nonnegative",
            ));
        }
        Ok(Self(values))
    }
    pub fn photon_flux(&self) -> &[f64; BANDS] {
        &self.0
    }
    pub fn source(&self) -> SolarEuv<'_> {
        SolarEuv::Fism(&self.0)
    }
}
#[derive(Clone, Debug)]
pub struct DailySpectrum {
    pub year: i32,
    pub day: u32,
    pub spectrum: Spectrum,
}
/// Contiguous UTC daily spectra, held constant through each day as in SAMI3.
/// Construction rejects gaps and duplicate or out-of-order dates. No extrapolation.
pub struct DailyHistory {
    days: Vec<DailySpectrum>,
}
impl DailyHistory {
    pub fn new(days: Vec<DailySpectrum>) -> Result<Self, InvalidState> {
        if days.is_empty() {
            return Err(InvalidState("FISM history is missing"));
        }
        for (i, day) in days.iter().enumerate() {
            let date = Epoch {
                year: day.year,
                day: day.day,
                utc_seconds: 0.,
            };
            date.validate()?;
            if i > 0 {
                let prev = &days[i - 1];
                let next = Epoch {
                    year: prev.year,
                    day: prev.day,
                    utc_seconds: 0.,
                }
                .advance(86400.)?;
                if next.year != date.year || next.day != date.day {
                    return Err(InvalidState(
                        "FISM daily history has a gap, duplicate, or unordered date",
                    ));
                }
            }
        }
        Ok(Self { days })
    }
    /// Returns the spectrum and seconds until the next UTC daily driver boundary.
    pub fn at(&self, epoch: Epoch) -> Result<(&Spectrum, f64), InvalidState> {
        epoch.validate()?;
        let i = self
            .days
            .binary_search_by_key(&(epoch.year, epoch.day), |d| (d.year, d.day))
            .map_err(|_| InvalidState("FISM spectrum missing for requested UTC date"))?;
        Ok((&self.days[i].spectrum, 86400. - epoch.utc_seconds))
    }
}

impl Spectrum {
    /// Read one original SAMI3 FISM_YYYY_DDD.inp file. Each data record
    /// contains one band in photon units, in the archive cross-section order.
    pub fn read_sami3(reader: impl std::io::BufRead) -> std::io::Result<Self> {
        use std::io::{Error, ErrorKind::InvalidData};
        let mut bands = Vec::with_capacity(BANDS);
        for (i, line) in reader.lines().enumerate() {
            let line = line?;
            let value = line.split(['!', '#']).next().unwrap().trim();
            if value.is_empty() {
                continue;
            }
            let flux = value
                .trim_end_matches(',')
                .replace(['D', 'd'], "e")
                .parse::<f64>()
                .map_err(|_| {
                    Error::new(InvalidData, format!("invalid FISM flux on line {}", i + 1))
                })?;
            if bands.len() >= BANDS || !(0. ..1e30).contains(&flux) {
                return Err(Error::new(
                    InvalidData,
                    format!("unexpected or missing FISM flux on line {}", i + 1),
                ));
            }
            bands.push(flux);
        }
        Self::new(&bands).map_err(|e| Error::new(InvalidData, e))
    }
}

impl DailyHistory {
    /// Chronological daily photon spectra, with each UTC date present once.
    pub fn days(&self) -> &[DailySpectrum] {
        &self.days
    }

    /// Read the full LaTiS `fism_daily_hr` CSV from LASP LISIRD.
    ///
    /// Each date has 1,900 samples of daily spectral irradiance (W m⁻² nm⁻¹)
    /// on the 0.05, 0.15, …, 189.95 nm grid. Convert each 0.1 nm sample to
    /// photons at its center wavelength before summing in 1 nm bins. Only
    /// 0–105 nm has corresponding SAMI3 cross sections. Validate the entire
    /// spectrum to catch truncation, missing values and shifted columns.
    /// The supplied uncertainties are checked but do not weight the flux.
    pub fn read_lisird_fism2(reader: impl std::io::BufRead) -> std::io::Result<Self> {
        use std::io::{Error, ErrorKind::InvalidData};
        const HEADER: &str =
            "time (yyyyDDD),wavelength (nm),irradiance (W/m^2/nm),uncertainty (unitless)";
        const SAMPLES: usize = 1900;
        const HC: f64 = 6.626_070_15e-34 * 299_792_458.;
        // Spectral bin width (nm), nm to m, then photons/m² to photons/cm².
        const FACTOR: f64 = 0.1 * 1e-9 * 1e-4 / HC;
        let mut records = reader.lines();
        if records.next().transpose()?.as_deref() != Some(HEADER) {
            return Err(Error::new(
                InvalidData,
                "expected the LISIRD fism_daily_hr CSV header with units",
            ));
        }
        let mut days = Vec::new();
        let mut date = 0;
        let mut bands = [0.; BANDS];
        let mut sample = 0;
        for (index, record) in records.enumerate() {
            let record = record?;
            let invalid = || {
                Error::new(
                    InvalidData,
                    format!(
                        "invalid LISIRD FISM2 date, wavelength or value on line {}",
                        index + 2
                    ),
                )
            };
            let mut fields = record.split(',').map(str::trim);
            let stamp = fields.next().ok_or_else(invalid)?;
            if stamp.len() != 7 || !stamp.bytes().all(|c| c.is_ascii_digit()) {
                return Err(invalid());
            }
            let day: u32 = stamp.parse().map_err(|_| invalid())?;
            if sample == 0 {
                date = day;
            }
            let mut read = || {
                fields
                    .next()
                    .and_then(|s| s.parse::<f64>().ok())
                    .filter(|x| (0. ..1e30).contains(x))
                    .ok_or_else(invalid)
            };
            let nm = read()?;
            let energy = read()?;
            let _uncertainty = read()?;
            let expected_nm = (sample as f64 + 0.5) / 10.;
            if day != date || (nm - expected_nm).abs() > 1e-9 || fields.next().is_some() {
                return Err(invalid());
            }
            if sample < BANDS * 10 {
                let bin = &mut bands[sample / 10];
                *bin += energy * nm * FACTOR;
                if *bin >= 1e30 {
                    return Err(invalid());
                }
            }
            sample += 1;
            if sample == SAMPLES {
                days.push(DailySpectrum {
                    year: (date / 1000) as i32,
                    day: date % 1000,
                    spectrum: Spectrum::new(&bands).map_err(|e| Error::new(InvalidData, e))?,
                });
                sample = 0;
                bands.fill(0.);
            }
        }
        if sample != 0 {
            return Err(Error::new(InvalidData, "incomplete LISIRD FISM2 day"));
        }
        Self::new(days).map_err(|e| Error::new(InvalidData, e))
    }

    /// Load every UTC date touched by [start, start + duration), with no
    /// gap filling or fallback to EUVAC. The files use one-based day of year.
    pub fn from_sami3_dir(
        dir: impl AsRef<std::path::Path>,
        start: Epoch,
        duration_seconds: f64,
    ) -> std::io::Result<Self> {
        use std::io::{BufReader, Error, ErrorKind::InvalidInput};
        if duration_seconds <= 0. {
            return Err(Error::new(InvalidInput, "FISM duration must be positive"));
        }
        start
            .advance(duration_seconds)
            .map_err(|e| Error::new(InvalidInput, e))?;
        let mut t = start;
        let mut days = Vec::new();
        let mut remaining = duration_seconds;
        while remaining > 0. {
            let path = dir
                .as_ref()
                .join(format!("FISM_{:04}_{:03}.inp", t.year, t.day));
            let spectrum = std::fs::File::open(&path)
                .and_then(|file| Spectrum::read_sami3(BufReader::new(file)))
                .map_err(|e| Error::new(e.kind(), format!("{} - {e}", path.display())))?;
            days.push(DailySpectrum {
                year: t.year,
                day: t.day,
                spectrum,
            });
            let delta = 86400. - t.utc_seconds;
            remaining -= delta;
            if remaining > 0. {
                t = t.advance(delta).map_err(|e| Error::new(InvalidInput, e))?;
            }
        }
        Self::new(days).map_err(|e| Error::new(InvalidInput, e))
    }
}
