//! Orthographic orbit around the A–B section. Yaw always rotates about
//! the upright axis. Elevation is independent of the chosen bearing.
use crate::dropdown::DropdownUi;
use super::{cross_track_side, nice_step, RayPoint, SliceTransform, SliceView};
use crate::raytraces::Layer;
use egui::{Color32, FontId, Painter, PointerButton, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// One scale for all visible runs, independent of which station transmitted.
/// A minimum width prevents floating-point drift being magnified into a route.
pub fn half_width(traces: &[&Layer]) -> Option<f64> {
    let max = traces
        .iter()
        .filter_map(|l| l.peak_cross_km)
        .reduce(f64::max)?
        .max(1.);
    let step = nice_step(max, 5.);
    Some((max / step).ceil() * step)
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Orbit {
    yaw: f32,
    tilt: f32,
}

impl Orbit {
    pub(super) fn oblique() -> Self {
        Self {
            yaw: -14_f32.to_radians(),
            tilt: 32_f32.to_radians(),
        }
    }

    const END: Self = Self {
        yaw: -FRAC_PI_2,
        tilt: 0.,
    };
    const TOP: Self = Self {
        yaw: 0.,
        tilt: FRAC_PI_2,
    };

    pub(super) fn rotate(&mut self, delta: Vec2) {
        // Avoid changing either exact cardinal angle on a zero-delta frame.
        if delta.x != 0. {
            self.yaw = (self.yaw - delta.x * 0.008 + PI).rem_euclid(TAU) - PI;
        }
        self.tilt = (self.tilt + delta.y * 0.008).clamp(-FRAC_PI_2, FRAC_PI_2);
    }
}

impl SliceTransform {
    pub fn surface_width(&self, rays: Option<f64>, length: f64) -> Option<f64> {
        rays.map(|half| {
            if self.wide_map {
                // Leave the ray positions registered while showing enough of the
                // surrounding geography to recognize a very narrow path.
                half.max((length * 0.12).ceil().min(2500.))
            } else {
                half
            }
        })
    }

    fn reset(&mut self, spatial: bool) {
        *self = Self {
            orbit: spatial.then(Orbit::oblique),
            ..Default::default()
        };
    }

    fn drag(&mut self, spatial: bool, pan: bool, delta: Vec2) {
        if spatial {
            let orbit = self.orbit.get_or_insert_with(Orbit::oblique);
            if !pan {
                orbit.rotate(delta);
                return;
            }
        } else {
            self.orbit = None;
            self.wide_map = false;
        }
        self.pan += delta;
    }

    pub fn interact(&mut self, response: &egui::Response, spatial: bool) {
        let pan = !response.dragged_by(PointerButton::Primary)
            || response.ctx.input(|i| i.modifiers.shift);
        self.drag(spatial, pan, response.drag_delta());
        if response.double_clicked() {
            self.reset(spatial);
        }
    }

    /// Keep controls in screen space so returning to the side never depends
    /// on the orientation, zoom or position of the plot.
    pub fn controls(&mut self, ui: &mut egui::Ui, rect: Rect, density: bool, half_km: Option<f64>) {
        let compact = density || half_km.is_some();
        let label = if compact {
            "Reset".to_owned()
        } else if self.is_identity() {
            "Reset view".to_owned()
        } else {
            format!("Reset view ({:.1}×)", self.zoom)
        };
        // These controls overlay an already allocated plot. Advancing the
        // parent's cursor here would feed their height back into the dock.
        let font = egui::TextStyle::Button.resolve(ui.style());
        let button_width = |ui: &egui::Ui, text: &str| {
            ui.painter()
                .layout_no_wrap(text.into(), font.clone(), Color32::WHITE)
                .size()
                .x
                .ceil()
                + 2. * ui.spacing().button_padding.x
                + 2.
        };
        let height = (ui.text_style_height(&egui::TextStyle::Button)
            + 2. * ui.spacing().button_padding.y)
            .max(22.);
        let size = Vec2::new(
            button_width(ui, &label)
                .max(if compact { 74. } else { 150. })
                .min(rect.width() - 20.),
            height,
        );
        let reset = Rect::from_min_size(rect.right_bottom() - size - Vec2::new(10., 8.), size);
        let help = if half_km.is_some() {
            "Drag to rotate. Shift-drag or right-drag to pan. Scroll or pinch to zoom. Double-click to reset."
        } else {
            "Scroll or pinch over the slice to zoom about the pointer, drag to pan, double-click to reset."
        };
        if ui
            .place(reset, egui::Button::new(label).truncate())
            .on_hover_text(help)
            .clicked()
        {
            self.reset(half_km.is_some());
        }
        let Some(half) = half_km else { return };
        let views = [
            ("3D", Orbit::oblique(), "Return to the oblique view."),
            (
                "Side",
                Orbit::default(),
                "Original distance and height profile.",
            ),
            (
                "End",
                Orbit::END,
                "Look straight along the path from A towards B.",
            ),
            (
                "Top",
                Orbit::TOP,
                "Look straight down onto the ground tracks.",
            ),
        ];
        let view_width = views
            .iter()
            .map(|(name, _, _)| button_width(ui, name))
            .fold(42., f32::max);
        let wide_label = if self.wide_map {
            "Fit rays"
        } else {
            "Wider map"
        };
        let wide_width = button_width(ui, wide_label).max(85.);
        let available = reset.left() - rect.left() - 10.;
        let mut left = reset.left();
        let mut slot = |w: f32| {
            left -= w + 4.;
            Rect::from_min_size(egui::pos2(left, reset.top()), Vec2::new(w, height))
        };
        let buttons_width = (view_width + 4.) * views.len() as f32;
        if available >= buttons_width {
            for (name, orbit, description) in views.into_iter().rev() {
                let selected = self.orbit == Some(orbit);
                if ui
                    .place(
                        slot(view_width),
                        egui::Button::new(name).selected(selected).truncate(),
                    )
                    .on_hover_text(description)
                    .clicked()
                {
                    self.orbit = Some(orbit);
                }
            }
        } else {
            let r = slot((available - 4.).min(86.));
            let mut overlay = ui.new_child(egui::UiBuilder::new().max_rect(r));
            egui::ComboBox::from_id_salt("slice-angle")
                .width(r.width())
                .truncate()
                .selected_text("View")
                .show_ui(&mut overlay, |ui| {
                    for (name, orbit, _) in views {
                        ui.dropdown_value(&mut self.orbit, Some(orbit), name);
                    }
                });
        }
        if self.orbit == Some(Orbit::default()) {
            return;
        }
        let width_help = format!("The basemap spans ±{} km on either side of A–B. Switch between fitting the rays and showing more geography.", crate::layers::fmt_deg(half));
        if available >= buttons_width + wide_width + 4. {
            if ui
                .place(slot(wide_width), egui::Button::new(wide_label).truncate())
                .on_hover_text(width_help)
                .clicked()
            {
                self.wide_map = !self.wide_map;
            }
        }
        let width = left - rect.left() - 18.;
        let note = if width > 365. {
            format!(
                "Cross-track ±{} km   ·   Drag to rotate   ·   Shift-drag to pan",
                crate::layers::fmt_deg(half)
            )
        } else if width > 160. {
            format!("Cross-track ±{} km", crate::layers::fmt_deg(half))
        } else {
            return;
        };
        let galley = ui.painter().layout_no_wrap(
            note,
            FontId::proportional(crate::MIN_FONT_PT),
            Color32::from_rgb(180, 203, 219),
        );
        let pos = egui::pos2(left, reset.center().y)
            - Vec2::new(galley.size().x + 10., galley.size().y / 2.);
        ui.painter().rect_filled(
            Rect::from_min_size(pos, galley.size()).expand(3.),
            3.,
            Color32::from_black_alpha(170),
        );
        ui.painter().galley(pos, galley, Color32::WHITE);
    }
}

pub(super) struct Camera {
    sin_yaw: f32,
    cos_yaw: f32,
    sin_tilt: f32,
    cos_tilt: f32,
    half_km: f64,
    depth: f32,
    fit: f32,
}

impl Camera {
    fn new(view: &SliceView, orbit: Orbit, half_km: f64) -> Self {
        let axes = |a: f32| {
            if a.abs() == FRAC_PI_2 {
                (a.signum(), 0.)
            } else {
                a.sin_cos()
            }
        };
        let (sin_yaw, cos_yaw) = axes(orbit.yaw);
        let (sin_tilt, cos_tilt) = axes(orbit.tilt);
        let inner = view.rect.shrink2(Vec2::new(70., 24.));
        let available = (inner.size() * 0.5).max(Vec2::splat(1.));
        let size = view.profile_size * 0.5;
        let depth = (available.y * 0.86).min(available.x * 0.7);
        // Use the laid-out profile's actual bounds. A curved short path may
        // occupy only a fraction of the panel width.
        let x = size.x * cos_yaw.abs() + depth * sin_yaw.abs();
        let y =
            size.y * cos_tilt + sin_tilt.abs() * (size.x * sin_yaw.abs() + depth * cos_yaw.abs());
        let fit = (available.x / x.max(1.))
            .min(available.y / y.max(1.))
            .min(1.);
        Self {
            sin_yaw,
            cos_yaw,
            sin_tilt,
            cos_tilt,
            half_km,
            depth,
            fit,
        }
    }

    // Turn about world vertical, then pitch about the camera's right axis.
    // At End the horizontal coordinate is entirely cross-track displacement.
    pub(super) fn project(&self, p: Vec2, cross_km: f64) -> Vec2 {
        let z = (cross_km / self.half_km) as f32 * self.depth;
        let along = z * self.cos_yaw - p.x * self.sin_yaw;
        Vec2::new(
            p.x * self.cos_yaw + z * self.sin_yaw,
            p.y * self.cos_tilt - along * self.sin_tilt,
        ) * self.fit
    }

    pub(super) fn depth(&self) -> (f64, f32) {
        (self.half_km, self.depth)
    }

    // Columns of the same orthographic projection used by project(), on
    // coordinates with the cross-track axis already in layout points.
    pub(super) fn matrix(&self, zoom: f32) -> [f32; 9] {
        let x = self.project(Vec2::X, 0.) * zoom;
        let y = self.project(Vec2::Y, 0.) * zoom;
        let z = self.project(Vec2::ZERO, self.half_km) * (zoom / self.depth);
        [x.x, x.y, 0., y.x, y.y, 0., z.x, z.y, 0.]
    }

    fn facing(&self) -> bool {
        // Edge-on, many profile samples project to the same pixel. Don't
        // try to invert a collapsed plane or stack its labels in one line.
        (self.cos_tilt * self.cos_yaw).abs() >= 0.12
    }

    pub(super) fn plane(&self, screen: Vec2) -> Option<Vec2> {
        if !self.facing() {
            return None;
        }
        let p = screen / self.fit;
        let x = p.x / self.cos_yaw;
        Some(Vec2::new(
            x,
            (p.y - x * self.sin_yaw * self.sin_tilt) / self.cos_tilt,
        ))
    }
}

impl SliceView {
    pub(super) fn with_depth(mut self, half_km: Option<f64>) -> Self {
        if let Some(orbit) = self.view.orbit.filter(|o| *o != Orbit::default()) {
            self.camera = half_km.map(|half| Camera::new(&self, orbit, half));
        }
        self
    }

    pub(super) fn shows_profile(&self) -> bool {
        self.camera.as_ref().is_none_or(Camera::facing)
    }

    pub(super) fn ground_depth(&self, d: f64) -> f32 {
        let p = self.base(d, 0.) - self.rect.center();
        self.camera
            .as_ref()
            .map_or(0., |c| p.y * c.sin_tilt - p.x * c.sin_yaw * c.cos_tilt)
    }

    pub(super) fn ground_track(
        &self,
        painter: &Painter,
        points: &[RayPoint],
        from_b: bool,
        color: Color32,
    ) {
        if !points
            .iter()
            .any(|p| cross_track_side(p.cross_km).is_some())
        {
            return;
        }
        let span: Vec<_> = points
            .iter()
            .map(|p| {
                let z = if from_b { -p.cross_km } else { p.cross_km };
                self.project(p.distance_km, 0., z)
            })
            .collect();
        painter.extend(Shape::dashed_line(
            &span,
            Stroke::new(1.2, color.gamma_multiply(0.55)),
            4.,
            3.,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::new(17., 43.), Vec2::new(970., 328.))
    }

    #[test]
    fn side_matches_original_profile_and_rotation_preserves_the_reference_plane() {
        let rect = rect();
        for (curved, length) in [(false, 3000.), (true, 3000.), (true, 34000.)] {
            let mut t = SliceTransform::default();
            let side = SliceView::new(rect, length, 400., curved, t).with_depth(Some(20.));
            let plain = SliceView::new(rect, length, 400., curved, t);
            for z in [-20., 0., 20.] {
                assert_eq!(
                    side.project(length * 0.4, 238., z),
                    plain.to_screen(length * 0.4, 238.)
                );
            }
            t.orbit = Some(Orbit::oblique());
            let angled = SliceView::new(rect, length, 400., curved, t).with_depth(Some(20.));
            let center = angled.to_screen(length * 0.4, 238.);
            let near = angled.project(length * 0.4, 238., -12.);
            let far = angled.project(length * 0.4, 238., 12.);
            assert!(near.y > center.y && far.y < center.y);
            assert!(near.lerp(far, 0.5).distance(center) < 0.001);
            t.zoom_about(1.8, near, rect.center());
            let zoomed = SliceView::new(rect, length, 400., curved, t).with_depth(Some(20.));
            assert!(zoomed.project(length * 0.4, 238., -12.).distance(near) < 0.001);
            for delta in [Vec2::ZERO, Vec2::new(300., -40.), Vec2::new(-380., 50.)] {
                t.drag(true, false, delta);
                let v = SliceView::new(rect, length, 400., curved, t).with_depth(Some(20.));
                for fraction in [0.02, 0.22, 0.5, 0.91] {
                    let d = length * fraction;
                    let (x, h) = v.unproject(v.to_screen(d, 185.)).unwrap();
                    assert!((x - d).abs() < 0.1 && (h - 185.).abs() < 0.1, "{x} {h}");
                    assert!((v.up(d).length() - 1.).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn end_and_top_are_exact_and_dont_invert_a_collapsed_profile() {
        for orbit in [Orbit::END, Orbit::TOP] {
            let t = SliceTransform {
                orbit: Some(orbit),
                ..Default::default()
            };
            let view = SliceView::new(rect(), 6000., 400., false, t).with_depth(Some(10.));
            let point = view.project(100., 30., 10.);
            assert!(rect().contains(point));
            assert!(!view.shows_profile());
            assert!(view.unproject(point).is_none());
            assert!(point.distance(view.project(100., 30., -10.)) > 100.);
            if orbit == Orbit::END {
                assert_eq!(point, view.project(5500., 30., 10.));
                assert!(point.x < rect().center().x);
            } else {
                assert_eq!(point, view.project(100., 380., 10.));
                assert!(point.y < rect().center().y);
            }
        }
    }

    #[test]
    fn dragging_can_pass_the_end_and_reach_both_poles() {
        let mut orbit = Orbit::default();
        orbit.rotate(Vec2::new(300., 500.));
        assert!(orbit.yaw < -FRAC_PI_2);
        assert_eq!(orbit.tilt, FRAC_PI_2);
        orbit.rotate(Vec2::new(0., -500.));
        assert_eq!(orbit.tilt, -FRAC_PI_2);
        let mut t = SliceTransform::default();
        assert_eq!(t.surface_width(Some(10.), 6000.), Some(10.));
        t.wide_map = true;
        assert_eq!(t.surface_width(Some(10.), 6000.), Some(720.));
        assert_eq!(t.surface_width(Some(900.), 6000.), Some(900.));
        assert_eq!(t.surface_width(None, 6000.), None);
    }

    #[test]
    fn only_visible_spatial_layers_rotate_and_hiding_them_restores_pan() {
        let mut t = SliceTransform::default();
        let drag = Vec2::new(-20., 12.);
        t.drag(true, false, Vec2::ZERO);
        assert_eq!(t.orbit, Some(Orbit::oblique()));
        t.drag(true, false, drag);
        assert_ne!(t.orbit, Some(Orbit::oblique()));
        assert_eq!(t.pan, Vec2::ZERO);
        let angle = t.orbit;
        t.drag(true, true, drag);
        assert_eq!(t.pan, drag);
        assert_eq!(t.orbit, angle);
        assert!(SliceView::new(rect(), 3000., 500., false, t)
            .with_depth(None)
            .camera
            .is_none());
        t.drag(false, false, drag);
        assert_eq!(t.pan, drag * 2.);
        assert_eq!(t.orbit, None);
    }

    #[test]
    fn slice_controls_only_offer_rotation_for_spatial_runs() {
        let ctx = egui::Context::default();
        let mut t = SliceTransform::default();
        for (range, orbit) in [
            (None, Orbit::default()),
            (Some(15.), Orbit::default()),
            (Some(15.), Orbit::oblique()),
        ] {
            t.orbit = range.map(|_| orbit);
            let mut out = ctx.run_ui(Default::default(), |ui| {
                t.controls(ui, rect(), false, range);
            });
            out.textures_delta.clear();
            let has = |name| {
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text()==name))
            };
            for label in ["3D", "Side", "End", "Top"] {
                assert_eq!(has(label), range.is_some());
            }
            assert_eq!(has("Wider map"), orbit == Orbit::oblique());
        }
    }
}
