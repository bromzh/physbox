//! Buffer of points, sorted transparent faces and labels.

use super::{
    Deformation, Gaussian, POINT_LIMIT, PacketSamples, SampleAnimation, ShellDetail,
    surface::{self, Shells},
};
use crate::{
    latex,
    linear::Motion,
    ui::{section, slider_row},
    viewport::{Projection, View, dot_texture, text},
};
use bevy_math::DVec3;
use egui::{self, Color32, Mesh, Pos2, Rect, Vec2};

const UV: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

/// Point, shell and instantaneous-current-direction preferences.
#[derive(bevy_ecs::prelude::Resource, Clone, Copy, Debug, PartialEq)]
pub struct CloudDisplay {
    pub point_size: f32,
    pub opacity: f32,
    pub shell_opacity: f32,
    pub traces: bool,
}

impl Default for CloudDisplay {
    fn default() -> Self {
        Self {
            point_size: 0.80,
            opacity: 0.58,
            shell_opacity: 0.28,
            traces: true,
        }
    }
}

/// Fixed point, shell and trace preferences across all scene phases.
pub fn cloud_controls(ui: &mut egui::Ui, display: &mut CloudDisplay) {
    cloud_controls_with(ui, display, |_| {});
}
/// CLOUD section shared across tabs; `shells` appends tab-specific shells
/// (pion/nucleus) immediately after the cloud shell, keeping shell settings together.
pub fn cloud_controls_with(
    ui: &mut egui::Ui,
    display: &mut CloudDisplay,
    shells: impl FnOnce(&mut egui::Ui),
) {
    section(ui, physbox_common::tr!("CLOUD"));
    slider_row(
        ui,
        physbox_common::tr!("Size"),
        egui::Slider::new(&mut display.point_size, 0.35..=2.4).max_decimals(2),
    );
    slider_row(
        ui,
        physbox_common::tr!("Opacity"),
        egui::Slider::new(&mut display.opacity, 0.04..=0.95).max_decimals(2),
    );
    slider_row(
        ui,
        physbox_common::tr!("Shell"),
        egui::Slider::new(&mut display.shell_opacity, 0.0..=0.55).max_decimals(2),
    )
    .on_hover_text(physbox_common::tr!(
        "Opacity of the fluctuating surface around the cloud"
    ));
    shells(ui);
    ui.checkbox(&mut display.traces, physbox_common::tr!("Current traces"))
        .on_hover_text(physbox_common::tr!(
            "Dashes along the instantaneous velocity j/ρ. Pause stops cloud motion."
        ));
}

/// One projected sample with transparency-sorting depth.
#[derive(Clone, Copy)]
struct Dot {
    point: Pos2,
    depth: f32,
    radius: f32,
    color: Color32,
}

/// Exact total_cmp depth order in three linear passes for large clouds.
fn sort_by_depth<T: Copy>(dots: &mut Vec<T>, depth: impl Fn(&T) -> f32) {
    if dots.len() < 8192 {
        dots.sort_unstable_by(|a, b| depth(b).total_cmp(&depth(a)));
        return;
    }
    let mut scratch = dots.clone();
    for shift in [0, 11, 22] {
        let mut bins = [0usize; 2048];
        let key = |dot: &T| {
            let bits = depth(dot).to_bits();
            let ascending = bits
                ^ if bits & 0x8000_0000 != 0 {
                    u32::MAX
                } else {
                    0x8000_0000
                };
            ((!ascending >> shift) & 2047) as usize
        };
        for dot in dots.iter() {
            bins[key(dot)] += 1;
        }
        let mut sum = 0;
        for count in &mut bins {
            let next = sum + *count;
            *count = sum;
            sum = next;
        }
        for dot in dots.iter() {
            let bucket = key(dot);
            scratch[bins[bucket]] = *dot;
            bins[bucket] += 1;
        }
        std::mem::swap(dots, &mut scratch);
    }
}

/// Particle label anchored to its cloud center.
pub struct CloudLabel {
    pub position: DVec3,
    pub tex: &'static str,
    pub fallback: &'static str,
    pub color: Color32,
    pub size: f32,
    pub offset: Vec2,
}

/// Prepared camera-independent geometry that can return from a worker thread.
pub struct CloudBatch {
    dots: Vec<Dot>,
    surfaces: Shells,
    labels: Vec<CloudLabel>,
}

/// Collect samples and transparent shells into one mesh.
pub struct CloudLayer<'a> {
    view: &'a View,
    projection: Projection,
    density_stride: usize,
    density_fade: f32,
    transport_clock: f64,
    transport_phase: (f64, f64),
    rect: Rect,
    display: CloudDisplay,
    pub time: f64,
    pub animation: SampleAnimation,
    pub stride: usize,
    /// Composite object's world-space velocity for inertial sample transport.
    pub transport_velocity: DVec3,
    density: Option<f64>,
    detail_density: Option<f64>,
    packets: &'a PacketSamples,
    detail: ShellDetail,
    dots: Vec<Dot>,
    point_scale: f32,
    source_scale: f64,
    surfaces: Shells,
    pub labels: Vec<CloudLabel>,
    origin: DVec3,
    unit: f64,
    opacity: f32,
    shell_selection: Option<crate::inspection::ShellSelection>,
    selected_object: Option<u64>,
    related_objects: [Option<u64>; 2],
    object_root: u64,
    object_current: u64,
    object_prefix: u64,
    object_ancestors: [Option<u64>; 3],
}

