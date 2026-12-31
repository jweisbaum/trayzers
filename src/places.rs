//! Static gazetteer for the location-search layer: every country (at an
//! approximate centre of its territory) and major cities, plus the parsing
//! of typed positions (latitude/longitude, Maidenhead square, H3 cell).

use crate::geo::{self, LatLon};

/// (name, latitude, longitude) of an approximate centre of each country.
pub const COUNTRIES: &[(&str, f64, f64)] = &[
    ("Afghanistan", 33.9, 67.7),
    ("Albania", 41.1, 20.1),
    ("Algeria", 28.0, 2.6),
    ("Andorra", 42.5, 1.6),
    ("Angola", -12.3, 17.5),
    ("Antigua and Barbuda", 17.1, -61.8),
    ("Argentina", -34.6, -64.4),
    ("Armenia", 40.3, 44.9),
    ("Australia", -25.3, 133.8),
    ("Austria", 47.6, 14.1),
    ("Azerbaijan", 40.3, 47.7),
    ("Bahamas", 24.7, -77.9),
    ("Bahrain", 26.0, 50.55),
    ("Bangladesh", 23.8, 90.3),
    ("Barbados", 13.2, -59.55),
    ("Belarus", 53.5, 28.0),
    ("Belgium", 50.6, 4.6),
    ("Belize", 17.2, -88.7),
    ("Benin", 9.6, 2.3),
    ("Bhutan", 27.4, 90.4),
    ("Bolivia", -16.7, -64.7),
    ("Bosnia and Herzegovina", 44.2, 17.8),
    ("Botswana", -22.2, 23.8),
    ("Brazil", -10.8, -53.1),
    ("Brunei", 4.5, 114.7),
    ("Bulgaria", 42.8, 25.2),
    ("Burkina Faso", 12.3, -1.7),
    ("Burundi", -3.4, 29.9),
    ("Cabo Verde", 15.1, -23.6),
    ("Cambodia", 12.7, 104.9),
    ("Cameroon", 5.7, 12.7),
    ("Canada", 59.0, -104.0),
    ("Central African Republic", 6.6, 20.5),
    ("Chad", 15.4, 18.7),
    ("Chile", -35.7, -71.2),
    ("China", 35.0, 103.8),
    ("Colombia", 3.9, -73.1),
    ("Comoros", -11.9, 43.9),
    ("Congo (Brazzaville)", -0.8, 15.2),
    ("Congo (Kinshasa)", -2.9, 23.7),
    ("Costa Rica", 10.0, -84.2),
    ("Côte d'Ivoire", 7.6, -5.6),
    ("Croatia", 45.1, 15.6),
    ("Cuba", 21.6, -79.0),
    ("Cyprus", 35.0, 33.2),
    ("Czechia", 49.8, 15.5),
    ("Denmark", 56.0, 10.0),
    ("Djibouti", 11.7, 42.6),
    ("Dominica", 15.4, -61.35),
    ("Dominican Republic", 18.9, -70.5),
    ("Ecuador", -1.4, -78.4),
    ("Egypt", 26.6, 29.8),
    ("El Salvador", 13.7, -88.9),
    ("Equatorial Guinea", 1.6, 10.5),
    ("Eritrea", 15.4, 38.8),
    ("Estonia", 58.7, 25.5),
    ("Eswatini", -26.6, 31.5),
    ("Ethiopia", 8.6, 39.6),
    ("Fiji", -17.8, 178.0),
    ("Finland", 64.5, 26.3),
    ("France", 46.6, 2.5),
    ("Gabon", -0.6, 11.8),
    ("Gambia", 13.45, -15.4),
    ("Georgia", 42.2, 43.5),
    ("Germany", 51.1, 10.4),
    ("Ghana", 7.9, -1.2),
    ("Greece", 39.1, 22.9),
    ("Grenada", 12.1, -61.7),
    ("Guatemala", 15.7, -90.4),
    ("Guinea", 10.4, -10.9),
    ("Guinea-Bissau", 12.0, -15.0),
    ("Guyana", 4.8, -58.9),
    ("Haiti", 18.9, -72.7),
    ("Honduras", 14.8, -86.6),
    ("Hungary", 47.2, 19.4),
    ("Iceland", 64.9, -18.6),
    ("India", 22.9, 79.6),
    ("Indonesia", -2.2, 117.3),
    ("Iran", 32.6, 54.3),
    ("Iraq", 33.0, 43.7),
    ("Ireland", 53.2, -8.1),
    ("Israel", 31.4, 35.0),
    ("Italy", 42.8, 12.1),
    ("Jamaica", 18.15, -77.3),
    ("Japan", 36.6, 138.0),
    ("Jordan", 31.2, 36.8),
    ("Kazakhstan", 48.2, 67.3),
    ("Kenya", 0.6, 37.8),
    ("Kiribati", 1.9, -157.4),
    ("Kosovo", 42.6, 20.9),
    ("Kuwait", 29.3, 47.6),
    ("Kyrgyzstan", 41.5, 74.6),
    ("Laos", 18.5, 103.8),
    ("Latvia", 56.9, 24.9),
    ("Lebanon", 33.9, 35.9),
    ("Lesotho", -29.6, 28.2),
    ("Liberia", 6.4, -9.3),
    ("Libya", 27.0, 18.0),
    ("Liechtenstein", 47.15, 9.55),
    ("Lithuania", 55.3, 23.9),
    ("Luxembourg", 49.8, 6.1),
    ("Madagascar", -19.4, 46.7),
    ("Malawi", -13.2, 34.3),
    ("Malaysia", 3.8, 109.7),
    ("Maldives", 3.7, 73.2),
    ("Mali", 17.3, -3.5),
    ("Malta", 35.9, 14.4),
    ("Marshall Islands", 7.3, 168.7),
    ("Mauritania", 20.3, -10.3),
    ("Mauritius", -20.3, 57.6),
    ("Mexico", 23.9, -102.5),
    ("Micronesia", 6.9, 158.2),
    ("Moldova", 47.2, 28.5),
    ("Monaco", 43.74, 7.42),
    ("Mongolia", 46.8, 103.1),
    ("Montenegro", 42.8, 19.2),
    ("Morocco", 31.9, -6.3),
    ("Mozambique", -17.3, 35.5),
    ("Myanmar", 21.2, 96.5),
    ("Namibia", -22.1, 17.2),
    ("Nauru", -0.53, 166.93),
    ("Nepal", 28.3, 84.0),
    ("Netherlands", 52.2, 5.6),
    ("New Zealand", -41.8, 172.8),
    ("Nicaragua", 12.8, -85.0),
    ("Niger", 17.4, 9.4),
    ("Nigeria", 9.6, 8.1),
    ("North Korea", 40.2, 127.2),
    ("North Macedonia", 41.6, 21.7),
    ("Norway", 64.6, 12.7),
    ("Oman", 20.6, 56.1),
    ("Pakistan", 29.9, 69.3),
    ("Palau", 7.5, 134.6),
    ("Palestine", 31.9, 35.2),
    ("Panama", 8.5, -80.1),
    ("Papua New Guinea", -6.5, 145.2),
    ("Paraguay", -23.2, -58.4),
    ("Peru", -9.2, -74.4),
    ("Philippines", 12.8, 122.9),
    ("Poland", 52.1, 19.4),
    ("Portugal", 39.6, -8.0),
    ("Qatar", 25.3, 51.2),
    ("Romania", 45.8, 25.0),
    ("Russia", 61.5, 99.0),
    ("Rwanda", -2.0, 29.9),
    ("Saint Kitts and Nevis", 17.3, -62.75),
    ("Saint Lucia", 13.9, -60.97),
    ("Saint Vincent and the Grenadines", 13.25, -61.2),
    ("Samoa", -13.75, -172.1),
    ("San Marino", 43.94, 12.46),
    ("São Tomé and Príncipe", 0.25, 6.6),
    ("Saudi Arabia", 24.1, 44.5),
    ("Senegal", 14.4, -14.5),
    ("Serbia", 44.0, 20.8),
    ("Seychelles", -4.68, 55.48),
    ("Sierra Leone", 8.6, -11.8),
    ("Singapore", 1.35, 103.82),
    ("Slovakia", 48.7, 19.5),
    ("Slovenia", 46.1, 14.8),
    ("Solomon Islands", -9.6, 160.2),
    ("Somalia", 5.2, 46.2),
    ("South Africa", -29.0, 25.1),
    ("South Korea", 36.4, 127.8),
    ("South Sudan", 7.3, 30.3),
    ("Spain", 40.2, -3.6),
    ("Sri Lanka", 7.6, 80.7),
    ("Sudan", 16.0, 30.0),
    ("Suriname", 4.1, -55.9),
    ("Sweden", 62.8, 16.7),
    ("Switzerland", 46.8, 8.2),
    ("Syria", 35.0, 38.5),
    ("Taiwan", 23.7, 121.0),
    ("Tajikistan", 38.5, 71.0),
    ("Tanzania", -6.3, 34.8),
    ("Thailand", 15.1, 101.0),
    ("Timor-Leste", -8.8, 125.9),
    ("Togo", 8.5, 1.0),
    ("Tonga", -21.2, -175.2),
    ("Trinidad and Tobago", 10.45, -61.3),
    ("Tunisia", 34.1, 9.6),
    ("Türkiye", 39.1, 35.2),
    ("Turkmenistan", 39.1, 59.4),
    ("Tuvalu", -8.5, 179.2),
    ("Uganda", 1.3, 32.4),
    ("Ukraine", 49.0, 31.4),
    ("United Arab Emirates", 23.9, 54.3),
    ("United Kingdom", 54.0, -2.5),
    ("United States", 39.8, -98.6),
    ("Uruguay", -32.8, -56.0),
    ("Uzbekistan", 41.8, 63.1),
    ("Vanuatu", -16.2, 167.7),
    ("Vatican City", 41.903, 12.453),
    ("Venezuela", 7.1, -66.2),
    ("Vietnam", 16.6, 106.3),
    ("Yemen", 15.9, 47.6),
    ("Zambia", -13.5, 27.8),
    ("Zimbabwe", -19.0, 29.9),
];

