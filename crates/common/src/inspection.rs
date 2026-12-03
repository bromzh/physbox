//! Selection of translucent 3D objects and a card over the viewport.
//! The scene supplies physical properties; the shared layer knows only geometry and text.

use crate::{
    ui::{CYAN, MUTED, PANEL_FILL},
    viewport::View,
};
use bevy_math::DVec3;
use egui::{self, Color32, Pos2, Rect, Vec2};
pub const SELECTED: Color32 = Color32::from_rgb(20, 200, 255);

/// One inspectable particle with a stable id within the scene composition.
pub struct Target {
    pub id: u64,
    /// Pick nested particles before the parent cloud enclosing them.
    pub priority: u8,
    pub shell: Option<ShellSelection>,
    pub position: DVec3,
    pub radius: f64,
    pub title: String,
    pub fields: Vec<(&'static str, String)>,
    /// Selected-carrier source/target: typed links for threads and highlighting.
    pub endpoints: Option<[u64; 2]>,
    /// Linked objects: model supplies labels; navigation/history are shared across scenes.
    pub links: Vec<(u64, String)>,
    pub note: &'static str,
    /// Parent in Composition and products; `None` denotes a standalone scene object.
    pub parent: Option<(u64, Relation)>,
    /// Already decayed particle retained in the diagram to show product provenance.
    pub decayed: bool,
}

/// How a particle relates to its parent in the composition diagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// Constituent: quark, gluon, sea pair or meson component.
    Constituent,
    /// Decay/interaction product, including virtual carriers.
    Product,
}

/// Selected-shell region in scene coordinates; merged surfaces are highlighted locally.
#[derive(Clone, Copy)]
pub struct ShellSelection {
    pub center: DVec3,
    pub radius: f64,
    pub merged: bool,
}

/// Increase an existing surface's visibility while leaving disabled surfaces hidden.
pub fn highlight_shell(color: Color32, opacity: f32, weight: f32) -> (Color32, f32) {
    if opacity <= 0.0 {
        return (color, opacity);
    }
    let weight = weight.clamp(0.0, 1.0);
    (
        color.lerp_to_gamma(SELECTED, 0.95 * weight),
        opacity + weight * ((3.0 * opacity + 0.20).min(0.95) - opacity).max(0.0),
    )
}

/// One-frame geometry/state for picking and card drawing.
pub struct Scene<'a> {
    pub view: &'a View,
    pub viewport: Rect,
    pub playing: bool,
    pub key: u64,
    pub targets: &'a [Target],
    pub blocked: &'a [Rect],
}

/// Transient selection. Composition changes and target disappearance clear it automatically.
#[derive(Default)]
pub struct Inspection {
    selected: Option<u64>,
    key: Option<u64>,
    history: Vec<u64>,
    cursor: Option<usize>,
    camera: DVec3,
    camera_frame: Option<u64>,
    pressed_target: Option<u64>,
    panel_top: f32,
    menu_rect: Option<Rect>,
    default_target: Option<u64>,
    required_default: bool,
    show_scene_list: bool,
}

/// Screen radius from the cloud's perspective camera; a minimum helps pion picking.
fn projected(target: &Target, view: &View) -> Option<(Pos2, f32, f32)> {
    let (center, depth) = view.project(target.position);
    if depth <= -89.0 {
        return None;
    }
    let radius = (target.radius * 16.0 / view.extent) as f32 * view.scale * 90.0 / (90.0 + depth);
    Some((
        center,
        radius.max(if target.priority > 0 { 3.0 } else { 8.0 }),
        depth,
    ))
}

/// Prefer a compact particle's center over a neighboring cloud's broad periphery.
/// At equal relative distances, prefer the object closer to the camera.
pub fn pick(pointer: Pos2, view: &View, targets: &[Target]) -> Option<u64> {
    targets
        .iter()
        .filter_map(|target| {
            if target.radius <= 0.0 {
                return None;
            } // Parents without individual clouds remain accessible through links.
            let (center, radius, depth) = projected(target, view)?;
            let distance = center.distance(pointer) / radius;
            (distance <= 1.0).then_some((target.id, distance, depth, target.priority))
        })
        .min_by(|a, b| {
            b.3.cmp(&a.3)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| a.2.total_cmp(&b.2))
        })
        .map(|t| t.0)
}

