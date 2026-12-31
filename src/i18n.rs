//! Offline UI catalogs. English is both the key and the fallback. Only look up
//! display text, never identifiers, model inputs or names supplied by the user.
use crate::dropdown::DropdownUi;
use std::{cell::Cell, collections::HashMap, fmt::Display, path::Path, sync::OnceLock};
use unicode_bidi::{BidiInfo, Level};

struct Entry {
    logical: String,
    visual: Option<String>,
}

struct Language {
    code: &'static str,
    name: &'static str,
    json: &'static str,
    entries: OnceLock<HashMap<String, Entry>>,
}

macro_rules! language {
    ($code:literal, $name:literal) => {
        Language {
            code: $code,
            name: $name,
            json: include_str!(concat!("../assets/i18n/", $code, ".json")),
            entries: OnceLock::new(),
        }
    };
}

static LANGUAGES: [Language; 13] = [
    language!("en", "English"),
    language!("fr", "Français"),
    language!("it", "Italiano"),
    language!("de", "Deutsch"),
    language!("es", "Español"),
    language!("zh", "简体中文"),
    language!("ja", "日本語"),
    language!("ko", "한국어"),
    language!("pt", "Português"),
    language!("ar", "العربية"),
    language!("uk", "Українська"),
    language!("ru", "Русский"),
    language!("he", "עברית"),
];

// egui builds the interface on one thread. Workers, file formats and CLI
// parsing keep the source language even while a different UI is active.
thread_local! {
    static ACTIVE: Cell<&'static Language> = const { Cell::new(&LANGUAGES[0]) };
}

fn language(code: &str) -> &'static Language {
    LANGUAGES
        .iter()
        .find(|l| l.code == code)
        .unwrap_or(&LANGUAGES[0])
}

#[cfg(test)]
pub(crate) fn with_language(code: &str, test: impl FnOnce()) {
    let previous = ACTIVE.replace(language(code));
    test();
    ACTIVE.set(previous);
}

fn load(dir: &Path) -> &'static Language {
    std::fs::read(dir.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|v| Some(language(v.get("language")?.as_str()?)))
        .unwrap_or(&LANGUAGES[0])
}

impl Language {
    fn rtl(&self) -> bool {
        matches!(self.code, "ar" | "he")
    }

    fn entry(&self, key: &str) -> Option<&Entry> {
        if self.code == "en" {
            return None;
        }
        self.entries
            .get_or_init(|| {
                let data: HashMap<String, String> =
                    serde_json::from_str(self.json).expect("invalid UI catalog");
                data.into_iter()
                    .map(|(key, logical)| {
                        let visual = self.rtl().then(|| self.display(&logical));
                        (key, Entry { logical, visual })
                    })
                    .collect()
            })
            .get(key)
    }

    // egui shapes each font run with HarfRust. It already renders the
    // letters within Arabic and Hebrew words right to left, but the runs
    // themselves (split by spaces and Latin text) are placed left to right.
    fn display(&self, text: &str) -> String {
        if !self.rtl() || !text.chars().any(rtl_script) {
            return text.to_owned();
        }
        let mut out = String::with_capacity(text.len());
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let bidi = BidiInfo::new(line, Some(Level::rtl()));
            for p in &bidi.paragraphs {
                let (levels, runs) = bidi.visual_runs(p, p.range.clone());
                for run in runs {
                    if levels[run.start].is_rtl() {
                        append_rtl(&mut out, &line[run]);
                    } else {
                        out.push_str(&line[run]);
                    }
                }
            }
        }
        out
    }
}

fn rtl_script(c: char) -> bool {
    ('\u{0590}'..='\u{06ff}').contains(&c)
}

fn append_rtl(out: &mut String, run: &str) {
    let mut end = run.len();
    for (index, c) in run.char_indices().rev() {
        if !rtl_script(c) {
            out.push_str(&run[index + c.len_utf8()..end]);
            out.push(match c {
                '(' => ')',
                ')' => '(',
                '[' => ']',
                ']' => '[',
                '{' => '}',
                '}' => '{',
                '<' => '>',
                '>' => '<',
                _ => c,
            });
            end = index;
        }
    }
    out.push_str(&run[..end]);
}

pub fn tr(key: &str) -> &str {
    ACTIVE
        .get()
        .entry(key)
        .map_or(key, |e| e.visual.as_deref().unwrap_or(&e.logical))
}

pub fn logical(key: &str) -> &str {
    ACTIVE.get().entry(key).map_or(key, |e| &e.logical)
}

pub fn display(text: &str) -> String {
    ACTIVE.get().display(text)
}