/// (city, country, latitude, longitude) of major cities.
pub const CITIES: &[(&str, &str, f64, f64)] = &[
    ("Abidjan", "Côte d'Ivoire", 5.36, -4.01),
    ("Abu Dhabi", "United Arab Emirates", 24.45, 54.38),
    ("Accra", "Ghana", 5.60, -0.19),
    ("Addis Ababa", "Ethiopia", 9.03, 38.74),
    ("Adelaide", "Australia", -34.93, 138.60),
    ("Algiers", "Algeria", 36.75, 3.06),
    ("Almaty", "Kazakhstan", 43.24, 76.89),
    ("Amman", "Jordan", 31.95, 35.93),
    ("Amsterdam", "Netherlands", 52.37, 4.90),
    ("Anchorage", "United States", 61.22, -149.90),
    ("Ankara", "Türkiye", 39.93, 32.86),
    ("Athens", "Greece", 37.98, 23.73),
    ("Atlanta", "United States", 33.75, -84.39),
    ("Auckland", "New Zealand", -36.85, 174.76),
    ("Baghdad", "Iraq", 33.31, 44.37),
    ("Baku", "Azerbaijan", 40.41, 49.87),
    ("Baltimore", "United States", 39.29, -76.61),
    ("Bangkok", "Thailand", 13.76, 100.50),
    ("Barcelona", "Spain", 41.39, 2.17),
    ("Beijing", "China", 39.90, 116.41),
    ("Beirut", "Lebanon", 33.89, 35.50),
    ("Belgrade", "Serbia", 44.79, 20.45),
    ("Bengaluru", "India", 12.97, 77.59),
    ("Berlin", "Germany", 52.52, 13.41),
    ("Bogotá", "Colombia", 4.71, -74.07),
    ("Boston", "United States", 42.36, -71.06),
    ("Brasília", "Brazil", -15.79, -47.88),
    ("Brisbane", "Australia", -27.47, 153.03),
    ("Brussels", "Belgium", 50.85, 4.35),
    ("Bucharest", "Romania", 44.43, 26.10),
    ("Budapest", "Hungary", 47.50, 19.04),
    ("Buenos Aires", "Argentina", -34.60, -58.38),
    ("Cairo", "Egypt", 30.04, 31.24),
    ("Calgary", "Canada", 51.05, -114.07),
    ("Canberra", "Australia", -35.28, 149.13),
    ("Cape Town", "South Africa", -33.92, 18.42),
    ("Caracas", "Venezuela", 10.48, -66.90),
    ("Casablanca", "Morocco", 33.57, -7.59),
    ("Chennai", "India", 13.08, 80.27),
    ("Chicago", "United States", 41.88, -87.63),
    ("Chongqing", "China", 29.56, 106.55),
    ("Colombo", "Sri Lanka", 6.93, 79.86),
    ("Copenhagen", "Denmark", 55.68, 12.57),
    ("Dakar", "Senegal", 14.72, -17.47),
    ("Dallas", "United States", 32.78, -96.80),
    ("Dar es Salaam", "Tanzania", -6.79, 39.21),
    ("Delhi", "India", 28.61, 77.21),
    ("Denver", "United States", 39.74, -104.99),
    ("Dhaka", "Bangladesh", 23.81, 90.41),
    ("Doha", "Qatar", 25.29, 51.53),
    ("Dubai", "United Arab Emirates", 25.20, 55.27),
    ("Dublin", "Ireland", 53.35, -6.26),
    ("Edinburgh", "United Kingdom", 55.95, -3.19),
    ("Frankfurt", "Germany", 50.11, 8.68),
    ("Guangzhou", "China", 23.13, 113.26),
    ("Hanoi", "Vietnam", 21.03, 105.85),
    ("Harare", "Zimbabwe", -17.83, 31.05),
    ("Havana", "Cuba", 23.11, -82.37),
    ("Helsinki", "Finland", 60.17, 24.94),
    ("Ho Chi Minh City", "Vietnam", 10.82, 106.63),
    ("Hong Kong", "China", 22.32, 114.17),
    ("Honolulu", "United States", 21.31, -157.86),
    ("Houston", "United States", 29.76, -95.37),
    ("Hyderabad", "India", 17.39, 78.49),
    ("Islamabad", "Pakistan", 33.68, 73.05),
    ("Istanbul", "Türkiye", 41.01, 28.98),
    ("Jakarta", "Indonesia", -6.21, 106.85),
    ("Jeddah", "Saudi Arabia", 21.49, 39.19),
    ("Jerusalem", "Israel", 31.77, 35.21),
    ("Johannesburg", "South Africa", -26.20, 28.05),
    ("Kabul", "Afghanistan", 34.56, 69.21),
    ("Karachi", "Pakistan", 24.86, 67.01),
    ("Kathmandu", "Nepal", 27.72, 85.32),
    ("Khartoum", "Sudan", 15.50, 32.56),
    ("Kinshasa", "Congo (Kinshasa)", -4.44, 15.27),
    ("Kolkata", "India", 22.57, 88.36),
    ("Kuala Lumpur", "Malaysia", 3.139, 101.687),
    ("Kyiv", "Ukraine", 50.45, 30.52),
    ("Lagos", "Nigeria", 6.52, 3.38),
    ("Lahore", "Pakistan", 31.55, 74.34),
    ("La Paz", "Bolivia", -16.50, -68.15),
    ("Lima", "Peru", -12.05, -77.04),
    ("Lisbon", "Portugal", 38.72, -9.14),
    ("London", "United Kingdom", 51.51, -0.13),
    ("Los Angeles", "United States", 34.05, -118.24),
    ("Luanda", "Angola", -8.84, 13.23),
    ("Madrid", "Spain", 40.42, -3.70),
    ("Manila", "Philippines", 14.60, 120.98),
    ("Melbourne", "Australia", -37.81, 144.96),
    ("Mexico City", "Mexico", 19.43, -99.13),
    ("Miami", "United States", 25.76, -80.19),
    ("Milan", "Italy", 45.46, 9.19),
    ("Minneapolis", "United States", 44.98, -93.27),
    ("Montevideo", "Uruguay", -34.90, -56.16),
    ("Montréal", "Canada", 45.50, -73.57),
    ("Moscow", "Russia", 55.76, 37.62),
    ("Mumbai", "India", 19.08, 72.88),
    ("Munich", "Germany", 48.14, 11.58),
    ("Nairobi", "Kenya", -1.29, 36.82),
    ("New York", "United States", 40.71, -74.01),
    ("Novosibirsk", "Russia", 55.03, 82.92),
    ("Osaka", "Japan", 34.69, 135.50),
    ("Oslo", "Norway", 59.91, 10.75),
    ("Ottawa", "Canada", 45.42, -75.70),
    ("Panama City", "Panama", 8.98, -79.52),
    ("Paris", "France", 48.86, 2.35),
    ("Perth", "Australia", -31.95, 115.86),
    ("Philadelphia", "United States", 39.95, -75.17),
    ("Phoenix", "United States", 33.45, -112.07),
    ("Prague", "Czechia", 50.08, 14.44),
    ("Quito", "Ecuador", -0.18, -78.47),
    ("Reykjavík", "Iceland", 64.15, -21.94),
    ("Rio de Janeiro", "Brazil", -22.91, -43.17),
    ("Riyadh", "Saudi Arabia", 24.71, 46.68),
    ("Rome", "Italy", 41.90, 12.50),
    ("San Francisco", "United States", 37.77, -122.42),
    ("San Juan", "Puerto Rico", 18.47, -66.11),
    ("Santiago", "Chile", -33.45, -70.67),
    ("São Paulo", "Brazil", -23.55, -46.63),
    ("Seattle", "United States", 47.61, -122.33),
    ("Seoul", "South Korea", 37.57, 126.98),
    ("Shanghai", "China", 31.23, 121.47),
    ("Shenzhen", "China", 22.54, 114.06),
    ("Singapore", "Singapore", 1.35, 103.82),
    ("St Petersburg", "Russia", 59.93, 30.34),
    ("Stockholm", "Sweden", 59.33, 18.07),
    ("Sydney", "Australia", -33.87, 151.21),
    ("Taipei", "Taiwan", 25.03, 121.57),
    ("Tashkent", "Uzbekistan", 41.30, 69.24),
    ("Tehran", "Iran", 35.69, 51.39),
    ("Tel Aviv", "Israel", 32.09, 34.78),
    ("Tokyo", "Japan", 35.68, 139.69),
    ("Toronto", "Canada", 43.65, -79.38),
    ("Tunis", "Tunisia", 36.81, 10.18),
    ("Ulaanbaatar", "Mongolia", 47.89, 106.91),
    ("Vancouver", "Canada", 49.28, -123.12),
    ("Vienna", "Austria", 48.21, 16.37),
    ("Vladivostok", "Russia", 43.12, 131.89),
    ("Warsaw", "Poland", 52.23, 21.01),
    ("Washington, DC", "United States", 38.91, -77.04),
    ("Wellington", "New Zealand", -41.29, 174.78),
    ("Yangon", "Myanmar", 16.87, 96.20),
    ("Zürich", "Switzerland", 47.38, 8.54),
];