impl Inspection {
    /// Select this target only on first open or scene-object change.
    pub fn set_default_target(&mut self, id: Option<u64>) {
        self.default_target = id;
    }
    /// In hadron experiments, clearing child selection returns to the primary object.
    pub fn require_default(&mut self, id: u64) {
        self.default_target = Some(id);
        self.required_default = true;
        self.show_scene_list = true;
    }
    fn restore_default(&mut self, targets: &[Target]) {
        if self.required_default
            && self.selected.is_none()
            && let Some(id) = self
                .default_target
                .filter(|id| targets.iter().any(|t| t.id == *id))
        {
            self.select(id, targets);
        }
    }
    /// Outside a workspace, the card starts below `controls` on the scene's right.
    pub fn below_controls(&mut self, viewport: Rect, controls: Rect) {
        self.panel_top = controls.bottom() - viewport.top() + 12.0;
    }
    /// Smooth focus uses real time; repeated egui passes do not speed animation.
    pub fn animate_camera(&mut self, targets: &[Target], seconds: f32, frame: u64) -> DVec3 {
        if self.camera_frame != Some(frame) {
            self.camera_frame = Some(frame);
            let target = self.focus(targets);
            self.camera +=
                (target - self.camera) * (1.0 - (-4.0 * f64::from(seconds.clamp(0.0, 0.1))).exp());
        }
        self.camera
    }
    /// Last-frame position for consistent hit-testing before animation advances.
    pub fn camera(&self) -> DVec3 {
        self.camera
    }
    /// Current camera orbit point; a vanished target does not leave stale focus.
    pub fn focus(&self, targets: &[Target]) -> DVec3 {
        targets
            .iter()
            .find(|t| Some(t.id) == self.selected)
            .map_or(DVec3::ZERO, |t| t.position)
    }
    /// Select an existing target and save navigation, truncating forward history.
    pub fn select(&mut self, id: u64, targets: &[Target]) {
        if !targets.iter().any(|t| t.id == id) {
            return;
        }
        self.remember(id);
        self.selected = Some(id);
    }
    /// Record only particle-to-particle transitions, including return to the primary object.
    fn remember(&mut self, id: u64) {
        if self.cursor.and_then(|c| self.history.get(c)).copied() != Some(id) {
            self.history.truncate(self.cursor.map_or(0, |c| c + 1));
            self.history.push(id);
            if self.history.len() > 128 {
                self.history.remove(0);
            }
            self.cursor = Some(self.history.len() - 1);
        }
    }
    /// Find the neighboring surviving target, skipping deleted particles.
    fn neighbor(&self, direction: isize, targets: &[Target]) -> Option<usize> {
        let mut index = self.cursor? as isize + direction;
        while index >= 0 && index < self.history.len() as isize {
            if targets.iter().any(|t| t.id == self.history[index as usize]) {
                return Some(index as usize);
            }
            index += direction;
        }
        None
    }
    /// Navigate back/forward without appending duplicate history.
    pub fn navigate(&mut self, direction: isize, targets: &[Target]) {
        if let Some(index) = self.neighbor(direction, targets) {
            self.cursor = Some(index);
            self.selected = Some(self.history[index]);
        }
    }
    /// Current id for synchronization with existing nucleon selection.
    pub fn selected(&self) -> Option<u64> {
        self.selected
    }
    /// Live endpoints of the current exchange; vanished objects are not highlighted.
    pub fn related(&self, targets: &[Target]) -> [Option<u64>; 2] {
        targets
            .iter()
            .find(|t| Some(t.id) == self.selected)
            .and_then(|t| t.endpoints)
            .map_or([None; 2], |ids| {
                ids.map(|id| targets.iter().any(|t| t.id == id).then_some(id))
            })
    }
    /// Clear shared selection while preserving navigation history among existing particles.
    pub fn clear(&mut self) {
        self.selected = if self.required_default {
            self.default_target
        } else {
            None
        };
        if let Some(id) = self.selected {
            self.remember(id);
        }
        self.pressed_target = None;
    }
    /// Selected visible shell for the shared depth/transparency layer.
    pub fn selected_shell(&self, targets: &[Target]) -> Option<ShellSelection> {
        targets
            .iter()
            .find(|t| Some(t.id) == self.selected)
            .and_then(|t| t.shell)
    }
    /// Exclude card geometry from camera/picking gestures even before it is drawn.
    pub fn panel_rect(&self, viewport: Rect) -> Option<Rect> {
        if let Some(rect) = self.menu_rect {
            return self.selected.map(|_| rect);
        }
        self.selected.map(|_| {
            let top = self
                .panel_top
                .max(12.0)
                .min((viewport.height() - 48.0).max(0.0));
            let size = Vec2::new(
                440.0_f32.min((viewport.width() - 24.0).max(1.0)),
                640.0_f32.min((viewport.height() - top - 30.0).max(1.0)),
            );
            Rect::from_min_size(viewport.right_top() + Vec2::new(-size.x - 12.0, top), size)
        })
    }

