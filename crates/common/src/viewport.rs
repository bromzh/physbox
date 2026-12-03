//! Shared perspective projection, labels and point sprite.

use bevy_math::DVec3;
use egui::{Color32, Pos2, Vec2};
use std::ops::RangeInclusive;

/// Give the scene all remaining space and place its ☰ panel button in the corner.
pub fn allocate(ui: &mut egui::Ui, sense: egui::Sense) -> (egui::Rect, egui::Response) {
    let scene = ui.available_rect_before_wrap();
    crate::workspace::set_viewport(ui.ctx(), scene);
    crate::workspace::panel_picker(ui.ctx(), scene);
    let response = ui.allocate_rect(scene, sense);
    (scene, response)
}

/// Persistent orbital-camera orientation and relative zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Orbit {
    /// Initial view with unit zoom.
    pub const fn new(yaw: f32, pitch: f32) -> Self {
        Self {
            yaw,
            pitch,
            zoom: 1.0,
        }
    }
}

/// Custom perspective-camera parameters for Physbox three-dimensional scene coordinates.
/// Project on the CPU, then submit points to egui as one mesh.
pub struct View {
    /// Camera orbit center in scene coordinates.
    pub origin: DVec3,
    /// Projection center in logical egui pixels.
    pub center: Pos2,
    /// Screen scale of normalized coordinates.
    pub scale: f32,
    /// Horizontal rotation in radians.
    pub yaw: f32,
    /// Vertical rotation in radians.
    pub pitch: f32,
    /// Camera half-span in model units for coordinate normalization.
    pub extent: f64,
}
impl View {
    /// Center by lateral translation without changing depth or perspective object size.
    pub fn pan_to(&mut self, focus: DVec3) {
        let (sy, cy) = f64::from(self.yaw).sin_cos();
        let (sp, cp) = f64::from(self.pitch).sin_cos();
        let forward = DVec3::new(-sy * cp, cy * cp, sp);
        self.origin = focus - forward * focus.dot(forward);
    }
    /// Perspective-center position in physical coordinates, consistent with project.
    /// The camera looks from depth -90 normalized units toward the origin.
    pub fn eye(&self) -> DVec3 {
        let (sy, cy) = f64::from(self.yaw).sin_cos();
        let (sp, cp) = f64::from(self.pitch).sin_cos();
        self.origin - 90.0 * self.extent / 16.0 * DVec3::new(-sy * cp, cy * cp, sp)
    }
    /// Convert model coordinates to screen position and normalized sorting depth.
    /// Apply camera scale/rotation first, then perspective diminution with distance.
    pub fn project(&self, p: DVec3) -> (Pos2, f32) {
        let p = (p - self.origin) * 16.0 / self.extent;
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let x = p.x as f32 * cy + p.y as f32 * sy;
        let y = -p.x as f32 * sy + p.y as f32 * cy;
        let z = p.z as f32 * cp - y * sp;
        let depth = p.z as f32 * sp + y * cp;
        (
            self.center + Vec2::new(x, -z) * self.scale * (90.0 / (90.0 + depth).max(1.0)),
            depth,
        )
    }
}
/// Prepared projection avoids repeating camera trigonometry for every point.
pub struct Projection {
    origin: DVec3,
    center: Pos2,
    scale: f32,
    normalization: f64,
    sy: f32,
    cy: f32,
    sp: f32,
    cp: f32,
}
impl Projection {
    pub fn new(view: &View) -> Self {
        let (sy, cy) = view.yaw.sin_cos();
        let (sp, cp) = view.pitch.sin_cos();
        Self {
            origin: view.origin,
            center: view.center,
            scale: view.scale,
            normalization: 16.0 / view.extent,
            sy,
            cy,
            sp,
            cp,
        }
    }
    #[inline]
    pub fn project(&self, p: DVec3) -> (Pos2, f32) {
        let p = (p - self.origin) * self.normalization;
        let x = p.x as f32 * self.cy + p.y as f32 * self.sy;
        let y = -p.x as f32 * self.sy + p.y as f32 * self.cy;
        let z = p.z as f32 * self.cp - y * self.sp;
        let depth = p.z as f32 * self.sp + y * self.cp;
        (
            self.center + Vec2::new(x, -z) * self.scale * (90.0 / (90.0 + depth).max(1.0)),
            depth,
        )
    }
}