/// How the search text is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    Place,
    LatLon,
    Grid,
    H3,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Place, Mode::LatLon, Mode::Grid, Mode::H3];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Place => "City or country",
            Mode::LatLon => "Lat, long",
            Mode::Grid => "Maidenhead square",
            Mode::H3 => "H3 index",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Mode::Place => "Tokyo, Brazil, …",
            Mode::LatLon => "39.3984, -76.6803",
            Mode::Grid => "FM19 or FM19pj",
            Mode::H3 => "892a1072b5bffff",
        }
    }
}

/// A found location to highlight on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub label: String,
    pub center: LatLon,
    /// Closed outline of the grid square or H3 cell; empty for a point.
    pub outline: Vec<LatLon>,
    /// For a country, its name in [`COUNTRIES`]: the map highlights its
    /// boundary ([`crate::borders::country_outline`]).
    pub country: Option<&'static str>,
}

/// Lower-case without accents, so "sao paulo" finds "São Paulo".
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Cities and countries matching `query`, best first: names that start with
/// it, then names that contain it. At most `limit` results.
pub fn search_places(query: &str, limit: usize) -> Vec<Found> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let mut hits = place_candidates(query);
    hits.truncate(limit);
    hits
}

/// The picker can browse all places with a blank field or reopen a selected label.
pub fn place_candidates(query: &str) -> Vec<Found> {
    let q = fold(query.trim());
    let mut hits: Vec<(u8, Found)> = Vec::new();
    let mut consider = |name: &str,
                        label: String,
                        lat: f64,
                        lon: f64,
                        country: Option<&'static str>| {
        let n = fold(name);
        let rank = if n == q {
            0
        } else if n.starts_with(&q) || (q.starts_with(&n) && fold(&label).starts_with(&q)) {
            1
        } else if n.contains(&q) {
            2
        } else {
            return;
        };
        hits.push((
            rank,
            Found {
                label,
                center: LatLon::new(lat, lon),
                outline: Vec::new(),
                country,
            },
        ));
    };
    for &(name, lat, lon) in COUNTRIES {
        consider(name, format!("{name} (country)"), lat, lon, Some(name));
    }
    for &(name, country, lat, lon) in CITIES {
        consider(name, format!("{name}, {country}"), lat, lon, None);
    }
    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.label.cmp(&b.1.label)));
    hits.into_iter().map(|h| h.1).collect()
}