    /// Clear stale selection and handle clicks only, not camera drags.
    pub fn input(&mut self, ui: &egui::Ui, response: &egui::Response, scene: &Scene<'_>) {
        self.menu_rect = crate::workspace::active(ui.ctx())
            .then(|| crate::workspace::menu_rect(ui.ctx(), crate::workspace::Menu::Info));
        if self.key != Some(scene.key) {
            self.selected = None;
            self.history.clear();
            self.cursor = None;
            self.camera = DVec3::ZERO;
            self.camera_frame = None;
            self.pressed_target = None;
            if let Some(id) = self.default_target {
                self.select(id, scene.targets);
            }
        } else if !scene.targets.iter().any(|t| Some(t.id) == self.selected) {
            self.selected = None;
        }
        self.restore_default(scene.targets);
        self.key = Some(scene.key);
        if ui.ctx().current_pass_index() != 0 {
            return;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selected = None;
            self.restore_default(scene.targets);
        }
        if ui.input(|i| {
            i.pointer.hover_pos().is_some_and(|p| {
                scene.viewport.contains(p)
                    || self
                        .panel_rect(scene.viewport)
                        .is_some_and(|r| r.contains(p))
            })
        }) {
            if ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Extra1)) {
                self.navigate(-1, scene.targets);
            }
            if ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Extra2)) {
                self.navigate(1, scene.targets);
            }
        }
        let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if crate::workspace::overlay_contains(ui.ctx(), pointer)
            || !scene.viewport.contains(pointer)
            || scene.blocked.iter().any(|r| r.contains(pointer))
            || self
                .panel_rect(scene.viewport)
                .is_some_and(|r| r.contains(pointer))
        {
            return;
        }
        let hit = pick(pointer, scene.view, scene.targets);
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.pressed_target = hit;
        }
        if hit.is_some() && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            let hit = if let Some(id) = self.pressed_target {
                scene.targets.iter().any(|t| t.id == id).then_some(id)
            } else {
                hit
            };
            if let Some(id) = hit {
                self.select(id, scene.targets);
            } else {
                self.selected = None;
            }
        }
        if ui.input(|i| i.pointer.primary_released()) {
            self.pressed_target = None;
        }
        self.restore_default(scene.targets);
    }

    /// Composition tree: solid lines connect constituents to particles;
    /// dashed lines connect products to their originating particle. Decayed particles
    /// retain a dashed frame. Everything is visible as the diagram grows vertically.
    fn particle_map(&mut self, ui: &mut egui::Ui, targets: &[Target]) {
        if !targets.iter().any(|t| Some(t.id) == self.default_target) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MUTED, physbox_common::tr_format!("Composition and products · {}", targets.len()));
            let sample = |ui: &mut egui::Ui, relation| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 10.0), egui::Sense::hover());
                let points = [rect.left_center(), rect.right_center()];
                let stroke = egui::Stroke::new(1.1, MUTED);
                if relation == Relation::Constituent {
                    ui.painter().line_segment(points, stroke);
                } else {
                    ui.painter()
                        .extend(egui::Shape::dashed_line(&points, stroke, 3.0, 2.0));
                }
            };
            sample(ui, Relation::Constituent);
            ui.small(physbox_common::tr!("composition"));
            sample(ui, Relation::Product);
            ui.small(physbox_common::tr!("products")).on_hover_text(
                physbox_common::tr!("A solid line connects constituents; a dashed line connects decay or interaction products. Decayed particles have dashed outlines."),
            );
        });
        let width = ui.available_width().max(120.0);
        let mut map = MapLayout::new(ui, targets, width);
        let roots: Vec<_> = targets
            .iter()
            .enumerate()
            .filter(|(_, t)| Some(t.id) == self.default_target)
            .chain(
                targets
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| Some(t.id) != self.default_target && !map.has_parent(t)),
            )
            .map(|(i, _)| i)
            // Cyclic parent links do not lose particles: render the remainder as separate roots.
            .chain(0..targets.len())
            .collect();
        let mut y = 0.0;
        for index in roots {
            if !map.visited.contains(&targets[index].id) {
                y = map.node(index, 0.0, y) + MAP_GAP;
            }
        }
        let MapLayout { nodes, edges, .. } = map;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(width, (y - MAP_GAP).max(MAP_CHIP)),
            egui::Sense::hover(),
        );
        let offset = rect.min.to_vec2();
        for (a, b, relation) in edges {
            let points = [a + offset, b + offset];
            let stroke = egui::Stroke::new(1.1, MUTED.gamma_multiply(0.8));
            match relation {
                Relation::Constituent => {
                    ui.painter().line_segment(points, stroke);
                }
                Relation::Product => ui
                    .painter()
                    .extend(egui::Shape::dashed_line(&points, stroke, 3.0, 3.0)),
            }
        }
        for node in nodes {
            let t = &targets[node.index];
            let bounds = node.rect.translate(offset);
            let selected = self.selected == Some(t.id);
            let response = ui.interact(
                bounds,
                ui.id().with(("particle-node", t.id)),
                egui::Sense::click(),
            );
            let painter = ui.painter();
            painter.rect_filled(
                bounds,
                5.0,
                if selected {
                    Color32::from_rgb(22, 70, 83)
                } else if t.decayed {
                    Color32::TRANSPARENT
                } else {
                    PANEL_FILL
                },
            );
            let stroke = egui::Stroke::new(
                1.0,
                if selected || response.hovered() {
                    SELECTED
                } else {
                    MUTED
                },
            );
            if t.decayed {
                let r = bounds.shrink(0.5);
                painter.extend(egui::Shape::dashed_line(
                    &[
                        r.left_top(),
                        r.right_top(),
                        r.right_bottom(),
                        r.left_bottom(),
                        r.left_top(),
                    ],
                    stroke,
                    3.0,
                    2.0,
                ));
            } else {
                painter.rect_stroke(bounds, 5.0, stroke, egui::StrokeKind::Inside);
            }
            let color = if selected {
                SELECTED
            } else if t.decayed {
                MUTED
            } else {
                ui.visuals().text_color()
            };
            painter.galley(
                bounds.center() - 0.5 * node.galley.size(),
                node.galley,
                color,
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &t.title)
            });
            if response
                .on_hover_ui(|ui| {
                    ui.strong(&t.title);
                    if t.decayed {
                        ui.colored_label(MUTED, physbox_common::tr!("Decayed"));
                    }
                    for (key, value) in t.fields.iter().take(3) {
                        ui.label(format!("{key}: {value}"));
                    }
                })
                .clicked()
            {
                self.select(t.id, targets);
            }
        }
    }

    /// Persistent paused card: properties, particle role and close button.
    pub fn paint(&mut self, ui: &mut egui::Ui, scene: &Scene<'_>) {
        self.paint_with(ui, scene, |_| {});
    }
    /// Card with shared model summary above it: all read-only Information content.
    /// The summary is visible without a selection; omit it above non-workspace scenes.
    pub fn paint_with(
        &mut self,
        ui: &mut egui::Ui,
        scene: &Scene<'_>,
        summary: impl FnOnce(&mut egui::Ui),
    ) {
        self.restore_default(scene.targets);
        let docked_ui = crate::workspace::active(ui.ctx());
        self.menu_rect =
            docked_ui.then(|| crate::workspace::menu_rect(ui.ctx(), crate::workspace::Menu::Info));
        let Some(target) = scene.targets.iter().find(|t| Some(t.id) == self.selected) else {
            if docked_ui {
                crate::workspace::menu(ui.ctx(), crate::workspace::Menu::Info, |ui| {
                    summary(ui);
                    ui.label(physbox_common::tr!("Select a particle in the scene"));
                });
            }
            return;
        };
        let Some(rect) = self.panel_rect(scene.viewport) else {
            return;
        };
        let (start, depth) = scene.view.project(target.position);
        if depth > -75.0 {
            for id in self.related(scene.targets).into_iter().flatten() {
                if let Some(endpoint) = scene.targets.iter().find(|t| t.id == id) {
                    let (end, depth) = scene.view.project(endpoint.position);
                    if depth > -75.0 {
                        ui.painter_at(scene.viewport).line_segment(
                            [start, end],
                            egui::Stroke::new(
                                0.8,
                                Color32::from_rgba_unmultiplied(92, 211, 225, 110),
                            ),
                        );
                    }
                }
            }
        }
        if docked_ui {
            crate::workspace::menu(ui.ctx(), crate::workspace::Menu::Info, |ui| {
                summary(ui);
                self.card(ui, scene, target, rect, true);
            });
            return;
        }
        let mut overlay = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("particle-inspection")
                .max_rect(rect),
        );
        overlay.set_clip_rect(scene.viewport.union(rect));
        overlay.interact(
            rect,
            overlay.id().with("background"),
            egui::Sense::click_and_drag(),
        );
        egui::Frame::new()
            .fill(PANEL_FILL.gamma_multiply(0.96))
            .corner_radius(7.0)
            .inner_margin(12.0)
            .show(&mut overlay, |ui| {
                ui.set_min_size(rect.size() - Vec2::splat(24.0));
                self.card(ui, scene, target, rect, false);
            });
    }
    /// Card content is identical floating and docked.
    fn card(
        &mut self,
        ui: &mut egui::Ui,
        scene: &Scene<'_>,
        target: &Target,
        rect: Rect,
        docked_ui: bool,
    ) {
        if self.show_scene_list {
            self.particle_map(ui, scene.targets);
            ui.separator();
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                CYAN,
                if scene.playing {
                    physbox_common::tr!("PARTICLE · MOVING")
                } else {
                    physbox_common::tr!("PARTICLE · PAUSED")
                },
            );
            if ui
                .add_enabled(
                    self.neighbor(-1, scene.targets).is_some(),
                    egui::Link::new(
                        egui::RichText::new(physbox_common::tr!("Back"))
                            .color(SELECTED)
                            .underline(),
                    ),
                )
                .clicked()
            {
                self.navigate(-1, scene.targets);
            }
            if ui
                .add_enabled(
                    self.neighbor(1, scene.targets).is_some(),
                    egui::Link::new(
                        egui::RichText::new(physbox_common::tr!("Forward"))
                            .color(SELECTED)
                            .underline(),
                    ),
                )
                .clicked()
            {
                self.navigate(1, scene.targets);
            }
            if ui
                .add_enabled(
                    !(self.required_default && self.selected == self.default_target),
                    egui::Button::new(physbox_common::tr!("Close")).small(),
                )
                .clicked()
            {
                self.clear();
            }
        });
        if ui
            .link(
                egui::RichText::new(&target.title)
                    .size(21.0)
                    .color(SELECTED)
                    .underline(),
            )
            .on_hover_text(physbox_common::tr!("Center the camera on the particle"))
            .clicked()
        {
            self.select(target.id, scene.targets);
        }
        ui.separator();
        // A docked panel scrolls as a whole; internal scrolling is only for scene-overlay cards.
        if docked_ui {
            self.details(ui, scene, target);
        } else {
            egui::ScrollArea::vertical()
                .id_salt("particle-details")
                .max_height((rect.bottom() - 12.0 - ui.cursor().top()).max(60.0))
                .show(ui, |ui| self.details(ui, scene, target));
        }
    }
    /// Selected-particle properties, links and hints.
    fn details(&mut self, ui: &mut egui::Ui, scene: &Scene<'_>, target: &Target) {
        for (label, value) in &target.fields {
            if let Some(tex) = crate::latex::formula(value)
                && (tex.len() > 18
                    || tex.contains(r"\to")
                    || *label == physbox_common::tr!("Color state"))
            {
                ui.colored_label(MUTED, *label);
                crate::latex::label(ui, &tex, value, 22.0, ui.visuals().text_color());
                ui.add_space(4.0);
            } else {
                let label_width = 140.0_f32.min(ui.available_width() * 0.42);
                ui.horizontal_top(|ui| {
                    ui.add_sized(
                        [label_width, 0.0],
                        egui::Label::new(egui::RichText::new(*label).color(MUTED)).wrap(),
                    );
                    crate::latex::value(ui, value);
                });
            }
        }
        ui.add_space(8.0);
        let show_links = !(self.show_scene_list && Some(target.id) == self.default_target);
        for (id, label) in target.links.iter().filter(|_| show_links) {
            if ui
                .add_enabled(
                    scene.targets.iter().any(|t| t.id == *id),
                    egui::Link::new(egui::RichText::new(label).color(SELECTED).underline()),
                )
                .clicked()
            {
                self.select(*id, scene.targets);
            }
        }
        crate::ui::small(ui, target.note);
        ui.add_space(6.0);
        crate::ui::small(
            ui,
            if self.required_default {
                physbox_common::tr!("Click another object · Empty space / Esc: primary hadron")
            } else {
                physbox_common::tr!("Click another object · Empty space / Esc: close")
            },
        );
    }
}