/// Wrap a paragraph in reading order, then lay out each right-to-left line.
pub fn small(ui: &mut egui::Ui, key: &str) -> egui::Response {
    let lang = ACTIVE.get();
    if !lang.rtl() || !ui.available_width().is_finite() {
        return ui.small(tr(key));
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let measure = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font.clone(), ui.visuals().text_color())
            .size()
            .x
    };
    let mut lines = Vec::new();
    for paragraph in logical(key).split('\n') {
        let mut line = String::new();
        let mut width = 0.;
        for word in paragraph.split_inclusive(' ') {
            let advance = measure(word);
            if !line.is_empty() && width + advance > ui.available_width() {
                lines.push(lang.display(line.trim()));
                line.clear();
                width = 0.;
            }
            line.push_str(word);
            width += advance;
        }
        lines.push(lang.display(line.trim()));
    }
    ui.small(lines.join("\n"))
}

/// Numbered placeholders let each language choose word order. Interpolated
/// values are written once, so braces in a station name stay literal.
pub fn msg(key: &str, args: &[&dyn Display]) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    let mut rest = logical(key);
    let rtl = ACTIVE.get().rtl() && rest.chars().any(rtl_script);
    while let Some((before, tail)) = rest.split_once('{') {
        let Some((index, after)) = tail.split_once('}') else {
            break;
        };
        let Some(arg) = index.parse::<usize>().ok().and_then(|i| args.get(i)) else {
            break;
        };
        result.push_str(before);
        if rtl {
            // Isolate paths, signed numbers and callsigns from the paragraph.
            write!(result, "\u{2068}{arg}\u{2069}").unwrap();
        } else {
            write!(result, "{arg}").unwrap();
        }
        rest = after;
    }
    result.push_str(rest);
    if rtl {
        display(&result).replace(['\u{2068}', '\u{2069}'], "")
    } else {
        result
    }
}

fn install(ctx: &egui::Context, lang: &'static Language) {
    ACTIVE.set(lang);
    let mut fonts = egui::FontDefinitions::default();
    let mut fallbacks: [_; 5] = [
        (
            "zh",
            include_bytes!("../assets/fonts/NotoSansSC.ttf").as_slice(),
        ),
        (
            "ja",
            include_bytes!("../assets/fonts/NotoSansJP.ttf").as_slice(),
        ),
        (
            "ko",
            include_bytes!("../assets/fonts/NotoSansKR.ttf").as_slice(),
        ),
        (
            "ar",
            include_bytes!("../assets/fonts/NotoSansArabic.ttf").as_slice(),
        ),
        (
            "he",
            include_bytes!("../assets/fonts/NotoSansHebrew.ttf").as_slice(),
        ),
    ];
    // Prefer the regional forms for shared Han characters. All scripts are
    // available in every language so the picker always shows native names.
    fallbacks.sort_by_key(|(code, _)| *code != lang.code);
    for (code, data) in fallbacks {
        fonts
            .font_data
            .insert(code.into(), egui::FontData::from_static(data).into());
        for family in fonts.families.values_mut() {
            family.push(code.into());
        }
    }
    ctx.set_fonts(fonts);
    ctx.request_repaint();
}

pub fn init(ctx: &egui::Context) {
    let lang = crate::locations::config_dir()
        .as_deref()
        .map(load)
        .unwrap_or(&LANGUAGES[0]);
    install(ctx, lang);
}

fn picker(ui: &mut egui::Ui, current: &Language) -> &'static str {
    let mut selected = current.code;
    ui.horizontal_wrapped(|ui| {
        ui.strong(tr("Language"));
        egui::ComboBox::from_id_salt("language")
            .width(164.)
            .height(360.)
            .selected_text(current.display(current.name))
            .show_ui(ui, |ui| {
                for lang in &LANGUAGES {
                    ui.dropdown_value(&mut selected, lang.code, lang.display(lang.name));
                }
            });
    });
    selected
}