/// Read `text` as a position in `mode` (not `Mode::Place`).
pub fn parse(mode: Mode, text: &str) -> Option<Found> {
    let t = text.trim();
    match mode {
        Mode::Place => None,
        Mode::LatLon => {
            let (a, b) = t.split_once(',').or_else(|| t.split_once(' '))?;
            let lat: f64 = a.trim().parse().ok()?;
            let lon: f64 = b.trim().parse().ok()?;
            ((-90.0..=90.0).contains(&lat) && (-360.0..=360.0).contains(&lon)).then(|| Found {
                label: format!("{lat}°, {}°", geo::normalize_lon(lon)),
                center: LatLon::new(lat, geo::normalize_lon(lon)),
                outline: Vec::new(),
                country: None,
            })
        }
        Mode::Grid => {
            let center = geo::maidenhead::decode(t)?;
            // Size of the square named by this many characters (lon, lat).
            let (w, h) = match t.len() {
                2 => (20.0, 10.0),
                4 => (2.0, 1.0),
                6 => (2.0 / 24.0, 1.0 / 24.0),
                8 => (2.0 / 240.0, 1.0 / 240.0),
                _ => return None,
            };
            let (w2, h2) = (w / 2.0, h / 2.0);
            let corner = |dx: f64, dy: f64| {
                LatLon::new(
                    (center.lat + dy * h2).clamp(-90.0, 90.0),
                    center.lon + dx * w2,
                )
            };
            Some(Found {
                label: t.to_owned(),
                center,
                outline: vec![
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                    corner(-1.0, -1.0),
                ],
                country: None,
            })
        }
        Mode::H3 => {
            let center = geo::h3::decode(t)?;
            Some(Found {
                label: format!("H3 {}", t.to_lowercase()),
                center,
                outline: geo::h3::boundary(t).unwrap_or_default(),
                country: None,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_valid_and_sorted() {
        for &(name, lat, lon) in COUNTRIES {
            assert!(
                (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon),
                "{name}"
            );
        }
        for &(name, _, lat, lon) in CITIES {
            assert!(
                (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon),
                "{name}"
            );
        }
        assert!(COUNTRIES.len() >= 195, "{} countries", COUNTRIES.len());
        let mut names: Vec<&str> = COUNTRIES.iter().map(|c| c.0).collect();
        names.dedup();
        assert_eq!(names.len(), COUNTRIES.len());
    }

    #[test]
    fn search_ranks_prefixes_first_and_ignores_accents() {
        let hits = search_places("sao", 5);
        assert!(hits[0].label.starts_with("São"), "{hits:?}");
        let hits = search_places("japan", 5);
        assert_eq!(hits[0].label, "Japan (country)");
        assert!(search_places("", 5).is_empty());
        assert!(search_places("zzzz", 5).is_empty());
    }

    #[test]
    fn picker_browses_all_places_and_recognizes_selected_labels() {
        let all = place_candidates("");
        assert_eq!(all.len(), COUNTRIES.len() + CITIES.len());
        assert!(all.windows(2).all(|w| w[0].label <= w[1].label));
        for (query, label, country) in [
            ("sao paulo", "São Paulo, Brazil", None),
            ("japan", "Japan (country)", Some("Japan")),
        ] {
            let hit = &place_candidates(query)[0];
            assert_eq!(hit.label, label);
            assert_eq!(hit.country, country);
            assert_eq!(place_candidates(label).first(), Some(hit));
        }
    }

    #[test]
    fn positions_parse_in_each_mode() {
        let p = parse(Mode::LatLon, "39.3984, -76.6803").unwrap();
        assert!((p.center.lat - 39.3984).abs() < 1e-9 && p.outline.is_empty());
        assert!(parse(Mode::LatLon, "91, 0").is_none());
        let g = parse(Mode::Grid, "FM19").unwrap();
        assert_eq!(g.outline.len(), 5);
        assert!((g.center.lat - 39.5).abs() < 1e-6 && (g.center.lon + 77.0).abs() < 1e-6);
        assert!((g.outline[0].lat - 39.0).abs() < 1e-6 && (g.outline[0].lon + 78.0).abs() < 1e-6);
        assert!(parse(Mode::Grid, "FM1").is_none());
        let cell = geo::h3::encode(LatLon::new(39.3984, -76.6803), 5).unwrap();
        let h = parse(Mode::H3, &cell).unwrap();
        assert!(h.outline.len() >= 6, "{:?}", h.outline);
        assert!(geo::angular_distance(h.center, LatLon::new(39.3984, -76.6803)).to_degrees() < 0.2);
    }
}