const MAP_CHIP: f32 = 22.0;
const MAP_GAP: f32 = 6.0;
const MAP_INDENT: f32 = 18.0;

/// Composition graph node in local coordinates before panel space is allocated.
struct MapNode {
    index: usize,
    rect: Rect,
    galley: std::sync::Arc<egui::Galley>,
}

/// Composition and products tree layout: compute geometry before drawing.
struct MapLayout<'a> {
    ui: &'a egui::Ui,
    targets: &'a [Target],
    children: std::collections::HashMap<u64, Vec<(usize, Relation)>>,
    visited: std::collections::HashSet<u64>,
    nodes: Vec<MapNode>,
    edges: Vec<(Pos2, Pos2, Relation)>,
    width: f32,
}

impl<'a> MapLayout<'a> {
    fn new(ui: &'a egui::Ui, targets: &'a [Target], width: f32) -> Self {
        let mut children: std::collections::HashMap<u64, Vec<(usize, Relation)>> =
            Default::default();
        for (index, t) in targets.iter().enumerate() {
            if let Some((parent, relation)) = t.parent
                && parent != t.id
                && targets.iter().any(|p| p.id == parent)
            {
                children.entry(parent).or_default().push((index, relation));
            }
        }
        Self {
            ui,
            targets,
            children,
            visited: Default::default(),
            nodes: Vec::new(),
            edges: Vec::new(),
            width,
        }
    }

    /// Render particles below their same-scene parent rather than as separate roots.
    fn has_parent(&self, t: &Target) -> bool {
        t.parent
            .is_some_and(|(p, _)| p != t.id && self.targets.iter().any(|o| o.id == p))
    }

    /// Short labels retain distinguishing suffixes; tooltips show full names.
    fn chip(&mut self, index: usize, x: f32, y: f32) -> Rect {
        let title = &self.targets[index].title;
        let label = if let Some((prefix, suffix)) = title.rsplit_once(" · ") {
            format!(
                "{} · {suffix}",
                prefix.split_whitespace().last().unwrap_or(prefix)
            )
        } else if title.chars().count() > 16 {
            let words: Vec<_> = title.split_whitespace().collect();
            words[words.len().saturating_sub(2)..].join(" ")
        } else {
            title.clone()
        };
        let max = (self.width - x).clamp(36.0, 130.0);
        let mut job = egui::text::LayoutJob::simple(
            label,
            egui::FontId::proportional(11.0),
            Color32::PLACEHOLDER,
            max - 10.0,
        );
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = self.ui.fonts_mut(|f| f.layout_job(job));
        let rect = Rect::from_min_size(
            Pos2::new(x, y),
            Vec2::new((galley.size().x + 12.0).clamp(36.0, max), MAP_CHIP),
        );
        self.nodes.push(MapNode {
            index,
            rect,
            galley,
        });
        rect
    }