/// Draw a top-left-anchored label with font size and color.
/// Return occupied bounds so the scene can mark its heading.
pub fn text(
    painter: &egui::Painter,
    pos: Pos2,
    text: &str,
    size: f32,
    color: Color32,
) -> egui::Rect {
    painter.text(
        pos,
        egui::Align2::LEFT_TOP,
        text,
        egui::FontId::proportional(size),
        color,
    )
}
/// Create/cache a soft circular point sprite in the egui context.
/// Mesh vertices set each point's color/opacity; no separate textures are needed.
pub fn dot_texture(ctx: &egui::Context, side: usize) -> egui::TextureHandle {
    let id = egui::Id::new(("soft-dot", side));
    if let Some(texture) = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let texture = ctx.load_texture(
        "soft-dot",
        egui::ColorImage::new([side, side], dot_pixels(side)),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// Identical soft sprite for egui and the custom GPU cloud pass.
pub(crate) fn dot_pixels(side: usize) -> Vec<Color32> {
    let mut pixels = Vec::with_capacity(side * side);
    let center = (side - 1) as f32 * 0.5;
    for y in 0..side {
        for x in 0..side {
            let r2 =
                ((x as f32 - center) / center).powi(2) + ((y as f32 - center) / center).powi(2);
            let alpha = ((1.0 - r2).clamp(0.0, 1.0).sqrt() * 255.0) as u8;
            pixels.push(Color32::from_rgba_unmultiplied(255, 255, 255, alpha));
        }
    }
    pixels
}

/// Return WASD rotation/log-zoom increments for real frame duration.
/// Keyboard focus, shortcut modifiers and repeated egui passes do not move the camera.
pub fn camera_keys(ui: &egui::Ui, response: &egui::Response) -> (f32, f32) {
    if ui.ctx().current_pass_index() != 0
        || (ui.ctx().egui_wants_keyboard_input() && !response.has_focus())
    {
        return (0.0, 0.0);
    }
    ui.input(|i| {
        if !i.focused || i.modifiers.ctrl || i.modifiers.alt || i.modifiers.command {
            return (0.0, 0.0);
        }
        let axis = |positive, negative| {
            i.key_down(positive) as i32 as f32 - i.key_down(negative) as i32 as f32
        };
        let dt = i.unstable_dt.min(0.1);
        (
            1.2 * dt * axis(egui::Key::D, egui::Key::A),
            0.9 * dt * axis(egui::Key::W, egui::Key::S),
        )
    })
}

/// Handle orbital rotation and mouse/WASD zoom, excluding camera-button bounds.
pub fn orbit_input(
    ui: &egui::Ui,
    response: &egui::Response,
    toolbar: egui::Rect,
    yaw: &mut f32,
    pitch: &mut f32,
    zoom: &mut f32,
    limits: RangeInclusive<f32>,
) {
    let (turn, approach) = camera_keys(ui, response);
    *yaw += turn;
    *zoom = (*zoom * approach.exp()).clamp(*limits.start(), *limits.end());
    let overlay = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| crate::workspace::overlay_contains(ui.ctx(), p));
    if ui.ctx().current_pass_index() != 0
        || overlay
        || ui.input(|i| i.pointer.hover_pos().is_some_and(|p| toolbar.contains(p)))
    {
        return;
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        let delta = ui.input(|i| i.pointer.delta());
        *yaw += delta.x * 0.007;
        *pitch = (*pitch + delta.y * 0.007)
            .clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
    }
    if response.hovered() {
        let delta = ui.input(|i| i.smooth_scroll_delta.y);
        *zoom = (*zoom * (delta * 0.0015).exp()).clamp(*limits.start(), *limits.end());
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;
    #[test]
    fn lateral_focus_preserves_depth_and_projected_size_throughout_transition() {
        for extent in [1e-15, 1.0, 1e4] {
            for (yaw, pitch) in [(0.0, 0.0), (1.1, -0.7), (-2.0, 1.0)] {
                let mut view = View {
                    origin: DVec3::ZERO,
                    center: Pos2::new(300.0, 200.0),
                    scale: 50.0,
                    yaw,
                    pitch,
                    extent,
                };
                let target = extent * DVec3::new(1.2, -0.7, 0.3);
                let right = DVec3::new(f64::from(yaw).cos(), f64::from(yaw).sin(), 0.0);
                let edge = target + right * extent * 0.1;
                let depth = view.project(target).1;
                let size = view.project(target).0.distance(view.project(edge).0);
                for fraction in [0.1, 0.5, 1.0] {
                    view.pan_to(target * fraction);
                    assert!((view.project(target).1 - depth).abs() < 1e-4);
                    assert!(
                        (view.project(target).0.distance(view.project(edge).0) - size).abs() < 1e-3
                    );
                    assert!(
                        Projection::new(&view)
                            .project(target)
                            .0
                            .distance(view.project(target).0)
                            < 1e-3
                    );
                }
                assert!(view.project(target).0.distance(view.center) < 1e-3);
                assert_eq!(view.scale, 50.0);
                assert_eq!(view.extent, extent);
            }
        }
    }
    #[test]
    fn focused_camera_projects_target_to_center_at_any_angle_and_scale() {
        for unit in [1e-15, 1.0, 1e4] {
            let focus = unit * DVec3::new(1.2, -0.7, 0.3);
            for (yaw, pitch) in [(0.0, 0.0), (1.1, -0.7), (-2.0, 1.0)] {
                let v = View {
                    origin: focus,
                    center: Pos2::new(300.0, 200.0),
                    scale: 50.0,
                    yaw,
                    pitch,
                    extent: unit,
                };
                assert_eq!(v.project(focus).0, v.center);
                let cached = Projection::new(&v);
                assert_eq!(cached.project(focus).0, v.center);
                let p = focus + unit * DVec3::X;
                assert!(cached.project(p).0.distance(v.project(p).0) < 0.001);
                assert!((v.eye() - focus).length() > 5.0 * unit);
            }
        }
    }
    #[test]
    fn cached_projection_matches_reference_at_all_physical_scales() {
        for extent in [1e-15, 1e-10, 1.0, 100.0] {
            for (yaw, pitch) in [(0.0, 0.0), (0.7, -0.6), (1.4, 1.1)] {
                let view = View {
                    origin: Default::default(),
                    center: Pos2::new(500.0, 400.0),
                    scale: 50.0,
                    yaw,
                    pitch,
                    extent,
                };
                let cached = Projection::new(&view);
                for i in 0..100 {
                    let t = i as f64 * 0.17;
                    let p = extent * DVec3::new(t.sin(), (t * 1.3).cos(), (t * 0.7).sin());
                    let (a, ad) = view.project(p);
                    let (b, bd) = cached.project(p);
                    assert!(a.distance(b) < 0.001);
                    assert!((ad - bd).abs() < 0.0001);
                }
            }
        }
    }
}

#[cfg(test)]
mod keyboard_tests {
    use super::*;
    #[test]
    fn side_button_drag_does_not_rotate_or_zoom_camera() {
        for button in [
            egui::PointerButton::Primary,
            egui::PointerButton::Extra1,
            egui::PointerButton::Extra2,
        ] {
            let ctx = egui::Context::default();
            let (mut yaw, mut pitch, mut zoom) = (0.0, 0.0, 1.0);
            for frame in 0..5 {
                let pos = Pos2::new(100.0 + frame as f32 * 20.0, 100.0);
                let mut events = vec![egui::Event::PointerMoved(pos)];
                if frame == 1 || frame == 4 {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button,
                        pressed: frame == 1,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let (_, response) = ui.allocate_exact_size(
                            ui.available_size(),
                            egui::Sense::click_and_drag(),
                        );
                        orbit_input(
                            ui,
                            &response,
                            egui::Rect::NOTHING,
                            &mut yaw,
                            &mut pitch,
                            &mut zoom,
                            0.5..=4.0,
                        );
                    },
                );
                out.textures_delta.clear();
            }
            assert_eq!(zoom, 1.0);
            if button == egui::PointerButton::Primary {
                assert!(yaw > 0.0);
            } else {
                assert_eq!((yaw, pitch), (0.0, 0.0));
            }
        }
    }
    /// Feed held keys to egui with specified frame duration and focus.
    fn drive(fps: usize, keys: &[egui::Key], editing: bool, focused: bool) -> (f32, f32) {
        let ctx = egui::Context::default();
        let (mut yaw, mut pitch, mut zoom) = (0.0, 0.0, 1.0);
        let mut text = String::new();
        for frame in 0..=fps {
            let events = if frame == 1 {
                keys.iter()
                    .map(|&key| egui::Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .collect()
            } else {
                vec![]
            };
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(frame as f64 / fps as f64),
                    predicted_dt: 1.0 / fps as f32,
                    events,
                    focused,
                    ..Default::default()
                },
                |ui| {
                    if editing {
                        ui.text_edit_singleline(&mut text).request_focus();
                    }
                    let (_, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    orbit_input(
                        ui,
                        &response,
                        egui::Rect::NOTHING,
                        &mut yaw,
                        &mut pitch,
                        &mut zoom,
                        0.5..=4.0,
                    );
                },
            );
            output.textures_delta.clear();
        }
        (yaw, zoom)
    }
    #[test]
    fn wasd_uses_real_time_and_respects_input_focus() {
        let a = drive(60, &[egui::Key::D, egui::Key::W], false, true);
        let b = drive(120, &[egui::Key::D, egui::Key::W], false, true);
        assert!((a.0 - 1.2).abs() < 0.03);
        assert!((a.0 - b.0).abs() < 0.03 && (a.1 - b.1).abs() < 0.03);
        assert!(a.1 > 2.0);
        let back = drive(60, &[egui::Key::A, egui::Key::S], false, true);
        assert!(back.0 < -1.0);
        assert_eq!(back.1, 0.5);
        assert_eq!(
            drive(60, &[egui::Key::D, egui::Key::W], true, true),
            (0.0, 1.0)
        );
        assert_eq!(
            drive(60, &[egui::Key::D, egui::Key::W], false, false),
            (0.0, 1.0)
        );
        assert_eq!(
            drive(
                60,
                &[egui::Key::D, egui::Key::A, egui::Key::W, egui::Key::S],
                false,
                true
            ),
            (0.0, 1.0)
        );
    }
}
