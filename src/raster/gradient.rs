//! Display-only colour ramps. The source supplies the scale, mask and opacity.
use crate::dropdown::DropdownUi;
use crate::i18n::tr;
use egui::{Color32, Mesh, Painter, Rect, Ui};

macro_rules! gradients {
    ($($name:ident: [$($color:literal),+]),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub enum Gradient {
            #[default]
            Native,
            $($name),+
        }

        impl Gradient {
            const PRESETS: &'static [Self] = &[$(Self::$name),+];

            fn name(self) -> &'static str {
                match self {
                    Self::Native => tr("Default"),
                    $(Self::$name => stringify!($name)),+
                }
            }

            fn stops(self) -> &'static [u32] {
                match self {
                    Self::Native => &[],
                    $(Self::$name => &[$($color),+]),+
                }
            }
        }
    };
}

// Evenly spaced sRGB anchors, from low to high. Scientific palettes are
// approximations. Odd-length diverging palettes keep their midpoint at zero
// on symmetric scales.
gradients! {
    Viridis:   [0x440154, 0x472d7b, 0x3b528b, 0x2c728e, 0x21918c, 0x28ae80, 0x5ec962, 0xaddc30, 0xfde725],
    Plasma:    [0x0d0887, 0x4c02a1, 0x7e03a8, 0xaa2395, 0xcc4778, 0xe66c5c, 0xf89540, 0xfdc527, 0xf0f921],
    Inferno:   [0x000004, 0x210c4a, 0x57106e, 0x8a226a, 0xbc3754, 0xe45a31, 0xf98e09, 0xf9c932, 0xfcffa4],
    Magma:     [0x000004, 0x1d1147, 0x51127c, 0x832681, 0xb73779, 0xe75263, 0xfc8961, 0xfec488, 0xfcfdbf],
    Cividis:   [0x00224e, 0x10346c, 0x434e6c, 0x616675, 0x7d7c78, 0x9b9476, 0xbcae6c, 0xdfca55, 0xfee838],
    Turbo:     [0x30123b, 0x466be3, 0x28bceb, 0x32f298, 0xa4fc3c, 0xeccf3a, 0xfb7e21, 0xd13005, 0x7a0403],
    Spectral:  [0x1e3cc8, 0x28bedc, 0x3cc850, 0xf0dc3c, 0xe62828],
    Cubehelix: [0x000000, 0x1a2441, 0x16534c, 0x447731, 0xa07949, 0xd07e93, 0xc6b4ee, 0xcdeaf1, 0xffffff],
    Twilight:  [0xe2d9e2, 0x95b5c7, 0x6276ba, 0x592a8f, 0x2f1436, 0x741f4f, 0xb25652, 0xccac94, 0xe2d9e2],
    Coolwarm:  [0x3b4cc0, 0x6282ea, 0x8db0fe, 0xb9d0f9, 0xdddddd, 0xf5c4ad, 0xf4987a, 0xdd5f4b, 0xb40426],
    IceFire:   [0x96fafa, 0x43a4cc, 0x3844a1, 0x22233f, 0x141519, 0x4a1a28, 0xb72525, 0xe78242, 0xffedb2],
    RdBu:      [0x67001f, 0xd6604d, 0xfddbc7, 0xf7f7f7, 0xd1e5f0, 0x4393c3, 0x053061],
    RdYlBu:    [0xa50026, 0xf46d43, 0xfee090, 0xffffbf, 0xe0f3f8, 0x74add1, 0x313695],
    RdYlGn:    [0xa50026, 0xf46d43, 0xfee08b, 0xffffbf, 0xd9ef8b, 0x66bd63, 0x006837],
    BrBG:      [0x543005, 0xbf812d, 0xf6e8c3, 0xf5f5f5, 0xc7eae5, 0x35978f, 0x003c30],
    PuOr:      [0x7f3b08, 0xe08214, 0xfee0b6, 0xf7f7f7, 0xd8daeb, 0x8073ac, 0x2d004b],
    PiYG:      [0x8e0152, 0xde77ae, 0xfde0ef, 0xf7f7f7, 0xe6f5d0, 0x7fbc41, 0x276419],
    Ocean:     [0x061034, 0x13427e, 0x127ca1, 0x30bbb3, 0xc8f7da],
    Terrain:   [0x253494, 0x239bd3, 0x59c987, 0xf6ea9a, 0x946543, 0xfaf8f0],
    Sunset:    [0x29154e, 0x763590, 0xce427d, 0xff8255, 0xffe582],
    Ember:     [0x10091f, 0x6b122e, 0xd12b16, 0xfc970c, 0xfff9b2],
    Glacier:   [0x081638, 0x2253af, 0x04a4cc, 0x91ecf5, 0xffffff],
    Forest:    [0x081e27, 0x145249, 0x308359, 0x96c95a, 0xfcffa7],
    Copper:    [0x000000, 0x503220, 0xa06440, 0xef9660, 0xffc77f],
    Blues:     [0xf7fbff, 0xc6dbef, 0x6baed6, 0x2171b5, 0x08306b],
    Greens:    [0xf7fcf5, 0xc7e9c0, 0x74c476, 0x238b45, 0x00441b],
    Reds:      [0xfff5f0, 0xfcbba1, 0xfb6a4a, 0xcb181d, 0x67000d],
    Purples:   [0xfcfbfd, 0xdadaeb, 0x9e9ac8, 0x6a51a3, 0x3f007d],
    Grayscale: [0x000000, 0xffffff],
    Inverse:   [0xffffff, 0x000000],
}