    /// Lay out a particle and its subtree; return the bottom boundary.
    fn node(&mut self, index: usize, x: f32, y: f32) -> f32 {
        let id = self.targets[index].id;
        self.visited.insert(id);
        let chip = self.chip(index, x, y);
        let trunk = chip.left() + 9.0;
        let inner = (x + MAP_INDENT).min(self.width - 60.0).max(x);
        let kids: Vec<_> = self
            .children
            .get(&id)
            .into_iter()
            .flatten()
            .copied()
            .filter(|(i, _)| !self.visited.contains(&self.targets[*i].id))
            .collect();
        let leaf = |i: usize| !self.children.contains_key(&self.targets[i].id);
        let (leaves, nested): (Vec<_>, Vec<_>) = kids
            .iter()
            .filter(|(_, r)| *r == Relation::Constituent)
            .map(|(i, _)| *i)
            .partition(|i| leaf(*i));
        let products: Vec<_> = kids
            .iter()
            .filter(|(_, r)| *r == Relation::Product)
            .map(|(i, _)| *i)
            .collect();
        let mut y = chip.bottom() + MAP_GAP;
        let mut solid_end = chip.bottom();
        // Simple constituents form chains in wrapping rows.
        let mut previous: Option<Rect> = None;
        for i in leaves {
            self.visited.insert(self.targets[i].id);
            let mut rect = self.chip(i, inner, y);
            if let Some(p) = previous {
                if p.right() + MAP_GAP + rect.width() <= self.width {
                    rect = rect.translate(Vec2::new(p.right() + MAP_GAP - inner, 0.0));
                } else {
                    y += MAP_CHIP + MAP_GAP;
                    rect = rect.translate(Vec2::new(0.0, MAP_CHIP + MAP_GAP));
                }
            }
            self.nodes.last_mut().unwrap().rect = rect;
            match previous {
                Some(p) if (p.center().y - rect.center().y).abs() < 0.5 => {
                    self.edges
                        .push((p.right_center(), rect.left_center(), Relation::Constituent));
                }
                _ => {
                    let mid = rect.center().y;
                    self.edges.push((
                        Pos2::new(trunk, mid),
                        rect.left_center(),
                        Relation::Constituent,
                    ));
                    solid_end = mid;
                }
            }
            previous = Some(rect);
        }
        if previous.is_some() {
            y += MAP_CHIP + MAP_GAP;
        }
        for i in nested {
            let mid = y + 0.5 * MAP_CHIP;
            self.edges.push((
                Pos2::new(trunk, mid),
                Pos2::new(inner, mid),
                Relation::Constituent,
            ));
            solid_end = mid;
            y = self.node(i, inner, y) + MAP_GAP;
        }
        if solid_end > chip.bottom() {
            self.edges.push((
                Pos2::new(trunk, chip.bottom()),
                Pos2::new(trunk, solid_end),
                Relation::Constituent,
            ));
        }
        let mut dashed_end = solid_end;
        for i in products {
            if self.visited.contains(&self.targets[i].id) {
                continue;
            }
            let mid = y + 0.5 * MAP_CHIP;
            self.edges.push((
                Pos2::new(trunk, mid),
                Pos2::new(inner, mid),
                Relation::Product,
            ));
            dashed_end = mid;
            y = self.node(i, inner, y) + MAP_GAP;
        }
        if dashed_end > solid_end {
            self.edges.push((
                Pos2::new(trunk, solid_end),
                Pos2::new(trunk, dashed_end),
                Relation::Product,
            ));
        }
        y - MAP_GAP
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn carrier_threads_follow_live_endpoints_and_clear_with_selection() {
        let ctx = egui::Context::default();
        let v = view();
        let mut carrier = target(7, DVec3::ZERO, 0.1);
        carrier.endpoints = Some([1, 2]);
        let mut targets = [carrier, target(1, DVec3::X, 0.2), target(2, DVec3::Y, 0.2)];
        let mut state = Inspection::default();
        state.select(7, &targets);
        let render = |state: &mut Inspection, targets: &[Target]| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                state.paint(
                    ui,
                    &Scene {
                        view: &v,
                        viewport: ui.max_rect(),
                        playing: false,
                        key: 0,
                        targets,
                        blocked: &[],
                    },
                )
            });
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::LineSegment { points, stroke } if stroke.width == 0.8 => {
                        Some(points)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(state.related(&targets), [Some(1), Some(2)]);
        let before = render(&mut state, &targets);
        assert_eq!(before.len(), 2);
        targets[1].position = DVec3::X * 1.5;
        let moved = render(&mut state, &targets);
        assert!(
            moved
                .iter()
                .any(|line| line[1] == v.project(targets[1].position).0)
        );
        assert_ne!(before, moved);
        assert_eq!(state.related(&targets[..2]), [Some(1), None]);
        state.clear();
        assert_eq!(state.related(&targets), [None; 2]);
        assert!(render(&mut state, &targets).is_empty());
    }
    #[test]
    fn gluon_card_fits_desktop_and_remains_scrollable_on_small_screens() {
        for size in [Vec2::new(900.0, 800.0), Vec2::new(430.0, 360.0)] {
            let ctx = egui::Context::default();
            crate::ui::style(&ctx);
            let mut gluon = target(7, DVec3::ZERO, 0.1);
            let tex = r"\frac{r\bar r+g\bar g-2b\bar b}{\sqrt{6}}";
            gluon.title = "Gluon #1".into();
            gluon.fields = vec![
                ("Class", "Active carrier".into()),
                ("Charge", "0".into()),
                ("Spin", "1 ℏ".into()),
                ("Color state", tex.into()),
                ("SU(3) basis", r"\mathrm{g}_8".into()),
                ("Process", "Direct exchange".into()),
                ("Color change", "None · diagonal component".into()),
                ("Color factor", r"T^8_{rr}T^8_{bb}=-0.166667".into()),
                (
                    "Diagonal sum",
                    r"\sum_{a=3,8}T^a_{cc}T^a_{dd}=-0.166667".into(),
                ),
            ];
            gluon.links = vec![
                (1, "Parent: proton".into()),
                (2, "Source: quark u #1".into()),
                (3, "Target: quark d #3".into()),
            ];
            gluon.note = "Current virtual carrier in the effective model. The formula specifies the color state; RGB is only a label. Source and target are the exchange quarks; selection clears after absorption.";
            let targets = [
                gluon,
                target(1, DVec3::X, 0.1),
                target(2, DVec3::Y, 0.1),
                target(3, DVec3::Z, 0.1),
            ];
            let mut state = Inspection::default();
            state.select(7, &targets);
            let viewport = Rect::from_min_size(Pos2::ZERO, size);
            let controls = Rect::from_min_size(
                viewport.right_top() + Vec2::new(-280.0, 17.0),
                Vec2::new(260.0, 34.0),
            );
            state.below_controls(viewport, controls);
            let panel = state.panel_rect(viewport).unwrap();
            assert_eq!(panel.right(), viewport.right() - 12.0);
            assert_eq!(panel.top(), controls.bottom() + 12.0);
            assert!(!panel.intersects(controls));
            let mut frame = |scroll| {
                let viewport = Rect::from_min_size(Pos2::ZERO, size);
                let panel = state.panel_rect(viewport).unwrap();
                assert!(viewport.contains_rect(panel));
                let events = if scroll {
                    vec![
                        egui::Event::PointerMoved(panel.center()),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            phase: egui::TouchPhase::Move,
                            delta: Vec2::new(0.0, -2000.0),
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                } else {
                    vec![]
                };
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        state.paint(
                            ui,
                            &Scene {
                                view: &view(),
                                viewport,
                                playing: false,
                                key: 1,
                                targets: &targets,
                                blocked: &[],
                            },
                        );
                    },
                );
                out.textures_delta.clear();
                out
            };
            frame(false);
            let out = frame(false);
            let footer_visible = |out: &egui::FullOutput| {
                out.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().starts_with("Click another object") && s.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size()))))
            };
            if size.y > 600.0 {
                assert!(
                    footer_visible(&out),
                    "desktop card should show its whole contents"
                );
                let texture = crate::latex::texture(&ctx, tex, 22.0).unwrap();
                assert!(out.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.brush.as_ref().is_some_and(|b| b.fill_texture_id==texture.id) && r.rect.height()>25.0)));
            } else {
                assert!(!footer_visible(&out));
                frame(true);
                let mut last = out;
                for _ in 0..30 {
                    last = frame(false);
                }
                assert!(
                    footer_visible(&last),
                    "scroll must reveal the footer on a small viewport"
                );
            }
        }
    }
    #[test]
    fn camera_animation_is_smooth_frame_independent_and_tracks_target() {
        let targets = [target(1, DVec3::X, 0.2)];
        let mut a = Inspection::default();
        a.select(1, &targets);
        let first = a.animate_camera(&targets, 1.0 / 60.0, 0);
        assert!(first.x > 0.0 && first.x < 1.0);
        assert_eq!(a.animate_camera(&targets, 1.0 / 60.0, 0), first);
        for i in 1..60 {
            a.animate_camera(&targets, 1.0 / 60.0, i);
        }
        let mut b = Inspection::default();
        b.select(1, &targets);
        for i in 0..120 {
            b.animate_camera(&targets, 1.0 / 120.0, i);
        }
        assert!(a.camera().distance(b.camera()) < 1e-6);
        let moved = [target(1, 2.0 * DVec3::X, 0.2)];
        let next = a.animate_camera(&moved, 1.0 / 60.0, 61);
        assert!(next.x > 1.0 && next.x < 2.0);
    }

    #[test]
    fn moving_target_keeps_identity_between_press_and_release() {
        let ctx = egui::Context::default();
        let v = view();
        let mut state = Inspection::default();
        let mut frame = |pressed: Option<bool>, position: DVec3| {
            let targets = [target(1, position, 0.2)];
            let events = pressed.map_or_else(Vec::new, |pressed| {
                vec![
                    egui::Event::PointerMoved(v.center),
                    egui::Event::PointerButton {
                        pos: v.center,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            });
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    state.input(
                        ui,
                        &response,
                        &Scene {
                            view: &v,
                            viewport: rect,
                            playing: true,
                            key: 1,
                            targets: &targets,
                            blocked: &[],
                        },
                    );
                },
            );
            out.textures_delta.clear();
            state.selected()
        };
        frame(None, DVec3::ZERO);
        frame(Some(true), DVec3::ZERO);
        assert_eq!(frame(Some(false), DVec3::X), Some(1));
    }
    #[test]
    fn clicking_parent_in_card_changes_selection_focus_and_history() {
        let ctx = egui::Context::default();
        let v = view();
        let mut child = target(2, DVec3::X, 0.2);
        child.links.push((1, "Parent: pion".into()));
        let targets = [target(1, DVec3::Y, 0.5), child];
        let mut state = Inspection {
            key: Some(1),
            ..Default::default()
        };
        state.select(2, &targets);
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    let scene = Scene {
                        view: &v,
                        viewport: rect,
                        playing: false,
                        key: 1,
                        targets: &targets,
                        blocked: &[],
                    };
                    state.input(ui, &response, &scene);
                    state.paint(ui, &scene);
                },
            );
            out.textures_delta.clear();
            (out, state.selected(), state.focus(&targets))
        };
        let (out, _, _) = frame(vec![]);
        assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Parent: pion" && t.galley.job.sections.iter().any(|section|section.format.color==SELECTED && section.format.underline.width>0.0))));
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Parent: pion" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let (_, id, focus) = frame(vec![]);
        assert_eq!(id, Some(1));
        assert_eq!(focus, DVec3::Y);
        state.navigate(-1, &targets);
        assert_eq!(state.selected(), Some(2));
    }
    #[test]
    fn history_branches_skips_missing_and_handles_side_mouse_buttons() {
        let targets = [
            target(1, DVec3::ZERO, 0.2),
            target(2, DVec3::X, 0.2),
            target(3, DVec3::Y, 0.2),
        ];
        let mut state = Inspection {
            key: Some(1),
            ..Default::default()
        };
        for id in [1, 2, 3] {
            state.select(id, &targets);
        }
        state.navigate(-1, &targets);
        assert_eq!(state.selected(), Some(2));
        assert_eq!(state.focus(&targets), DVec3::X);
        state.navigate(-1, &targets);
        state.select(3, &targets);
        assert_eq!(state.history, vec![1, 3]);
        let ctx = egui::Context::default();
        let v = view();
        for pressed in [true, false] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::PointerMoved(v.center),
                        egui::Event::PointerButton {
                            pos: v.center,
                            button: egui::PointerButton::Extra1,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    state.input(
                        ui,
                        &response,
                        &Scene {
                            view: &v,
                            viewport: rect,
                            playing: false,
                            key: 1,
                            targets: &targets,
                            blocked: &[],
                        },
                    );
                },
            );
            out.textures_delta.clear();
        }
        assert_eq!(state.selected(), Some(1));
        state.navigate(1, &targets);
        assert_eq!(state.selected(), Some(3));
        state.navigate(-1, &targets[1..]);
        assert_eq!(state.selected(), Some(3));
    }
    #[test]
    fn selection_has_no_circle_with_or_without_a_shell() {
        let ctx = egui::Context::default();
        let v = view();
        let mut state = Inspection {
            selected: Some(1),
            key: Some(1),
            ..Default::default()
        };
        let mut item = target(1, DVec3::ZERO, 0.2);
        let mut draw = |shell| {
            item.shell = shell;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                    ..Default::default()
                },
                |ui| {
                    let scene = Scene {
                        view: &v,
                        viewport: ui.max_rect(),
                        playing: false,
                        key: 1,
                        targets: std::slice::from_ref(&item),
                        blocked: &[],
                    };
                    state.paint(ui, &scene);
                },
            );
            out.textures_delta.clear();
            out.shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::Circle(_)))
                .count()
        };
        assert_eq!(draw(None), 0);
        assert_eq!(
            draw(Some(ShellSelection {
                center: DVec3::ZERO,
                radius: 0.2,
                merged: false
            })),
            0
        );
    }
    #[test]
    fn nested_target_wins_over_surrounding_nucleon() {
        let v = view();
        let mut quark = target(1 << 62, DVec3::X * 0.15, 0.12);
        quark.priority = 1;
        let list = [target(0, DVec3::ZERO, 1.0), quark];
        assert_eq!(pick(v.project(DVec3::X * 0.20).0, &v, &list), Some(1 << 62));
    }
    fn target(id: u64, position: DVec3, radius: f64) -> Target {
        Target {
            id,
            priority: 0,
            endpoints: None,
            links: vec![],
            shell: None,
            position,
            radius,
            title: "Object".into(),
            fields: vec![],
            note: "",
            parent: None,
            decayed: false,
        }
    }
    fn view() -> View {
        View {
            origin: Default::default(),
            center: egui::pos2(400.0, 300.0),
            scale: 40.0,
            yaw: 0.0,
            pitch: 0.0,
            extent: 2.0,
        }
    }

    /// Real egui input checks cards, pause restrictions and their lifecycle.
    #[test]
    fn paused_click_opens_card_and_resume_scene_change_or_removal_clears_it() {
        let ctx = egui::Context::default();
        let mut state = Inspection::default();
        let targets = [target(7, DVec3::ZERO, 0.2)];
        let v = view();
        let mut frame = |events, playing, key, targets: &[Target]| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    let scene = Scene {
                        view: &v,
                        viewport: rect,
                        playing,
                        key,
                        targets,
                        blocked: &[],
                    };
                    state.input(ui, &response, &scene);
                    state.paint(ui, &scene);
                },
            );
            output.textures_delta.clear();
            (output, state.selected())
        };
        let events = |pos, pressed| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        frame(vec![], true, 1, &targets);
        frame(events(v.center, true), true, 1, &targets);
        assert_eq!(frame(events(v.center, false), true, 1, &targets).1, Some(7));
        frame(events(v.center, true), false, 1, &targets);
        let (out, selected) = frame(events(v.center, false), false, 1, &targets);
        assert_eq!(selected, Some(7));
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text() == "Object"))
        );
        assert_eq!(frame(vec![], true, 1, &targets).1, Some(7));
        frame(events(v.center, true), false, 1, &targets);
        frame(events(v.center, false), false, 1, &targets);
        assert_eq!(frame(vec![], false, 2, &targets).1, None);
        frame(events(v.center, true), false, 2, &targets);
        frame(events(v.center, false), false, 2, &targets);
        assert_eq!(frame(vec![], false, 2, &[]).1, None);
    }
    #[test]
    fn picking_uses_projection_small_targets_depth_and_empty_space() {
        let v = view();
        let targets = [
            target(1, DVec3::ZERO, 0.4),
            target(2, DVec3::X * 0.15, 0.04),
        ];
        assert_eq!(
            pick(v.project(targets[1].position).0, &v, &targets),
            Some(2)
        );
        assert_eq!(pick(egui::pos2(20.0, 20.0), &v, &targets), None);
        let overlap = [
            target(1, DVec3::Y * 0.3, 0.4),
            target(2, -DVec3::Y * 0.3, 0.4),
        ];
        assert_eq!(pick(v.center, &v, &overlap), Some(2));
        let mut rotated = v;
        rotated.yaw = 0.8;
        rotated.pitch = -0.6;
        assert_eq!(
            pick(rotated.project(targets[1].position).0, &rotated, &targets),
            Some(2)
        );
    }

    #[test]
    fn overlay_clicks_and_drag_do_not_pick_particles_and_close_button_works() {
        let ctx = egui::Context::default();
        let mut state = Inspection::default();
        let v = view();
        let targets = [target(1, DVec3::ZERO, 0.3)];
        let mut frame = |events, blocked: &[Rect]| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    let scene = Scene {
                        view: &v,
                        viewport: rect,
                        playing: false,
                        key: 1,
                        targets: &targets,
                        blocked,
                    };
                    state.input(ui, &response, &scene);
                    state.paint(ui, &scene);
                },
            );
            output.textures_delta.clear();
            (output, state.selected())
        };
        let click = |pos, pressed| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        frame(vec![], &[]);
        let blocked = [Rect::from_center_size(v.center, Vec2::splat(80.0))];
        frame(click(v.center, true), &blocked);
        assert_eq!(frame(click(v.center, false), &blocked).1, None);
        frame(click(v.center, true), &[]);
        frame(
            vec![egui::Event::PointerMoved(v.center + Vec2::X * 30.0)],
            &[],
        );
        assert_eq!(frame(click(v.center + Vec2::X * 30.0, false), &[]).1, None);
        frame(click(v.center, true), &[]);
        let (output, selected) = frame(click(v.center, false), &[]);
        assert_eq!(selected, Some(1));
        let close = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Close" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        frame(click(close, true), &[]);
        assert_eq!(frame(click(close, false), &[]).1, None);
    }
    /// A proton with quarks, a product pion with quarks, a decayed particle with a product
    /// and a separate beam form a typical decay scene.
    fn decay_scene() -> Vec<Target> {
        let item = |id: u64, title: &str, parent: Option<(u64, Relation)>| {
            let mut t = target(id, DVec3::ZERO, 0.1);
            t.title = title.into();
            t.parent = parent;
            t
        };
        let c = Relation::Constituent;
        let p = Relation::Product;
        let mut list = vec![
            item(2, "u1", Some((1, c))),
            item(3, "d1", Some((1, c))),
            item(4, "pion", Some((1, p))),
            item(5, "pion-q", Some((4, c))),
            item(6, "muon", Some((1, p))),
            item(7, "electron", Some((6, p))),
            item(8, "beam", None),
            item(1, "proton", None),
        ];
        list[4].decayed = true;
        list.extend((0..12).map(|i| item(100 + i, &format!("extra{i}"), Some((1, p)))));
        list
    }

    #[test]
    fn particle_map_links_constituents_to_their_own_parent_and_products_by_dashes() {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let targets = decay_scene();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 900.0))),
                ..Default::default()
            },
            |ui| {
                let mut map = MapLayout::new(ui, &targets, 300.0);
                let mut y = map.node(7, 0.0, 0.0) + MAP_GAP;
                y = map.node(6, 0.0, y);
                assert!(y > 0.0);
                let rect = |id: u64| {
                    map.nodes
                        .iter()
                        .find(|n| targets[n.index].id == id)
                        .map(|n| n.rect)
                        .unwrap()
                };
                // Every particle appears exactly once in the diagram.
                assert_eq!(map.nodes.len(), targets.len());
                let into = |id: u64| {
                    let r = rect(id);
                    map.edges
                        .iter()
                        .filter(|(_, b, _)| b.distance(r.left_center()) < 0.5)
                        .map(|(a, _, rel)| (*a, *rel))
                        .collect::<Vec<_>>()
                };
                let trunk = |id: u64| rect(id).left() + 9.0;
                // A pion quark links to the pion, not the proton.
                let quark = into(5);
                assert_eq!(quark.len(), 1);
                assert_eq!(quark[0].1, Relation::Constituent);
                assert!((quark[0].0.x - trunk(4)).abs() < 0.5);
                assert!((quark[0].0.x - trunk(1)).abs() > 5.0);
                // Proton quarks form a solid-line chain from the proton.
                assert!(
                    into(2)[0].1 == Relation::Constituent
                        && (into(2)[0].0.x - trunk(1)).abs() < 0.5
                );
                assert_eq!(into(3)[0], (rect(2).right_center(), Relation::Constituent));
                // Products have dashed links from their originating particle, including decayed ones.
                assert_eq!(into(4)[0].1, Relation::Product);
                assert!((into(4)[0].0.x - trunk(1)).abs() < 0.5);
                assert_eq!(into(7)[0].1, Relation::Product);
                assert!((into(7)[0].0.x - trunk(6)).abs() < 0.5);
                // The beam is a separate root without a proton link.
                assert!(into(8).is_empty());
                assert_eq!(rect(8).left(), 0.0);
            },
        );
        out.textures_delta.clear();
    }

    #[test]
    fn particle_map_shows_everything_without_pages_and_selects_by_click() {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let targets = decay_scene();
        let mut state = Inspection::default();
        state.require_default(1);
        state.select(1, &targets);
        let draw = |state: &mut Inspection, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(310.0, 900.0))),
                    events,
                    ..Default::default()
                },
                |ui| state.particle_map(ui, &targets),
            );
            out.textures_delta.clear();
            out
        };
        let out = draw(&mut state, vec![]);
        let text = |out: &egui::FullOutput, label: &str| {
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + 0.5 * t.galley.size())
                }
                _ => None,
            })
        };
        for t in &targets {
            assert!(text(&out, &t.title).is_some(), "{} is not shown", t.title);
        }
        assert!(text(&out, "›").is_none() && text(&out, "1/2").is_none());
        // A decayed particle has a dashed outline: one fewer solid frame than nodes.
        let frames = out
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.stroke.width > 0.0))
            .count();
        assert_eq!(frames, targets.len() - 1);
        let pos = text(&out, "pion-q").unwrap();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        draw(
            &mut state,
            vec![egui::Event::PointerMoved(pos), press(true)],
        );
        draw(&mut state, vec![press(false)]);
        assert_eq!(state.selected(), Some(5));
        state.clear();
        assert_eq!(state.selected(), Some(1));
    }
    /// Docked Information does not clip a long card with nested scrolling:
    /// a tall panel shows all properties, not only the first 600 pixels.
    #[test]
    fn pinned_card_is_not_clipped_by_an_inner_scroll_area() {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let mut long = target(7, DVec3::ZERO, 0.2);
        long.fields = (0..40)
            .map(|i| ("Property", format!("value {i}")))
            .collect();
        let targets = [long];
        let mut state = Inspection::default();
        state.select(7, &targets);
        let v = view();
        let find = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
            shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == needle => Some((t.pos, s.clip_rect)),
                _ => None,
            })
        };
        let mut shapes = Vec::new();
        for _ in 0..4 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 1800.0))),
                    ..Default::default()
                },
                |ui| {
                    crate::workspace::begin(ui, crate::ui::Tab::Hadron);
                    let rect = ui.available_rect_before_wrap();
                    let scene = Scene {
                        view: &v,
                        viewport: rect,
                        playing: false,
                        key: 0,
                        targets: &targets,
                        blocked: &[],
                    };
                    state.paint(ui, &scene);
                },
            );
            output.textures_delta.clear();
            shapes = output.shapes;
        }
        let (first, _) = find(&shapes, "value 0").expect("first property");
        let (last, clip) = find(&shapes, "value 39").expect("last property");
        assert!(last.y - first.y > 600.0, "{first:?} .. {last:?}");
        assert!(clip.contains(last), "{last:?} clipped by {clip:?}");
    }
}
