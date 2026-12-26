use super::*;
use crate::{realtime::get_text, wamipe};
use chrono::Timelike;
use std::collections::BTreeMap;

const GIS: &str = "https://tacc.cwa.gov.tw/data-service/fs7rt_trops/level3/GIS/";
const ICON: &str = "https://spdf.gsfc.nasa.gov/pub/data/icon/l4/sami3/";
pub(super) type Days = BTreeMap<NaiveDate, Vec<Selection>>;

// Only directory components on the provider's own server are accepted.
// Never follow a host, query string or path supplied by listing HTML.
fn names(html: &str) -> impl Iterator<Item = &str> {
    html.split("href=\"")
        .skip(1)
        .filter_map(|s| s.split_once('"').map(|(k, _)| k))
        .filter(|k| {
            k.trim_end_matches('/')
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        })
}

pub(super) fn load(source: Source) -> Result<Days, String> {
    let now = Utc::now();
    let mut days = Days::new();
    match source {
        Source::Gis => {
            for name in names(&get_text(GIS, 8 << 20)?) {
                if let Some(date) = name
                    .strip_suffix('/')
                    .and_then(|n| NaiveDate::parse_from_str(n, "%Y.%j").ok())
                {
                    days.entry(date).or_default();
                }
            }
        }
        Source::Icon => {
            let years = get_text(ICON, 1 << 20)?;
            for year in names(&years)
                .filter(|n| n.len() == 5 && n.ends_with('/') && n[..4].parse::<u16>().is_ok())
            {
                let url = format!("{ICON}{year}");
                let files = get_text(&url, 2 << 20)?;
                for name in names(&files) {
                    let Some((stamp, version)) = name
                        .strip_prefix("icon_l4-4_sami3_")
                        .and_then(|n| n.strip_suffix(".zip"))
                        .and_then(|n| n.split_once("_v"))
                    else {
                        continue;
                    };
                    let Ok(date) = NaiveDate::parse_from_str(stamp, "%Y-%m-%d") else {
                        continue;
                    };
                    let slots = days.entry(date).or_default();
                    let file = format!("{url}{name}");
                    if slots.first().is_some_and(|s| s.url >= file) {
                        continue;
                    }
                    *slots = (0..24)
                        .map(|h| Selection {
                            source,
                            valid: date.and_hms_opt(h, 0, 0).unwrap().and_utc(),
                            label: format!("ICON SAMI3 I-2 v{version}"),
                            url: file.clone(),
                        })
                        .collect();
                }
            }
        }
        Source::Wam => {
            // WRS overlaps cycles and crosses UTC midnight. Index by valid
            // time, keeping the newest cycle when more than one matches.
            let root = wamipe::NOMADS_PROD;
            let runs = get_text(root, 1 << 20)?;
            let mut valid = BTreeMap::new();
            let mut failure = None;
            for day in names(&runs).filter(|n| n.starts_with("wrs.") && n.ends_with('/')) {
                let Ok(date) = NaiveDate::parse_from_str(&day[4..day.len() - 1], "%Y%m%d") else {
                    continue;
                };
                let path = format!("{root}{day}");
                let cycles = match get_text(&path, 1 << 20) {
                    Ok(c) => c,
                    Err(e) => {
                        failure = Some(e);
                        continue;
                    }
                };
                for cycle in names(&cycles).filter(|s| matches!(*s, "00/" | "06/" | "12/" | "18/"))
                {
                    let dir = format!("{path}{cycle}");
                    let list = match get_text(&dir, 2 << 20) {
                        Ok(c) => c,
                        Err(e) => {
                            failure = Some(e);
                            continue;
                        }
                    };
                    let prefix = format!("wrs.t{}z.ipe10.", &cycle[..2]);
                    for name in names(&list) {
                        let Some(t) = name
                            .strip_prefix(&prefix)
                            .and_then(|x| x.strip_suffix(".nc"))
                            .and_then(wamipe::parse_stamp)
                        else {
                            continue;
                        };
                        if t > now {
                            continue;
                        }
                        let url = format!("{dir}{name}");
                        let label = format!("WAM-IPE WRS · init {date} {}Z", &cycle[..2]);
                        let slot = valid.entry(t).or_insert_with(|| Selection {
                            source,
                            valid: t,
                            label: label.clone(),
                            url: url.clone(),
                        });
                        if url > slot.url {
                            slot.label = label;
                            slot.url = url;
                        }
                    }
                }
            }
            if valid.is_empty() {
                if let Some(e) = failure {
                    return Err(e);
                }
            }
            for (_, s) in valid {
                days.entry(s.valid.date_naive()).or_default().push(s);
            }
        }
    }
    if days.is_empty() {
        return Err("No published archive dates found. Refresh the listing to try again.".into());
    }
    Ok(days)
}

pub(super) fn gis_slots(date: NaiveDate) -> Result<Vec<Selection>, String> {
    let mut out = Vec::new();
    let url = format!("{GIS}{}/", date.format("%Y.%j"));
    let suffix = date.format("_%Y_%j_").to_string();
    for name in names(&get_text(&url, 1 << 20)?) {
        if !name.starts_with("GIS_Ne_") {
            continue;
        }
        let Some(hour) = name
            .strip_suffix(".nc")
            .and_then(|n| n.rsplit_once(&suffix))
            .and_then(|(_, h)| h.parse().ok())
        else {
            continue;
        };
        let Some(t) = date.and_hms_opt(hour, 0, 0) else {
            continue;
        };
        out.push(Selection {
            source: Source::Gis,
            valid: t.and_utc(),
            label: "GIS · TROPS".into(),
            url: format!("{url}{name}"),
        });
    }
    out.sort_by_key(|s| s.valid);
    if out.is_empty() {
        return Err(format!("No available times for {date}."));
    }
    Ok(out)
}

pub(super) fn local_ipe10(path: &Path) -> Result<Selection, String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Missing file name.")?;
    Ok(Selection {
        source: Source::Wam,
        valid: DateTime::UNIX_EPOCH,
        label: "WAM-IPE ipe10".into(),
        url: name.into(),
    })
}

pub(super) fn time_label(s: &Selection) -> String {
    format!("{:02}:{:02} UTC", s.valid.hour(), s.valid.minute())
}