impl<'a> CloudLayer<'a> {
    /// Begin a frame using precomputed point samples.
    pub fn new(
        view: &'a View,
        rect: Rect,
        display: CloudDisplay,
        time: f64,
        packets: &'a PacketSamples,
        detail: ShellDetail,
        point_capacity: usize,
    ) -> Self {
        Self {
            view,
            projection: Projection::new(view),
            density_stride: 1,
            density_fade: 1.0,
            transport_clock: f64::NAN,
            transport_phase: (0.0, 1.0),
            rect,
            display,
            time,
            animation: SampleAnimation::new(time),
            stride: 1,
            transport_velocity: DVec3::ZERO,
            density: None,
            detail_density: None,
            packets,
            detail,
            dots: Vec::with_capacity(point_capacity),
            point_scale: 1.0,
            source_scale: 1.0,
            surfaces: Shells::default(),
            labels: Vec::new(),
            origin: DVec3::ZERO,
            unit: 1.0,
            opacity: 1.0,
            shell_selection: None,
            selected_object: None,
            related_objects: [None; 2],
            object_root: u64::MAX,
            object_current: u64::MAX,
            object_prefix: 0,
            object_ancestors: [None; 3],
        }
    }

    /// Pass surface selection without changing clouds or probability samples.
    pub fn set_shell_selection(&mut self, selected: Option<crate::inspection::ShellSelection>) {
        self.shell_selection = selected;
    }
    /// Selection follows ownership, not spatial proximity between clouds.
    pub fn set_selection(&mut self, selected: Option<u64>) {
        self.selected_object = selected;
    }
    /// Gently brighten selected-exchange endpoints without the primary highlight color.
    pub fn set_related(&mut self, related: [Option<u64>; 2]) {
        self.related_objects = related;
    }
    /// Composite frame and ancestors; prefix maps local ids into the nested scene.
    pub fn set_object_context(&mut self, root: u64, ancestors: [Option<u64>; 3], prefix: u64) {
        self.object_root = root;
        self.object_current = root;
        self.object_ancestors = ancestors;
        self.object_prefix = prefix;
    }
    pub fn object_root(&self) -> u64 {
        self.object_root
    }
    /// Whole composite packet, including averaged sea and field flux.
    pub fn body(&mut self) {
        self.object_current = self.object_root;
    }
    /// One resolved packet inside a composite object.
    pub fn part(&mut self, id: u64) {
        self.object_current = self.object_prefix | id;
    }
    fn selected_part(&self) -> bool {
        self.selected_object.is_some_and(|id| {
            id == self.object_current
                || id == self.object_root
                || self.object_ancestors.contains(&Some(id))
        })
    }
    fn related_part(&self) -> bool {
        self.selected_object.is_some()
            && self
                .related_objects
                .into_iter()
                .flatten()
                .any(|id| id == self.object_current || id == self.object_root)
    }
    /// Calibrate point budget while preserving smooth scale-dependent thinning.
    pub fn set_point_scale(&mut self, points: f32) {
        self.point_scale = points.clamp(0.25, 4.0);
    }
    pub fn sample_count(&self, count: usize) -> usize {
        (count as f64 * self.source_scale).ceil() as usize
    }
    pub fn samples<'s, T: super::SampleGroup>(&self, data: &'s [T]) -> super::ScaledSamples<'s, T> {
        super::ScaledSamples::new(data, self.sample_count(data.len()))
    }
    /// Place a local object in the shared scene, preserving camera and sorting.
    pub fn frame(&mut self, origin: DVec3, unit: f64, opacity: f32) {
        self.origin = origin;
        self.unit = unit;
        self.opacity = opacity;
    }
    /// Apply preferences to one nested object and restore the previous style.
    pub fn with_display(
        &mut self,
        configure: impl FnOnce(&mut CloudDisplay),
        draw: impl FnOnce(&mut Self),
    ) {
        let saved = self.display;
        configure(&mut self.display);
        draw(self);
        self.display = saved;
    }
    /// Current local frame for rendering a nested constituent.
    pub fn current_frame(&self) -> (DVec3, f64, f32) {
        (self.origin, self.unit, self.opacity)
    }
    /// Nested 1/2^k samples: additional samples appear without changing old ones.
    /// Inspect at most two candidates per target-density sample.
    pub fn set_density(&mut self, density: f64) {
        self.detail_density = Some(if density.is_finite() {
            density.clamp(0.0, 1.0)
        } else {
            0.0
        });
        let scaled = density * self.point_scale as f64;
        self.source_scale = scaled.clamp(1.0, 4.0);
        let density = if scaled.is_finite() {
            scaled.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.density = Some(density);
        self.stride = density_stride(density);
        self.density_stride = self.stride;
        self.density_fade = if density > 0.0 {
            smooth_weight(density * (2 * self.stride) as f64 - 1.0) as f32
        } else {
            0.0
        };
    }
    pub fn full_detail(&self) -> bool {
        self.detail_density.is_none_or(|d| density_stride(d) == 1)
    }
    fn detail_opacity(&self) -> f32 {
        self.detail_density
            .map_or(1.0, |d| smooth_weight(2.0 * d - 1.0) as f32)
    }

    /// Angle-addition identities move the common time term out of the point loop.
    #[inline]
    fn transport_offset(&mut self, index: usize) -> DVec3 {
        if self.transport_velocity == DVec3::ZERO {
            return DVec3::ZERO;
        }
        if self.transport_clock != self.time {
            self.transport_clock = self.time;
            self.transport_phase = (3.7 * self.time).sin_cos();
        }
        if let Some(&(s, c)) = TRANSPORT_PHASES.get(index) {
            let (ts, tc) = self.transport_phase;
            -self.transport_velocity * (0.025 * (1.0 + ts * c + tc * s))
        } else {
            inertial_offset(self.transport_velocity, self.time, index)
        }
    }

    /// Add one sample and an occasional short trace along velocity j/ρ.
    #[inline]
    pub fn sample(
        &mut self,
        packet: &Gaussian,
        offset: DVec3,
        index: usize,
        color: Color32,
        intensity: f32,
    ) {
        let limit = POINT_LIMIT * POINT_LIMIT;
        let offset_squared = offset.length_squared();
        // Thinning and new-half weight are computed once per object.
        let weight = if self.density.is_none() {
            1.0
        } else if index & (self.density_stride - 1) != 0 {
            0.0
        } else if index & (2 * self.density_stride - 1) == 0 {
            if self.density == Some(0.0) { 0.0 } else { 1.0 }
        } else {
            self.density_fade
        };
        let intensity = intensity * weight;
        if intensity <= 0.0 || self.opacity <= 0.0 || offset_squared >= limit {
            return;
        }
        let transport = self.transport_offset(index);
        // Same radial profile as the surface: apply transport before deformation.
        let offset =
            packet.transported_normal(offset, transport / self.unit.abs().max(f64::MIN_POSITIVE));
        let offset_squared = offset.length_squared();
        let sample = packet.sample(offset);
        let (point, depth) = self
            .projection
            .project(self.origin + self.unit * sample.position);
        if depth < -75.0 || !self.rect.contains(point) {
            return;
        }
        let selected = self.selected_part();
        let related = self.related_part();
        let radius =
            self.display.point_size * 90.0 / (90.0 + depth) * if selected { 1.25 } else { 1.0 };
        let edge = ((limit - offset_squared) / (limit - 9.0)).min(1.0) as f32;
        let emphasis = if self.selected_object.is_none() {
            1.0
        } else if selected {
            1.8
        } else if related {
            1.15
        } else {
            0.18
        };
        let alpha = (intensity * self.opacity * self.display.opacity * edge * emphasis).min(1.0);
        let color = if selected {
            color.lerp_to_gamma(Color32::WHITE, 0.20)
        } else if related {
            color.lerp_to_gamma(Color32::WHITE, 0.08)
        } else {
            color
        };
        let mut head = color.gamma_multiply(alpha);
        if self.display.traces && index.is_multiple_of(48) {
            let (behind, _) = self.projection.project(
                self.origin + self.unit * packet.trace_start(sample, offset_squared.sqrt()),
            );
            let delta = behind - point;
            let length = delta.length();
            if length >= 5.0 * radius {
                let step = delta * (length.min(22.0) / (3.0 * length));
                let tint = color.lerp_to_gamma(Color32::WHITE, 0.40);
                let trace_alpha = (alpha * 1.55).min(1.0);
                head = tint.gamma_multiply(trace_alpha);
                for (lag, fade) in [(1.0, 0.93), (2.0, 0.65), (3.0, 0.37)] {
                    self.dots.push(Dot {
                        point: point + lag * step,
                        depth,
                        radius: 0.65 * radius,
                        color: tint.gamma_multiply(trace_alpha * fade),
                    });
                }
            }
        }
        self.dots.push(Dot {
            point,
            depth,
            radius,
            color: head,
        });
    }

    /// Add one packet with its own shell.
    pub fn packet(
        &mut self,
        center: Motion,
        sigma: f64,
        bank: usize,
        color: Color32,
        intensity: f32,
    ) {
        let packet = Gaussian::new(center, sigma, Deformation::at(self.time, bank as f64 * 1.3));
        self.packet_points(packet, bank, color, intensity);
        self.shell(packet, bank, color, intensity);
    }

    /// Add changing packet samples.
    pub fn packet_points(&mut self, packet: Gaussian, bank: usize, color: Color32, intensity: f32) {
        for (index, sample) in self
            .samples(self.packets.packet(bank))
            .step_by(self.stride.max(1))
        {
            let phase = self.animation.phase(index + 17 * bank);
            self.sample(
                &packet,
                sample.offset(phase),
                index,
                color,
                intensity * phase.opacity,
            );
        }
    }

    /// Add a surface around the visible part of a spatial sample distribution.
    pub fn shell(&mut self, packet: Gaussian, phase: usize, color: Color32, intensity: f32) {
        self.shell_with_opacity(packet, phase, color, self.display.shell_opacity * intensity);
    }

    /// Allow independent opacity for the outer shell.
    pub fn shell_with_opacity(
        &mut self,
        packet: Gaussian,
        phase: usize,
        color: Color32,
        opacity: f32,
    ) {
        if !self.full_detail() {
            return;
        }
        self.envelope(packet, phase, color, opacity * self.detail_opacity());
    }

    /// Whole-object outer shell independent of point density and LOD.
    pub fn envelope(&mut self, packet: Gaussian, phase: usize, color: Color32, opacity: f32) {
        if opacity <= 0.0 {
            return;
        }
        let center = self.origin + self.unit * packet.center.position;
        let selected = self
            .shell_selection
            .is_some_and(|s| center.distance(s.center) < s.radius * 1e-6);
        let (color, opacity) = if selected {
            crate::inspection::highlight_shell(color, opacity, 1.0)
        } else {
            (color, opacity)
        };
        surface::append_shell(
            self.view,
            &packet,
            self.time,
            phase as f64 * 1.3,
            (color, opacity * self.opacity, self.detail),
            (self.origin, self.unit),
            &mut self.surfaces,
        );
    }

    /// Add a shared field surface depth-sorted with points.
    pub fn surface(
        &mut self,
        mesh: &crate::isosurface::Isosurface,
        color: impl Fn(DVec3) -> Color32,
        opacity: f32,
    ) {
        self.surfaces.append_surface(
            self.view,
            mesh,
            color,
            opacity * self.opacity,
            (self.origin, self.unit),
            self.shell_selection,
        );
    }

    /// Add a cloud label in model coordinates.
    pub fn label(
        &mut self,
        position: DVec3,
        tex: &'static str,
        fallback: &'static str,
        color: Color32,
    ) {
        self.labels.push(CloudLabel {
            position: self.origin + self.unit * position,
            tex,
            fallback,
            color: color.gamma_multiply(self.opacity * self.detail_opacity()),
            size: 19.0,
            offset: Vec2::new(15.0, -24.0),
        });
    }

    /// Secondary constituent label: smaller, dimmer and below the object's primary label.
    pub fn detail_label(
        &mut self,
        position: DVec3,
        tex: &'static str,
        fallback: &'static str,
        color: Color32,
    ) {
        self.labels.push(CloudLabel {
            position: self.origin + self.unit * position,
            tex,
            fallback,
            color: color.gamma_multiply(0.38 * self.opacity * self.detail_opacity()),
            size: 11.5,
            offset: Vec2::new(6.0, 7.0),
        });
    }

    /// Finish preparing an object without UI submission or transparency reordering.
    pub fn into_batch(self) -> CloudBatch {
        CloudBatch {
            dots: self.dots,
            surfaces: self.surfaces,
            labels: self.labels,
        }
    }
    /// Merge objects before a single global depth sort.
    pub fn extend(&mut self, mut batch: CloudBatch) {
        self.dots.append(&mut batch.dots);
        self.surfaces.merge(batch.surfaces);
        self.labels.append(&mut batch.labels);
    }

    /// Reserve the combined buffer once to avoid large repeated copies during Vec growth.
    pub fn extend_batches(&mut self, batches: impl IntoIterator<Item = CloudBatch>) {
        let batches: Vec<_> = batches.into_iter().collect();
        let dots: usize = batches.iter().map(|b| b.dots.len()).sum();
        let vertices: usize = batches.iter().map(|b| b.surfaces.vertices.len()).sum();
        let faces: usize = batches.iter().map(|b| b.surfaces.faces.len()).sum();
        self.dots.reserve(dots);
        self.surfaces.vertices.reserve(vertices);
        self.surfaces.faces.reserve(faces);
        for batch in batches {
            self.extend(batch);
        }
    }

    /// Interleave faces/points by depth, then add labels.
    pub fn paint(mut self, painter: &egui::Painter) {
        let _profile = crate::profile::scope("cloud sorting and mesh");
        {
            let _profile = crate::profile::scope("cloud depth sort");
            sort_by_depth(&mut self.dots, |dot| dot.depth);
            sort_by_depth(&mut self.surfaces.faces, |face| face.depth);
        }
        paint_sorted(painter, self.rect, self.dots, self.surfaces);
        let _labels_profile = crate::profile::scope("cloud labels");
        for label in self.labels {
            let point = self.view.project(label.position).0 + label.offset;
            label_formula(
                painter,
                point,
                label.tex,
                label.fallback,
                label.size,
                label.color,
            );
        }
    }
}