pub fn controls(ui: &mut egui::Ui, error: &mut Option<String>) {
    let current = ACTIVE.get();
    let selected = picker(ui, current);
    if selected != current.code {
        match crate::compute::save_setting("language", selected.into()) {
            Ok(()) => {
                install(ui.ctx(), language(selected));
                ui.ctx().request_discard("language changed");
                *error = None;
            }
            Err(e) => *error = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    fn placeholders(s: &str) -> Vec<char> {
        let mut indices = s
            .split('{')
            .skip(1)
            .map(|slot| {
                let mut chars = slot.chars();
                let digit = chars.next().unwrap();
                assert!(digit.is_ascii_digit() && chars.next() == Some('}'), "{s}");
                digit
            })
            .collect::<Vec<_>>();
        indices.sort_unstable();
        indices
    }

    #[test]
    fn catalogs_have_matching_keys_and_placeholders() {
        let mut keys = None;
        let mut codes = HashSet::new();
        for lang in &LANGUAGES {
            assert!(codes.insert(lang.code));
            if lang.code == "en" {
                continue;
            }
            let labels: HashMap<String, String> = serde_json::from_str(lang.json).unwrap();
            for key in [
                "Language",
                "Settings",
                "Map Layers",
                "Library",
                "Raster layers",
            ] {
                assert_ne!(labels[key], key, "{} {key}", lang.code);
            }
            for (key, text) in &labels {
                assert!(!text.trim().is_empty(), "{key}");
                assert_eq!(placeholders(key), placeholders(text), "{} {key}", lang.code);
            }
            let this: BTreeSet<_> = labels.into_keys().collect();
            assert_eq!(keys.get_or_insert_with(|| this.clone()), &this);
        }
        assert_eq!(codes.len(), 13);
    }

    #[test]
    fn missing_or_unknown_settings_use_english() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()).code, "en");
        for (setting, expected) in [
            ("{}", "en"),
            (r#"{"language":"xx"}"#, "en"),
            (r#"{"language":"ja","cache_limit_mb":250}"#, "ja"),
        ] {
            std::fs::write(dir.path().join("settings.json"), setting).unwrap();
            assert_eq!(load(dir.path()).code, expected);
        }
    }

    #[test]
    fn rtl_labels_keep_numbers_and_identifiers_intact() {
        assert_eq!(language("he").display("שפת ממשק"), "ממשק שפת");
        assert_eq!(language("ar").display("لغة الواجهة"), "الواجهة لغة");
        for code in ["ar", "he"] {
            ACTIVE.set(language(code));
            let text = msg("Station {0} · {1}", &[&"A", &"K1XYZ (14.250 MHz)"]);
            assert!(text.contains("K1XYZ (14.250 MHz)"), "{text}");
            assert!(msg("In {0}", &[&"/path/to/cache"]).contains("/path/to/cache"));
        }
        ACTIVE.set(language("en"));
        assert_eq!(msg("Station {0} · {1}", &[&"A", &"{0}"]), "Station A · {0}");
        assert_eq!(tr("Unlisted value"), "Unlisted value");
    }

    #[test]
    fn picker_switches_languages_using_native_names() {
        use egui::{Event, PointerButton, RawInput, Shape};
        let ctx = egui::Context::default();
        install(&ctx, language("en"));
        let frame = |events| {
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let current = ACTIVE.get();
                    let code = picker(ui, current);
                    if current.code != code {
                        install(ui.ctx(), language(code));
                    }
                },
            );
            output.textures_delta.clear();
            output.shapes
        };
        let click = |label: &str| {
            let pos = frame(vec![])
                .into_iter()
                .find_map(|shape| match shape.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"));
            for pressed in [true, false] {
                frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]);
            }
        };
        for lang in LANGUAGES.iter().skip(1).chain(&LANGUAGES[..1]) {
            let current = ACTIVE.get();
            click(&current.display(current.name));
            click(&lang.display(lang.name));
            assert_eq!(ACTIVE.get().code, lang.code);
            assert_eq!(tr("Language") == "Language", lang.code == "en");
        }
    }

    #[test]
    fn all_native_names_and_catalogs_render_with_bundled_fonts() {
        let ctx = egui::Context::default();
        let mut glyphs = BTreeSet::new();
        for lang in &LANGUAGES {
            glyphs.extend(lang.display(lang.name).chars());
            let labels: HashMap<String, String> = serde_json::from_str(lang.json).unwrap();
            for key in labels.keys() {
                ACTIVE.set(lang);
                glyphs.extend(tr(key).chars().filter(|c| !c.is_whitespace()));
            }
        }
        install(&ctx, language("en"));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            // Check the glyphs after shaping. Reversing letters twice would
            // give the correct coverage but render a backwards language name.
            let word = language("he").display("עברית");
            let galley = ui.painter().layout_no_wrap(
                word,
                egui::FontId::proportional(crate::MIN_FONT_PT),
                egui::Color32::WHITE,
            );
            assert_eq!(galley.rows[0].glyphs[0].chr, 'ת');
            ui.fonts_mut(|fonts| {
                let missing = glyphs
                    .iter()
                    .filter(|&&c| !fonts.has_glyph(&egui::FontId::proportional(crate::MIN_FONT_PT), c))
                    .collect::<String>();
                assert!(missing.is_empty(), "Missing UI glyphs: {missing:?}");
            });
        });
        output.textures_delta.clear();
    }
}