impl Gradient {
    /// Native continuous grids, algebra and histogram bins use spectral.
    #[inline]
    pub fn rgb(self, t: f32) -> [f32; 3] {
        let stops = self.stops();
        if stops.is_empty() {
            return crate::realtime::spectral(t);
        }
        let x = t.clamp(0., 1.) * (stops.len() - 1) as f32;
        let i = (x as usize).min(stops.len() - 2);
        let f = x - i as f32;
        let [_, r, g, b] = stops[i].to_be_bytes();
        let [_, r1, g1, b1] = stops[i + 1].to_be_bytes();
        let lerp = |a: u8, b: u8| a as f32 + (b as f32 - a as f32) * f;
        [lerp(r, r1), lerp(g, g1), lerp(b, b1)]
    }

    #[inline]
    pub fn rgb_or(self, t: f32, native: impl FnOnce() -> [f32; 3]) -> [f32; 3] {
        if self == Self::Native {
            native()
        } else {
            self.rgb(t)
        }
    }

    pub fn color(self, t: f32) -> Color32 {
        let [r, g, b] = self.rgb(t);
        Color32::from_rgb(r as u8, g as u8, b as u8)
    }

    pub fn paint(self, painter: &Painter, rect: Rect) {
        let mut mesh = Mesh::default();
        let n = self.stops().len().max(5) - 1;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let x = egui::lerp(rect.x_range(), t);
            let color = self.color(t);
            mesh.colored_vertex(egui::pos2(x, rect.top()), color);
            mesh.colored_vertex(egui::pos2(x, rect.bottom()), color);
            if i > 0 {
                let k = 2 * i as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k, k - 1, k + 1);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    fn preview(self) -> egui::Atom<'static> {
        egui::Atom::paint(egui::vec2(58., 10.), move |ui, args| {
            self.paint(ui.painter(), args.rect);
        })
    }

    pub fn picker(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            crate::app::control_label(ui, tr("Gradient"));
            let menu = egui::ComboBox::from_id_salt("gradient")
                .width(ui.available_width()).truncate()
                .height(310.);
            let menu = if *self == Self::Native {
                menu.selected_text(self.name())
            } else {
                menu.selected_text((self.preview(), self.name()))
            };
            menu.show_ui(ui, |ui| {
                ui.dropdown_value(self, Self::Native, Self::Native.name());
                for &g in Self::PRESETS {
                    ui.dropdown_value(self, g, (g.preview(), g.name()));
                }
            }).response.on_hover_text(self.name());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::realtime::Colormap;

    #[test]
    fn presets_interpolate_and_keep_the_sources_mask_and_opacity() {
        assert_eq!(Gradient::Grayscale.rgb(0.5), [127.5; 3]);
        assert_eq!(Gradient::Native.rgb(0.25), crate::realtime::spectral(0.25));
        for &g in Gradient::PRESETS {
            assert_eq!(g.rgb(-1.), g.rgb(0.));
            assert_eq!(g.rgb(2.), g.rgb(1.));
            assert_ne!(g.rgb(0.), g.rgb(0.5));
            for map in [
                Colormap::Aurora,
                Colormap::Absorption,
                Colormap::SoilMoisture,
                Colormap::Anomaly,
                Colormap::Rise { full: 50 },
                Colormap::Fof2,
            ] {
                for v in [f32::NAN, -10., 0., 0.3, 5., 50.] {
                    assert_eq!(
                        map.rgba_with_gradient(v, g).map(|(_, a)| a),
                        map.rgba(v).map(|(_, a)| a)
                    );
                }
            }
        }
    }
}