/// Submit the ordered stream to GPU or expand it for the headless/reference CPU path.
fn paint_sorted(painter: &egui::Painter, rect: Rect, dots: Vec<Dot>, surfaces: Shells) {
    #[cfg(feature = "gpu")]
    if super::gpu::enabled(painter.ctx()) {
        let _profile = crate::profile::scope("cloud instance assembly");
        let mut primitives = Vec::with_capacity(dots.len() + surfaces.faces.len());
        let triangle = |face: surface::Face| {
            super::gpu::Primitive::triangle(face.indices.map(|i| surfaces.vertices[i as usize]))
        };
        let mut faces = surfaces.faces.into_iter().peekable();
        for dot in dots {
            while faces.peek().is_some_and(|face| face.depth >= dot.depth) {
                primitives.push(triangle(faces.next().unwrap()));
            }
            primitives.push(super::gpu::Primitive::point(
                dot.point, dot.radius, dot.color,
            ));
        }
        primitives.extend(faces.map(triangle));
        super::gpu::paint(painter, rect, primitives, "cloud-layer");
        return;
    }
    let _ = rect;
    let _profile = crate::profile::scope("cloud mesh assembly");
    let texture = dot_texture(painter.ctx(), 16);
    let mut mesh = Mesh::with_texture(texture.id());
    mesh.vertices = surfaces.vertices;
    mesh.vertices.reserve(4 * dots.len());
    mesh.indices
        .reserve(6 * dots.len() + 3 * surfaces.faces.len());
    let mut faces = surfaces.faces.into_iter().peekable();
    for dot in dots {
        while faces.peek().is_some_and(|face| face.depth >= dot.depth) {
            faces.next().unwrap().append(&mut mesh);
        }
        mesh.add_rect_with_uv(
            Rect::from_center_size(dot.point, Vec2::splat(2.0 * dot.radius)),
            UV,
            dot.color,
        );
    }
    for face in faces {
        face.append(&mut mesh);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Render sorted electron samples with the same GPU sprite as hadrons/nuclei.
pub fn paint_points(
    painter: &egui::Painter,
    rect: Rect,
    points: impl IntoIterator<Item = (Pos2, f32, Color32)>,
) {
    #[cfg(feature = "gpu")]
    if super::gpu::enabled(painter.ctx()) {
        let primitives = points
            .into_iter()
            .map(|(p, r, c)| super::gpu::Primitive::point(p, r, c))
            .collect();
        super::gpu::paint(painter, rect, primitives, "electron-orbitals");
        return;
    }
    let _ = rect;
    let texture = dot_texture(painter.ctx(), 16);
    let mut mesh = Mesh::with_texture(texture.id());
    for (p, r, c) in points {
        mesh.add_rect_with_uv(Rect::from_center_size(p, Vec2::splat(2.0 * r)), UV, c);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Fixed inertial-transport phases: 512 KiB instead of a sine per point per frame.
static TRANSPORT_PHASES: std::sync::LazyLock<Vec<(f64, f64)>> = std::sync::LazyLock::new(|| {
    (0..32768)
        .map(|i| (i as f64 * 2.3999632297).sin_cos())
        .collect()
});

/// Different samples lag by different fractions of the illustrative observation interval.
/// Depends on center velocity and simulation time, so pause freezes deformation.
fn inertial_offset(velocity: DVec3, time: f64, index: usize) -> DVec3 {
    let phase = index as f64 * 2.3999632297;
    -velocity * (0.025 * (1.0 + (3.7 * time + phase).sin()))
}

/// Round density up to the next denser nested candidate set.
fn density_stride(density: f64) -> usize {
    1usize << (-density.max(1.0 / 1024.0).log2()).floor().clamp(0.0, 10.0) as u32
}
fn smooth_weight(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Old subset is fully visible; the additional half gradually brightens.
#[cfg(test)]
fn density_weight(index: usize, density: f64) -> f64 {
    if density <= 0.0 {
        return 0.0;
    }
    let stride = density_stride(density);
    if !index.is_multiple_of(stride) {
        return 0.0;
    }
    if index.is_multiple_of(2 * stride) {
        return 1.0;
    }
    smooth_weight(density * (2 * stride) as f64 - 1.0)
}

/// Print a compact formula at an arbitrary scene position.
pub fn label_formula(
    painter: &egui::Painter,
    point: Pos2,
    tex: &str,
    fallback: &str,
    size: f32,
    color: Color32,
) {
    if let Some(texture) = latex::texture(painter.ctx(), tex, size) {
        painter.image(
            texture.id,
            Rect::from_min_size(point, texture.size),
            UV,
            color,
        );
    } else {
        text(painter, point, fallback, 0.8 * size, color);
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    #[test]
    fn depth_sort_matches_total_cmp_and_preserves_every_payload() {
        for count in [8191, 8192, 40000] {
            let mut state = 731u32;
            let specials = [
                0,
                0x8000_0000,
                0x7f80_0000,
                0xff80_0000,
                0x7fc0_0001,
                0xffc0_1234,
            ];
            let mut dots: Vec<_> = (0..count)
                .map(|i| {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    let bits = if i < specials.len() {
                        specials[i]
                    } else {
                        state
                    };
                    (f32::from_bits(bits), i)
                })
                .collect();
            let original = dots.clone();
            let mut expected = dots.clone();
            expected.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            sort_by_depth(&mut dots, |dot| dot.0);
            assert_eq!(
                dots.iter().map(|d| d.0.to_bits()).collect::<Vec<_>>(),
                expected.iter().map(|d| d.0.to_bits()).collect::<Vec<_>>()
            );
            for (depth, index) in &dots {
                assert_eq!(depth.to_bits(), original[*index].0.to_bits());
            }
            dots.sort_unstable_by_key(|d| d.1);
            assert!(dots.iter().enumerate().all(|(i, d)| d.1 == i));
        }
    }

    #[test]
    fn fast_gluon_heads_and_short_traces_stay_within_the_packet_silhouette() {
        let view = View {
            origin: DVec3::ZERO,
            center: Pos2::ZERO,
            scale: 100.0,
            yaw: 0.0,
            pitch: 0.0,
            extent: 1.0,
        };
        let packets = PacketSamples::seeded(17, 1, 512);
        for traces in [false, true] {
            let mut cloud = CloudLayer::new(
                &view,
                Rect::EVERYTHING,
                CloudDisplay {
                    traces,
                    ..Default::default()
                },
                0.4,
                &packets,
                ShellDetail::Full,
                1000,
            );
            cloud.transport_velocity = DVec3::X * 100.0;
            let packet = Gaussian::new(
                Motion {
                    position: DVec3::ZERO,
                    velocity: DVec3::X * 100.0,
                },
                0.016,
                Deformation::at(0.4, 0.0),
            );
            cloud.packet_points(packet, 0, Color32::WHITE, 1.0);
            assert!(!cloud.dots.is_empty());
            // Conservative screen bounds of the noisy shell plus sprite radius.
            let boundary = 0.016 * super::super::MAX_RADIUS * 16.0 * view.scale as f64 * 1.05;
            assert!(
                cloud
                    .dots
                    .iter()
                    .all(|p| (p.point.to_vec2().length() as f64) < boundary)
            );
        }
    }
    #[test]
    fn related_endpoints_are_slightly_brighter_without_size_or_geometry_changes() {
        let view = View {
            origin: DVec3::ZERO,
            center: Pos2::ZERO,
            scale: 12.0,
            yaw: 0.0,
            pitch: 0.0,
            extent: 2.0,
        };
        let packets = PacketSamples::seeded(9, 1, 1);
        let packet = Gaussian::new(
            Motion::stationary(DVec3::ZERO),
            0.1,
            Deformation::at(0.0, 0.0),
        );
        let render = |selected| {
            let mut cloud = CloudLayer::new(
                &view,
                Rect::EVERYTHING,
                CloudDisplay {
                    opacity: 0.3,
                    traces: false,
                    ..Default::default()
                },
                0.0,
                &packets,
                ShellDetail::Compact,
                3,
            );
            cloud.set_selection(selected);
            cloud.set_related([Some(1), Some(2)]);
            for id in [1, 2, 3] {
                cloud.set_object_context(id, [None; 3], 0);
                cloud.sample(
                    &packet,
                    DVec3::ZERO,
                    0,
                    Color32::from_rgb(200, 100, 80),
                    0.7,
                );
            }
            cloud.dots
        };
        let plain = render(None);
        let related = render(Some(99));
        for i in 0..2 {
            assert!(related[i].color.a() > plain[i].color.a());
            assert!(related[i].color.a() < plain[i].color.a() + 15);
            assert_eq!(related[i].point, plain[i].point);
            assert_eq!(related[i].radius, plain[i].radius);
        }
        assert!(related[2].color.a() < plain[2].color.a());
    }
    #[test]
    fn overlapping_objects_keep_positions_but_only_selected_points_are_emphasized() {
        let view = View {
            origin: DVec3::ZERO,
            center: Pos2::ZERO,
            scale: 12.0,
            yaw: 0.0,
            pitch: 0.0,
            extent: 2.0,
        };
        let packets = PacketSamples::seeded(9, 1, 1);
        let packet = Gaussian::new(
            Motion::stationary(DVec3::ZERO),
            0.1,
            Deformation::at(0.0, 0.0),
        );
        let render = |selected| {
            let mut cloud = CloudLayer::new(
                &view,
                Rect::EVERYTHING,
                CloudDisplay {
                    opacity: 0.3,
                    traces: false,
                    ..Default::default()
                },
                0.0,
                &packets,
                ShellDetail::Compact,
                2,
            );
            cloud.set_selection(selected);
            cloud.set_object_context(10, [Some(100), None, None], 0);
            for id in [1, 2] {
                cloud.part(id);
                cloud.sample(
                    &packet,
                    DVec3::X * 0.1,
                    0,
                    Color32::from_rgb(200, 100, 80),
                    0.7,
                );
            }
            cloud.dots
        };
        let plain = render(None);
        let selected = render(Some(1));
        assert_eq!(plain.len(), selected.len());
        assert_eq!(selected[0].point, selected[1].point);
        for (a, b) in plain.iter().zip(&selected) {
            assert_eq!(a.point, b.point);
        }
        assert!(selected[0].color.a() > plain[0].color.a() && selected[0].radius > plain[0].radius);
        assert!(selected[1].color.a() < plain[1].color.a());
        let parent = render(Some(10));
        assert!(
            parent
                .iter()
                .zip(&plain)
                .all(|(a, b)| a.color.a() > b.color.a())
        );
        let container = render(Some(100));
        assert!(
            container
                .iter()
                .zip(&plain)
                .all(|(a, b)| a.color.a() > b.color.a())
        );
    }
    #[test]
    fn merged_surface_selection_is_local_and_preserves_other_vertices() {
        let view = View {
            origin: Default::default(),
            center: Pos2::ZERO,
            scale: 12.0,
            yaw: 0.2,
            pitch: 0.3,
            extent: 2.0,
        };
        let packets = PacketSamples::seeded(5, 1, 1);
        let mesh = crate::isosurface::Isosurface {
            positions: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
            normals: vec![DVec3::Z; 3],
            triangles: vec![[0, 1, 2]],
        };
        let render = |selected: bool| {
            let mut layer = CloudLayer::new(
                &view,
                Rect::EVERYTHING,
                CloudDisplay::default(),
                0.0,
                &packets,
                ShellDetail::Compact,
                0,
            );
            layer.set_shell_selection(selected.then_some(crate::inspection::ShellSelection {
                center: DVec3::ZERO,
                radius: 0.2,
                merged: true,
            }));
            layer.surface(&mesh, |_| Color32::from_rgb(200, 90, 90), 0.2);
            layer.into_batch().surfaces.vertices
        };
        let plain = render(false);
        let selected = render(true);
        assert!(selected[0].color.a() > plain[0].color.a());
        assert_eq!(selected[1], plain[1]);
        assert_eq!(selected[2], plain[2]);
        assert_eq!(selected[0].pos, plain[0].pos);
    }
    #[test]
    fn selection_changes_existing_shell_color_and_opacity_without_geometry_changes() {
        let view = View {
            origin: Default::default(),
            center: Pos2::ZERO,
            scale: 12.0,
            yaw: 0.2,
            pitch: 0.3,
            extent: 2.0,
        };
        let packets = PacketSamples::seeded(71, 1, 32);
        let center = DVec3::X * 0.2;
        let packet = Gaussian::new(
            Motion::stationary(center),
            0.1,
            Deformation::irregular(0.3, 0),
        );
        let render = |selected: bool, opacity: f32| {
            let mut layer = CloudLayer::new(
                &view,
                Rect::from_center_size(Pos2::ZERO, Vec2::splat(1000.0)),
                CloudDisplay::default(),
                0.3,
                &packets,
                ShellDetail::Compact,
                32,
            );
            layer.set_shell_selection(selected.then_some(crate::inspection::ShellSelection {
                center,
                radius: 0.4,
                merged: false,
            }));
            layer.envelope(packet, 0, Color32::from_rgb(230, 90, 80), opacity);
            layer.into_batch()
        };
        let plain = render(false, 0.2);
        let selected = render(true, 0.2);
        assert_eq!(plain.surfaces.faces.len(), selected.surfaces.faces.len());
        assert_eq!(
            plain
                .surfaces
                .vertices
                .iter()
                .map(|v| v.pos)
                .collect::<Vec<_>>(),
            selected
                .surfaces
                .vertices
                .iter()
                .map(|v| v.pos)
                .collect::<Vec<_>>()
        );
        let alpha = |b: &CloudBatch| {
            b.surfaces
                .vertices
                .iter()
                .map(|v| v.color.a() as u64)
                .sum::<u64>()
        };
        assert!(alpha(&selected) > alpha(&plain));
        assert_ne!(plain.surfaces.vertices, selected.surfaces.vertices);
        assert!(render(true, 0.0).surfaces.vertices.is_empty());
    }
    #[test]
    fn progressive_selection_is_continuous_and_bounded() {
        for power in 1..=7 {
            let d = 1.0 / (1usize << power) as f64;
            for i in 0..512 {
                assert!((density_weight(i, d - 1e-8) - density_weight(i, d + 1e-8)).abs() < 1e-9);
            }
        }
        for i in 1..=1000 {
            let density = i as f64 / 1000.0;
            let candidates = 1.0 / density_stride(density) as f64;
            assert!(candidates >= density - 1e-12 && candidates <= 2.0 * density + 1e-12);
        }
    }
    #[test]
    fn existing_points_keep_their_positions_while_new_samples_fade_in() {
        let view = View {
            origin: Default::default(),
            center: Pos2::ZERO,
            scale: 12.0,
            yaw: 0.2,
            pitch: 0.3,
            extent: 2.0,
        };
        let packets = PacketSamples::seeded(71, 1, 128);
        let packet = Gaussian::new(
            Motion::stationary(DVec3::ZERO),
            0.1,
            Deformation::at(0.3, 0.0),
        );
        let points = |density| {
            let mut layer = CloudLayer::new(
                &view,
                Rect::from_center_size(Pos2::ZERO, Vec2::splat(1000.0)),
                CloudDisplay {
                    traces: false,
                    ..Default::default()
                },
                0.3,
                &packets,
                ShellDetail::Compact,
                128,
            );
            layer.set_density(density);
            layer.packet_points(packet, 0, Color32::WHITE, 1.0);
            layer
                .dots
                .into_iter()
                .map(|p| (p.point, p.color.a()))
                .collect::<Vec<_>>()
        };
        let before = points(0.12);
        let after = points(0.2);
        assert!(after.len() > before.len());
        for (position, alpha) in before {
            let (_, new_alpha) = after
                .iter()
                .find(|(p, _)| *p == position)
                .expect("existing sample moved or vanished");
            assert!(*new_alpha >= alpha);
        }
    }
    #[test]
    fn cached_transport_preserves_original_motion_after_time_changes() {
        let view = View {
            origin: Default::default(),
            center: Pos2::ZERO,
            scale: 1.0,
            yaw: 0.0,
            pitch: 0.0,
            extent: 1.0,
        };
        let packets = PacketSamples::seeded(1, 1, 1);
        let mut layer = CloudLayer::new(
            &view,
            Rect::EVERYTHING,
            CloudDisplay::default(),
            0.0,
            &packets,
            ShellDetail::Compact,
            1,
        );
        layer.transport_velocity = DVec3::new(2.0, -1.0, 0.7);
        for time in [0.0, 0.03, 33.7, 0.0, 1000.0] {
            layer.time = time;
            for index in [0, 1, 177, 1024, 24575, 50000] {
                assert!(
                    layer.transport_offset(index).distance(inertial_offset(
                        layer.transport_velocity,
                        time,
                        index
                    )) < 1e-11
                );
            }
        }
    }

    #[test]
    fn merging_object_batches_preserves_global_geometry_and_face_indices() {
        let ctx = egui::Context::default();
        let packets = PacketSamples::seeded(1, 2, 128);
        let render = |split: bool| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(900.0))),
                    ..Default::default()
                },
                |ui| {
                    let view = View {
                        origin: Default::default(),
                        center: ui.max_rect().center(),
                        scale: 50.0,
                        yaw: 0.3,
                        pitch: 0.2,
                        extent: 2.0,
                    };
                    let mut root = CloudLayer::new(
                        &view,
                        ui.max_rect(),
                        CloudDisplay::default(),
                        0.3,
                        &packets,
                        ShellDetail::Compact,
                        256,
                    );
                    for index in 0..2 {
                        let packet = Gaussian::new(
                            Motion::stationary(DVec3::X * (index as f64 - 0.5)),
                            0.1,
                            Deformation::at(0.3, 0.0),
                        );
                        let color = if index == 0 {
                            Color32::RED
                        } else {
                            Color32::BLUE
                        };
                        if split {
                            let mut child = CloudLayer::new(
                                &view,
                                ui.max_rect(),
                                CloudDisplay::default(),
                                0.3,
                                &packets,
                                ShellDetail::Compact,
                                128,
                            );
                            child.packet_points(packet, index, color, 1.0);
                            child.shell(packet, index, color, 1.0);
                            root.extend(child.into_batch());
                        } else {
                            root.packet_points(packet, index, color, 1.0);
                            root.shell(packet, index, color, 1.0);
                        }
                    }
                    root.paint(ui.painter());
                },
            );
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .find_map(|s| match s.shape {
                    egui::Shape::Mesh(m) => Some(m),
                    _ => None,
                })
                .unwrap()
        };
        let a = render(false);
        let b = render(true);
        assert_eq!(a.vertices, b.vertices);
        assert_eq!(a.indices, b.indices);
    }

    #[test]
    fn point_scale_adjusts_density_in_both_directions() {
        let view = View {
            origin: Default::default(),
            center: Pos2::new(250.0, 250.0),
            scale: 40.0,
            yaw: 0.1,
            pitch: 0.3,
            extent: 2.0,
        };
        let packets = PacketSamples::seeded(5, 1, 4096);
        let packet = Gaussian::new(
            Motion {
                position: DVec3::ZERO,
                velocity: DVec3::X,
            },
            0.1,
            Deformation::at(0.3, 0.0),
        );
        let count = |points_scale| {
            let mut layer = CloudLayer::new(
                &view,
                Rect::from_min_size(Pos2::ZERO, Vec2::splat(500.0)),
                CloudDisplay::default(),
                0.3,
                &packets,
                ShellDetail::Compact,
                4096,
            );
            layer.set_point_scale(points_scale);
            layer.set_density(1.0);
            layer.packet_points(packet, 0, Color32::WHITE, 1.0);
            layer.dots.len()
        };
        assert!(count(0.25) < count(1.0) / 2);
        assert!(count(2.0) > count(1.0) * 16 / 10);
    }

    #[test]
    fn samples_lag_independently_in_the_direction_of_motion() {
        let v = DVec3::new(2.0, -1.0, 0.5);
        let a = inertial_offset(v, 0.2, 1);
        let b = inertial_offset(v, 0.2, 2);
        assert_ne!(a, b);
        assert!(a.dot(v) < 0.0);
        assert_ne!(a, inertial_offset(v, 0.3, 1));
        assert_eq!(inertial_offset(DVec3::ZERO, 0.2, 1), DVec3::ZERO);
        assert_eq!(a, inertial_offset(v, 0.2, 1));
    }
}
