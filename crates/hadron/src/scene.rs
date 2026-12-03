//! Perspective rendering of spatial hadron samples and current.

use super::{
    baryon::{Baryon, Meson},
    cloud::{HALO_POINTS, PACKET_POINTS, SAMPLES, VALENCE_POINTS},
    decay::{Decay, DecayChannel, ProductKind},
    kaon::{KaonFlavor, NS_PER_SCENE_SECOND},
    model::{
        Carriers, ColorCharge, Flavor, Flight, FluxBranch, Hadron, Interaction, Motion,
        StrongMotion,
    },
    reaction::{BEAM_TRAVEL, Event, PRODUCT_RELEASE},
    weak::{Collision, IMPACT, Mediator},
};
use bevy::{math::DVec3, prelude::Resource};
use bevy_egui::egui::{self, Align2, Color32, FontId, Pos2, Rect, Vec2};
use physbox_common::{
    cloud::{CloudDisplay, CloudLayer, Deformation, Gaussian, ShellDetail, label_formula},
    exposure::Exposure,
    latex,
    ui::{CYAN, GOLD, MUTED, SCENE_FILL, small},
    viewport::{Orbit, View, orbit_input, text},
};

const QUARK_SIGMA: f64 = 0.055;
/// Shared internal-packet calibration for rendering and picking.
pub(crate) fn detail_scale(motion: &StrongMotion) -> f64 {
    let rms2 = motion
        .quarks
        .iter()
        .map(|q| q.position.length_squared())
        .sum::<f64>()
        / 3.0
        + 3.0 * QUARK_SIGMA.powi(2);
    0.84075 / rms2.sqrt().max(0.1)
}
const FLUX_SIGMA: f64 = 0.029;
const LEPTON_COLOR: Color32 = Color32::from_rgb(193, 155, 248);

/// Hadron camera independent of the atomic view.
#[derive(Resource)]
pub struct Camera(pub Orbit);

impl Default for Camera {
    fn default() -> Self {
        Self(Orbit::new(-0.24, 0.29))
    }
}

impl Camera {
    /// Center the hadron projection in the observation region.
    fn view(&self, rect: Rect) -> View {
        View {
            origin: Default::default(),
            center: rect.center() + Vec2::new(0.0, 14.0),
            scale: rect.width().min(rect.height()) * 0.030 * self.0.zoom,
            yaw: self.0.yaw,
            pitch: self.0.pitch,
            extent: 1.55,
        }
    }
}

/// Screen palette for color-charge labels.
pub fn charge_color(color: ColorCharge) -> Color32 {
    match color {
        ColorCharge::Red => Color32::from_rgb(255, 85, 116),
        ColorCharge::Green => Color32::from_rgb(138, 245, 91),
        ColorCharge::Blue => Color32::from_rgb(91, 147, 255),
    }
}

/// Complementary anticolor tints for gluons and virtual pairs.
fn anticolor(color: ColorCharge) -> Color32 {
    match color {
        ColorCharge::Red => Color32::from_rgb(75, 233, 247),
        ColorCharge::Green => Color32::from_rgb(244, 94, 237),
        ColorCharge::Blue => Color32::from_rgb(255, 222, 92),
    }
}

/// Assign each valence packet a separate shape about its current center.
fn valence_packet(
    motion: &StrongMotion,
    time: f64,
    index: usize,
    flavor: Flavor,
    width: f64,
) -> Gaussian {
    let center = motion.quarks[index];
    Gaussian::new(
        center,
        QUARK_SIGMA * flavor.display_scale() * width,
        Deformation::irregular(time, index),
    )
}

/// Add two gluon color components with one shared shell.
fn gluon(cloud: &mut CloudLayer<'_>, flight: Flight, bank: usize, width: f64) {
    let motion = flight.motion;
    let shape = Deformation::at(cloud.time, bank as f64 * 1.3);
    let inner = Gaussian::new(motion, 0.016 * width, shape);
    let outer = Gaussian::new(motion, 0.024 * width, shape);
    let color = flight
        .flow
        .diagonal
        .map_or_else(|| charge_color(flight.flow.color), |g| g.color());
    let anti = flight
        .flow
        .diagonal
        .map_or_else(|| anticolor(flight.flow.anticolor), |g| g.color());
    cloud.packet_points(inner, bank, color, 0.92);
    cloud.packet_points(outer, bank + 1, anti, 0.87);
    cloud.shell(outer, bank, anti, 0.69);
}

/// Display decay/collision products as illustrative labeled packets.
fn product(
    cloud: &mut CloudLayer<'_>,
    motion: Motion,
    kind: ProductKind,
    bank: usize,
    intensity: f32,
) {
    if intensity <= 0.0 {
        return;
    }
    let color = match kind {
        ProductKind::Neutrino
        | ProductKind::Antineutrino
        | ProductKind::MuonNeutrino
        | ProductKind::MuonAntineutrino
        | ProductKind::TauNeutrino
        | ProductKind::TauAntineutrino => LEPTON_COLOR,
        ProductKind::Photon | ProductKind::Meson(_) => GOLD,
        _ => CYAN,
    };
    cloud.packet(motion, 0.046, bank, color, 0.85 * intensity);
    cloud.label(
        motion.position,
        kind.tex(),
        kind.name(),
        color.gamma_multiply(intensity),
    );
}

/// Display a moving virtual-carrier cloud and its label.
fn mediator(cloud: &mut CloudLayer<'_>, motion: Motion, mediator: Mediator) {
    cloud.packet(motion, 0.047, 8, GOLD, 0.92);
    cloud.label(
        motion.position,
        mediator.tex(),
        physbox_common::tr!("Virtual boson"),
        GOLD,
    );
}

/// Create a sample layer with capacity for active hadron carriers.
fn cloud_layer(view: &View, rect: Rect, display: CloudDisplay, time: f64) -> CloudLayer<'_> {
    CloudLayer::new(
        view,
        rect,
        display,
        time,
        &SAMPLES.packets,
        ShellDetail::Full,
        HALO_POINTS + 3 * VALENCE_POINTS + 8 * PACKET_POINTS,
    )
}

/// Draw density/current and handle camera rotation and zoom.
pub fn draw(
    ui: &mut egui::Ui,
    sim: &mut Hadron,
    camera: &mut Camera,
    appearance: (CloudDisplay, Exposure),
    fps: Option<f64>,
    inspection: &mut physbox_common::inspection::Inspection,
) {
    let (display, exposure) = appearance;
    let (rect, response) = physbox_common::viewport::allocate(ui, egui::Sense::click_and_drag());
    let controls =
        physbox_common::workspace::menu_rect(ui.ctx(), physbox_common::workspace::Menu::Camera);
    inspection.require_default(crate::inspection::ROOT_ID);
    let mut view = camera.view(rect);
    let painter = ui.painter_at(rect);
    let mut targets = crate::inspection::targets(sim, exposure);
    for target in &mut targets {
        if display.shell_opacity > 0.0
            && (target.id != crate::inspection::ROOT_ID || exposure.weights()[2] > 0.001)
        {
            target.shell = Some(physbox_common::inspection::ShellSelection {
                center: target.position,
                radius: target.radius,
                merged: false,
            });
        }
    }
    // Heading and log start below the time band even when it grows.
    let heading = physbox_common::workspace::heading_top(ui.ctx(), rect, 71.0);
    let history = history_rect(rect, sim, heading);
    let blocked = vec![controls, history];
    view.pan_to(inspection.camera());
    inspection.input(
        ui,
        &response,
        &physbox_common::inspection::Scene {
            view: &view,
            viewport: rect,
            playing: sim.playing,
            key: crate::inspection::scene_key(sim),
            targets: &targets,
            blocked: &blocked,
        },
    );
    view.pan_to(inspection.animate_camera(
        &targets,
        ui.input(|i| i.unstable_dt),
        ui.ctx().cumulative_frame_nr(),
    ));
    let inspect_scene = physbox_common::inspection::Scene {
        view: &view,
        viewport: rect,
        playing: sim.playing,
        key: crate::inspection::scene_key(sim),
        targets: &targets,
        blocked: &blocked,
    };
    let mut cloud = cloud_layer(&view, rect, display, sim.time);
    cloud.set_selection(
        inspection
            .selected()
            .filter(|id| *id != crate::inspection::ROOT_ID),
    );
    cloud.set_related(inspection.related(&targets));
    cloud.set_object_context(crate::inspection::ROOT_ID, [None; 3], 0);
    if inspection.selected() != Some(crate::inspection::ROOT_ID) {
        cloud.set_shell_selection(inspection.selected_shell(&targets));
    }
    cloud.frame(DVec3::ZERO, 1.0, sim.brightness);
    let strong = sim.strong_motion();
    let interaction = sim.interaction(&strong);
    let show_baryon = sim.shows_baryon();
    if show_baryon {
        if exposure == Exposure::default() {
            strong_clouds(&mut cloud, sim, &strong, interaction);
        } else {
            observed_clouds(&mut cloud, sim, &strong, interaction, exposure);
        }
    }
    if let Some(event) = &sim.meson_decay {
        if sim.time < event.release {
            let opacity = ((event.release - sim.time) / PRODUCT_RELEASE) as f32;
            cloud.packet(Motion::stationary(DVec3::ZERO), 0.040, 8, GOLD, opacity);
        }
    } else if let Some(meson) = sim.meson {
        meson_clouds(&mut cloud, meson, exposure);
    }
    cloud.frame(DVec3::ZERO, 1.0, 1.0);
    cloud.set_object_context(u64::MAX, [None; 3], 0);
    if let Some(decay) = &sim.decay {
        decay_clouds(&mut cloud, decay, sim.time);
    }
    if let Some(collision) = &sim.collision {
        collision_clouds(&mut cloud, collision, sim.time);
    }
    if let Some(event) = &sim.event {
        baryon_clouds(&mut cloud, event, sim.time);
    }
    outgoing_clouds(&mut cloud, sim, exposure);
    cloud.paint(&painter);
    if crate::flux::params().show_paths && inspection.selected().is_some() {
        let paths = if sim.shows_baryon() {
            sim.gluon_paths(&strong)
        } else if sim.meson.is_some() && sim.meson_decay.is_none() {
            let [a, b] = meson_motion(sim.time);
            let branch = FluxBranch::new(a, b, sim.time, 5);
            vec![
                (0..=100)
                    .map(|i| branch.carrier(i as f64 / 100.0, 0.0).position)
                    .collect(),
            ]
        } else {
            Vec::new()
        };
        for path in paths {
            let points = path.into_iter().map(|p| view.project(p).0).collect();
            painter.add(egui::Shape::line(
                points,
                egui::Stroke::new(1.2, Color32::from_rgba_unmultiplied(80, 220, 240, 160)),
            ));
        }
    }

    let title = if let Some(meson) = sim.meson {
        physbox_common::i18n::translate(meson.state().name)
    } else if !show_baryon {
        physbox_common::tr!("Leptons")
    } else if sim.decay.as_ref().is_some_and(|decay| {
        decay.channel == DecayChannel::Bound && sim.time >= decay.mediator.release
    }) {
        physbox_common::tr!("Hydrogen")
    } else {
        sim.species().name()
    };
    observation(&painter, (rect, heading), title, sim, interaction, fps);
    decay_history(ui, rect, sim, heading);
    // State heading and decay log: new floating windows avoid them.
    physbox_common::workspace::reserve(
        ui.ctx(),
        Rect::from_min_max(Pos2::new(rect.left() + 18.0, heading - 7.0), history.max),
    );
    if !ui.input(|input| {
        input.pointer.hover_pos().is_some_and(|p| {
            history.contains(p) || inspection.panel_rect(rect).is_some_and(|r| r.contains(p))
        })
    }) {
        orbit_input(
            ui,
            &response,
            controls,
            &mut camera.0.yaw,
            &mut camera.0.pitch,
            &mut camera.0.zoom,
            0.19..=2.4,
        );
    }

    physbox_common::workspace::camera_block(ui.ctx(), rect, |ui| {
        let action = physbox_common::navigation::camera(ui, &mut camera.0.yaw, &mut camera.0.pitch);
        if action.fit {
            camera.0.zoom = 1.0;
        }
    });
    if !sim.playing && show_baryon {
        painter.text(
            rect.left_bottom() + Vec2::new(18.0, -12.0),
            Align2::LEFT_BOTTOM,
            physbox_common::tr!("Paused · Click a quark or active gluon"),
            FontId::proportional(11.0),
            CYAN,
        );
    }
    inspection.paint_with(ui, &inspect_scene, |ui| crate::ui::summary(ui, sim));
}

/// Shared log geometry for rendering and excluding clicks on objects behind it.
/// `heading` is the scene heading's top; place the log below it.
fn history_rect(scene: Rect, sim: &Hadron, heading: f32) -> Rect {
    let offset = if sim.decay.is_some() { 110.0 } else { 90.0 };
    let width = (scene.width() - 46.0).clamp(50.0, 320.0);
    let position = Pos2::new(scene.left() + 21.0, heading + offset);
    Rect::from_min_size(position, Vec2::new(width, 174.0)).intersect(scene)
}
/// Log below the scene heading; its scrolling is separate from the camera.
fn decay_history(ui: &mut egui::Ui, scene: Rect, sim: &mut Hadron, heading: f32) -> Rect {
    let area = history_rect(scene, sim, heading);
    let mut overlay = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("scene-decay-history")
            .max_rect(area),
    );
    overlay.set_clip_rect(area);
    egui::Frame::new()
        .fill(SCENE_FILL.gamma_multiply(0.91))
        .inner_margin(5.0)
        .show(&mut overlay, |ui| {
            egui::CollapsingHeader::new(physbox_common::tr_format!(
                "Decay log · {}",
                sim.decay_history.len()
            ))
            .id_salt("hadron-decay-history")
            .default_open(true)
            .show(ui, |ui| {
                crate::ui::decay_legend(ui);
                if sim.decay_history.is_empty() {
                    small(ui, physbox_common::tr!("No decays yet"));
                    return;
                }
                if ui.small_button(physbox_common::tr!("Clear log")).clicked() {
                    sim.decay_history.clear();
                }
                let history = &sim.decay_history;
                egui::ScrollArea::vertical()
                    .id_salt("decay-records")
                    .max_height(area.height().min(112.0))
                    .auto_shrink([true, true])
                    .show_rows(ui, 24.0, history.len(), |ui, rows| {
                        for row in rows {
                            let event = &history[history.len() - 1 - row];
                            let label = event.label();
                            ui.horizontal(|ui| {
                                latex::label(
                                    ui,
                                    &event.equation(),
                                    &label,
                                    17.0,
                                    crate::ui::decay_color(event.force()),
                                )
                            })
                            .response
                            .on_hover_text(label);
                        }
                    });
            });
        })
        .response
        .rect
}

/// Label the state, current phase and scene metrics.
fn observation(
    painter: &egui::Painter,
    (rect, heading): (Rect, f32),
    title: &str,
    sim: &Hadron,
    interaction: Option<Interaction>,
    fps: Option<f64>,
) {
    let origin = Pos2::new(rect.left() + 23.0, heading);
    text(
        painter,
        origin,
        if sim.meson_decay.is_some() {
            physbox_common::tr!("MESON DECAY")
        } else if sim.meson.is_some() {
            physbox_common::tr!("LIGHT MESON")
        } else if sim.collision.is_some() {
            physbox_common::tr!("WEAK COLLISION")
        } else if sim.decay.is_some() {
            physbox_common::tr!("BETA DECAY")
        } else if let Some(event) = &sim.event {
            match event {
                Event::Formation { .. } => physbox_common::tr!("BARYON FORMATION"),
                Event::Decay { .. } => physbox_common::tr!("BARYON DECAY"),
            }
        } else {
            physbox_common::tr!("STRONG INTERACTION")
        },
        11.0,
        MUTED,
    );
    let title_point = origin + Vec2::new(0.0, 17.0);
    let title_color = Color32::from_rgb(232, 240, 245);
    let baryon = sim.species();
    if let Some(meson) = sim.meson {
        label_formula(
            painter,
            title_point,
            meson.state().tex,
            title,
            38.0,
            title_color,
        );
    } else if sim.shows_baryon() && !matches!(baryon, Baryon::PROTON | Baryon::NEUTRON) {
        label_formula(painter, title_point, baryon.tex(), title, 38.0, title_color);
    } else {
        text(painter, title_point, title, 38.0, title_color);
    }
    let subtitle = origin + Vec2::new(0.0, 65.0);
    if let Some(event) = &sim.meson_decay {
        label_formula(
            painter,
            subtitle,
            &event.mode.equation(),
            &event.mode.label(),
            19.0,
            crate::ui::decay_color(event.mode.force),
        );
    } else if sim.kaon_evolution().is_some() {
        label_formula(
            painter,
            subtitle,
            r"K^0\leftrightarrow\bar K^0",
            physbox_common::tr!("Neutral kaon oscillations"),
            19.0,
            CYAN,
        );
    } else if let Some(meson) = sim.meson {
        label_formula(
            painter,
            subtitle,
            meson.valence().1,
            physbox_common::tr!("Quark and antiquark"),
            19.0,
            CYAN,
        );
    } else if let Some(collision) = &sim.collision {
        label_formula(
            painter,
            subtitle,
            &collision.reaction.equation(),
            physbox_common::tr!("Two-body channel in the center-of-mass frame"),
            19.0,
            GOLD,
        );
    } else if let Some(event) = &sim.event {
        let (tex, fallback) = match event {
            Event::Formation { channel, .. } => (channel.equation(), channel.label()),
            Event::Decay { mode, .. } => (mode.equation(), mode.label()),
        };
        label_formula(
            painter,
            subtitle,
            &tex,
            &fallback,
            19.0,
            match event {
                Event::Decay { mode, .. } => crate::ui::decay_color(mode.force),
                _ => GOLD,
            },
        );
    } else {
        text(
            painter,
            subtitle,
            interaction.map_or(physbox_common::tr!("Bound valence quarks"), |event| {
                event.phase.description()
            }),
            13.0,
            if interaction.is_some() { CYAN } else { MUTED },
        );
    }
    if let Some(decay) = &sim.decay {
        text(
            painter,
            origin + Vec2::new(0.0, 87.0),
            if sim.time < decay.mediator.release {
                physbox_common::tr!("Weak vertex")
            } else if decay.channel == DecayChannel::Bound {
                physbox_common::tr!("Bound decay · electron in the atom")
            } else {
                physbox_common::tr!("Beta decay products")
            },
            13.0,
            GOLD,
        );
    }
    if let Some(fps) = fps {
        painter.text(
            rect.right_bottom() - Vec2::new(16.0, 14.0),
            Align2::RIGHT_BOTTOM,
            format!("FPS: {fps:.0}"),
            FontId::monospace(11.0),
            MUTED,
        );
    }
}

/// Separate stable samples fill the meson volume without repeating the two lobes.
static MESON_CLOUD: std::sync::LazyLock<physbox_common::cloud::PacketSamples> =
    std::sync::LazyLock::new(|| physbox_common::cloud::PacketSamples::seeded(92317, 1, 16384));
/// Shell tint distinguishes pion charge without replacing valence-pair colors.
pub(crate) fn meson_tint(meson: Meson) -> Color32 {
    match meson.pion_charge() {
        Some(1) => Color32::from_rgb(255, 172, 100),
        Some(-1) => Color32::from_rgb(236, 204, 124),
        Some(0) => Color32::from_rgb(255, 190, 142),
        _ => Color32::from_rgb(163, 151, 222),
    }
}

/// Illustrative singlet-pair colors: each color has a corresponding anticolor.
/// Carrier phases, rates and switching orders differ; pause freezes color.
pub(crate) fn meson_pair_charge(time: f64, seed: u32) -> ColorCharge {
    let random = physbox_common::noise::unit_hash(seed.wrapping_mul(731).wrapping_add(419));
    let rate = 6.0 + 0.8 * (seed % 5) as f64 + 0.6 * random;
    let step = (time.max(0.0) * rate).floor() as u64;
    let direction = if seed.is_multiple_of(2) { 1 } else { 2 };
    [ColorCharge::Red, ColorCharge::Green, ColorCharge::Blue]
        [((seed as u64 + direction * step) % 3) as usize]
}
/// Screen colors and card properties share the same current color–anticolor pair.
pub(crate) fn meson_pair_colors(time: f64, seed: u32) -> [Color32; 2] {
    let color = meson_pair_charge(time, seed);
    [charge_color(color), anticolor(color)]
}

/// Valence-pair centers shared by meson quark rendering and inspection.
pub(crate) fn meson_motion(time: f64) -> [Motion; 2] {
    let (s, c) = (time * 1.4).sin_cos();
    let (vertical, dz) = (time * 2.1).sin_cos();
    let center = Motion {
        position: DVec3::new(0.50 * c, 0.45 * s, 0.17 * vertical),
        velocity: DVec3::new(-0.70 * s, 0.63 * c, 0.357 * dz),
    };
    [
        center,
        Motion {
            position: -center.position,
            velocity: -center.velocity,
        },
    ]
}
/// For a neutral q/qbar mixture, size does not fix flavor; d and anti-d share a label.
pub(crate) fn meson_display_scale(meson: Meson, index: usize) -> f64 {
    match meson.valence().0[index] {
        "d" | r"\bar d" => Flavor::Down.display_scale(),
        "u" | r"\bar u" => Flavor::Up.display_scale(),
        _ => 1.0,
    }
}

/// Broad changing packets show component uncertainty without selecting flavor.
pub(crate) fn mixture_width(meson: Meson, time: f64, index: usize) -> f64 {
    if meson.is_mixed() {
        1.65 + 0.22 * (time * 3.7 + index as f64 * 2.3).sin()
            + 0.10 * (time * 7.1 + index as f64).cos()
    } else {
        1.0
    }
}
/// Product cloud and picking targets share local size and animation offset.
pub(crate) const PRODUCT_MESON_SCALE: f64 = 0.22;
pub(crate) fn product_meson_time(time: f64, born: f64, id: u64) -> f64 {
    (time - born).max(0.0) + 100.0 * physbox_common::noise::unit_hash((id ^ (id >> 32)) as u32)
}
/// Show an illustrative bound pair and momentum along color flux.
pub(crate) fn meson_clouds(cloud: &mut CloudLayer<'_>, meson: Meson, exposure: Exposure) {
    let colors = meson_pair_colors(cloud.time, 0);
    meson_clouds_colored(cloud, meson, exposure, colors, true, None);
}

/// One chosen color pair consistently colors quarks, string and sea.
pub(crate) fn meson_clouds_colored(
    cloud: &mut CloudLayer<'_>,
    meson: Meson,
    exposure: Exposure,
    colors: [Color32; 2],
    average_shell: bool,
    flavor_time: Option<f64>,
) {
    cloud.body();
    let [valence, sea, long] = exposure.weights();
    let jets = exposure.jets();
    let width = exposure.resolved_width();
    let tint = meson_tint(meson);
    let filling = exposure.cloud_fraction();
    if filling > 0.0 {
        let packet = Gaussian::new(
            Motion::stationary(DVec3::ZERO),
            0.36,
            Deformation::at(cloud.time, 0.0),
        );
        let count = cloud.sample_count(16384);
        let end = (filling * (count + 128) as f32).ceil().min(count as f32) as usize;
        for (i, sample) in cloud
            .samples(MESON_CLOUD.packet(0))
            .take(end)
            .step_by(cloud.stride.max(1))
        {
            let phase = cloud.animation.phase(i);
            let weight = physbox_common::exposure::population_weight(filling, i, count);
            cloud.sample(
                &packet,
                sample.offset(phase),
                i,
                tint,
                (long + 0.4 * sea) * weight * phase.opacity,
            );
        }
        if average_shell {
            cloud.shell(packet, 0, tint, long);
        }
    }
    if valence < 0.001 {
        return;
    }
    let time = cloud.time;
    let [center, opposite] = meson_motion(time);
    let branch = FluxBranch::new(center, opposite, time, 5);
    let flavor = KaonFlavor::of(meson)
        .map(|initial| initial.at(flavor_time.unwrap_or(time) * NS_PER_SCENE_SECOND));
    let labels = [["d", r"\bar s"], ["s", r"\bar d"]];
    for (i, (motion, label)) in [center, opposite]
        .into_iter()
        .zip(meson.valence().0)
        .enumerate()
    {
        let packet = Gaussian::new(
            motion,
            0.061 * meson_display_scale(meson, i) * width * mixture_width(meson, time, i),
            Deformation::irregular(time, i),
        );
        cloud.part(crate::inspection::meson_child_id(cloud.object_root(), i));
        cloud.packet_points(packet, i, colors[i], valence);
        cloud.shell(packet, i, colors[i], 0.9 * valence);
        if let Some(p) = &flavor {
            // Label brightness encodes flavor among surviving kaons; cloud color encodes color charge.
            for (j, pair) in labels.iter().enumerate() {
                let weight = if p.survival > f64::MIN_POSITIVE {
                    p.flavor[j] / p.survival
                } else {
                    0.5
                };
                if weight >= 0.02 {
                    let position = motion.position + DVec3::Z * (0.052 - 0.104 * j as f64);
                    cloud.detail_label(
                        position,
                        pair[i],
                        if i == 0 { "q" } else { "q̄" },
                        colors[i].gamma_multiply(weight as f32 * valence),
                    );
                }
            }
        } else {
            cloud.detail_label(
                motion.position,
                label,
                if i == 0 { "q" } else { "q̄" },
                colors[i].gamma_multiply(valence),
            );
        }
    }
    cloud.body();
    let shape = Deformation::at(time, 0.0);
    for (i, sample) in cloud.samples(SAMPLES.packets.packet(2)) {
        let flow = crate::flux::meson(&branch, time, i);
        let packet = Gaussian::new(flow.motion, FLUX_SIGMA * width, shape);
        let phase = cloud.animation.phase(i);
        cloud.sample(
            &packet,
            sample.offset(phase),
            i,
            crate::gluon::Gluon::sample(i, 5, flow.generation).color(),
            phase.opacity * jets * flow.opacity,
        );
    }
    for carrier in meson_carriers(time, exposure, cloud.object_root()) {
        cloud.part(carrier.id);
        cloud.packet(
            carrier.motion,
            carrier.sigma,
            carrier.bank,
            carrier.color,
            carrier.opacity,
        );
    }
}

/// One meson virtual cloud: shared render/card geometry.
pub(crate) struct MesonCarrier {
    pub id: u64,
    pub motion: Motion,
    pub sigma: f64,
    pub bank: usize,
    pub color: Color32,
    pub opacity: f32,
    pub title: &'static str,
    pub class: &'static str,
}
/// Current carrier and sea pairs without accumulated exposure points.
pub(crate) fn meson_carriers(time: f64, exposure: Exposure, parent: u64) -> Vec<MesonCarrier> {
    let [a, b] = meson_motion(time);
    let branch = FluxBranch::new(a, b, time, 5);
    let charge = meson_pair_charge(time, 0);
    let colors = [charge_color(charge), anticolor(charge)];
    let mut particles = Vec::new();
    let fraction = (time / 0.9).fract();
    let intensity = (fraction.min(1.0 - fraction) * 8.0).min(1.0) as f32 * exposure.jets();
    if intensity > 0.001 {
        particles.push(MesonCarrier {
            id: crate::inspection::meson_carrier_id(parent, 0, (time / 0.9).floor() as u64),
            motion: branch.carrier(fraction, 1.0 / 0.9),
            sigma: 0.020 * exposure.resolved_width(),
            bank: 3,
            color: colors[0].lerp_to_gamma(colors[1], fraction as f32),
            opacity: intensity,
            title: physbox_common::tr!("Meson gluon"),
            class: physbox_common::tr!("Virtual meson-field carrier"),
        });
    }
    let sea = exposure.weights()[1];
    for i in 0..2 {
        let clock = time * 2.8 + i as f64 * 0.5;
        let t = clock.fract();
        let weight = (std::f64::consts::PI * t).sin() as f32 * sea * 0.6;
        if weight <= 0.001 {
            continue;
        }
        let axis = branch.sample(0.25 + 0.5 * t, 1.4);
        let offset = DVec3::new(
            (clock * 1.7).sin(),
            (clock * 2.1).cos(),
            (clock * 1.3).sin(),
        ) * 0.13;
        for (j, sign) in [-1.0, 1.0].into_iter().enumerate() {
            particles.push(MesonCarrier {
                id: crate::inspection::meson_carrier_id(
                    parent,
                    1 + i * 2 + j,
                    clock.floor() as u64,
                ),
                motion: Motion {
                    position: axis.position + sign * offset,
                    velocity: axis.velocity,
                },
                sigma: 0.025,
                bank: 4 + i * 2 + j,
                color: colors[j],
                opacity: weight,
                title: if j == 0 {
                    physbox_common::tr!("Virtual meson quark")
                } else {
                    physbox_common::tr!("Virtual meson antiquark")
                },
                class: physbox_common::tr!("q–q̄ sea"),
            });
        }
    }
    particles
}

/// Draw the sparse hadron halo, three branches and current color packets.
pub(crate) fn strong_clouds(
    cloud: &mut CloudLayer<'_>,
    sim: &Hadron,
    motion: &StrongMotion,
    interaction: Option<Interaction>,
) {
    observed_clouds(cloud, sim, motion, interaction, Exposure::default());
}

/// Resolved details and accumulated sea observations blend with averaged density.
pub(crate) fn observed_clouds(
    cloud: &mut CloudLayer<'_>,
    sim: &Hadron,
    motion: &StrongMotion,
    interaction: Option<Interaction>,
    exposure: Exposure,
) {
    observed_clouds_cached(cloud, sim, motion, interaction, exposure, None);
}

/// An embedded nucleon reuses sample parameters between rebirths.
pub(crate) fn observed_clouds_cached(
    cloud: &mut CloudLayer<'_>,
    sim: &Hadron,
    motion: &StrongMotion,
    interaction: Option<Interaction>,
    exposure: Exposure,
    cache: Option<&mut AverageCloudCache>,
) {
    cloud.body();
    let [valence, sea, long] = exposure.weights();
    let jets = exposure.jets();
    let width = exposure.resolved_width();
    if long > 0.0 {
        averaged_cloud(cloud, sim, long, cache);
    }
    if valence < 0.001 {
        return;
    }
    // Match resolved-packet size to the second moment of long exposure.
    let frame = cloud.current_frame();
    let calibration = detail_scale(motion);
    cloud.frame(frame.0, frame.1 * calibration, frame.2);
    let shape = Deformation::at(cloud.time, 0.0);
    let quarks = std::array::from_fn::<_, 3, _>(|i| {
        (
            valence_packet(motion, cloud.time, i, sim.quarks[i].flavor, width),
            charge_color(sim.quarks[i].color),
        )
    });
    let junction = crate::flux::JunctionFlare::new(motion);
    for (index, branch) in motion.branches.iter().enumerate() {
        let color = quarks[index].1;
        // Broad colored packets overlap to form a common silhouette.
        let halo = Gaussian::new(branch.sample(0.30, 0.0), 0.31, shape);
        let tint = Color32::from_rgb(91, 86, 176).lerp_to_gamma(color, 0.32);
        for (i, sample) in cloud
            .samples(&SAMPLES.halo)
            .take(
                (sea * (cloud.sample_count(HALO_POINTS) + 128) as f32)
                    .ceil()
                    .min(cloud.sample_count(HALO_POINTS) as f32) as usize,
            )
            .skip(index)
            .step_by(3 * cloud.stride.max(1))
        {
            let phase = cloud.animation.phase(i + 11 * index);
            cloud.sample(
                &halo,
                sample.offset(phase),
                i / 3,
                tint,
                0.59 * sea
                    * phase.opacity
                    * physbox_common::exposure::population_weight(
                        sea,
                        i,
                        cloud.sample_count(HALO_POINTS),
                    ),
            );
        }
        // The dense cloud follows branch curvature and endpoint motion.
        for (i, sample) in cloud
            .samples(SAMPLES.packets.packet(index))
            .step_by(cloud.stride.max(1))
        {
            let flow = crate::flux::baryon(motion, cloud.time, i * 3 + index);
            let phase = cloud.animation.phase(i + 17 * index);
            let offset = sample.offset(phase);
            let mut center = flow.motion;
            center.position += junction.offset(flow.junction_weight, i * 3 + index, offset) * width;
            let packet = Gaussian::new(center, FLUX_SIGMA * width, shape);
            let tint = crate::gluon::Gluon::sample(i, index as u32, flow.generation).color();
            cloud.sample(
                &packet,
                offset,
                i,
                tint,
                jets * phase.opacity * flow.opacity,
            );
        }
    }
    for (index, ((packet, color), quark)) in quarks.into_iter().zip(sim.quarks).enumerate() {
        if cloud.full_detail() {
            cloud.shell(packet, index, color, 0.78 * valence);
        }
        // Indices match the panel's valence-quark order.
        let (tex, fallback) = match quark.flavor {
            Flavor::Up => [("u_1", "u1"), ("u_2", "u2"), ("u_3", "u3")],
            Flavor::Down => [("d_1", "d1"), ("d_2", "d2"), ("d_3", "d3")],
            Flavor::Strange => [("s_1", "s1"), ("s_2", "s2"), ("s_3", "s3")],
        }[index];
        if cloud.full_detail() {
            cloud.detail_label(
                motion.quarks[index].position,
                tex,
                fallback,
                color.gamma_multiply(valence),
            );
        }
    }
    for (index, samples) in cloud
        .samples(&SAMPLES.valence)
        .take(
            (valence * (cloud.sample_count(VALENCE_POINTS) + 128) as f32)
                .ceil()
                .min(cloud.sample_count(VALENCE_POINTS) as f32) as usize,
        )
        .step_by(cloud.stride.max(1))
    {
        let phase = cloud.animation.phase(index);
        for (q, ((packet, color), sample)) in quarks.iter().zip(samples).enumerate() {
            cloud.part(crate::inspection::DETAIL_ID | q as u64);
            cloud.sample(
                packet,
                sample.offset(phase),
                index,
                *color,
                valence
                    * phase.opacity
                    * physbox_common::exposure::population_weight(
                        valence,
                        index,
                        cloud.sample_count(VALENCE_POINTS),
                    ),
            );
        }
    }
    if let Some(event) = interaction {
        carrier_clouds(
            cloud,
            event,
            if matches!(event.carriers, Carriers::Pair(_)) {
                sea.max(jets)
            } else {
                jets
            },
            Some(
                crate::model::Channel::ALL
                    .into_iter()
                    .map(|c| sim.completed(c))
                    .sum(),
            ),
            width,
        );
    }
    if sea > 0.001 {
        let limit = if cloud.full_detail() { 3 } else { 2 };
        for &(time, event) in sim
            .exposure_history
            .iter()
            .rev()
            .skip(1)
            .step_by((sim.exposure_history.len() / limit).max(1))
            .take(limit)
        {
            if !matches!(event.carriers, Carriers::Pair(_)) {
                continue;
            }
            carrier_clouds(
                cloud,
                event,
                sea * 0.42 * (1.0 - ((sim.time - time) / 1.6) as f32).max(0.0),
                None,
                1.0,
            );
        }
    }
    cloud.frame(frame.0, frame.1, frame.2);
}

/// Historical carriers fade by exposure; this visually accumulates observations.
fn carrier_clouds(
    cloud: &mut CloudLayer<'_>,
    event: Interaction,
    opacity: f32,
    generation: Option<u64>,
    width: f64,
) {
    cloud.body();
    if opacity <= 0.001 {
        return;
    }
    let frame = cloud.current_frame();
    cloud.frame(frame.0, frame.1, frame.2 * opacity);
    let junction = Motion::stationary(DVec3::ZERO);
    let shape = Deformation::at(cloud.time, 0.0);
    if let Some(vertex) = event.vertex
        && vertex.brightness > 0.0
    {
        let center = Motion {
            position: vertex.position,
            velocity: junction.velocity,
        };
        let packet = Gaussian::new(center, 0.043 * width, shape);
        cloud.packet_points(packet, 7, GOLD, 0.60 * vertex.brightness);
    }
    match event.carriers {
        Carriers::One(flight) => {
            if let Some(g) = generation {
                cloud.part(crate::inspection::gluon_id(g, event.phase, 0));
            }
            gluon(cloud, flight, 3, width)
        }
        Carriers::Two([first, second]) => {
            if let Some(g) = generation {
                cloud.part(crate::inspection::gluon_id(g, event.phase, 0));
            }
            gluon(cloud, first, 3, width);
            if let Some(g) = generation {
                cloud.part(crate::inspection::gluon_id(g, event.phase, 1));
            }
            gluon(cloud, second, 5, width);
        }
        Carriers::Pair(pair) => {
            let (tex, anti_tex, anti_fallback) = match pair.flavor {
                Flavor::Up => ("u", r"\bar{u}", "anti-u"),
                Flavor::Down => ("d", r"\bar{d}", "anti-d"),
                Flavor::Strange => ("s", r"\bar{s}", "anti-s"),
            };
            let color = charge_color(pair.flow.color);
            let anti = anticolor(pair.flow.anticolor);
            for (i, (center, color, tex, fallback)) in [
                (pair.quark, color, tex, tex),
                (pair.antiquark, anti, anti_tex, anti_fallback),
            ]
            .into_iter()
            .enumerate()
            {
                if let Some(g) = generation {
                    cloud.part(crate::inspection::pair_id(g, i));
                }
                let bank = 3 + i;
                let shape = Deformation::irregular(cloud.time, bank);
                let packet = Gaussian::new(center, 0.030 * width, shape);
                cloud.packet_points(packet, bank, color, 0.93);
                cloud.shell(packet, bank, color, 0.93);
                if opacity > 0.95 && cloud.full_detail() {
                    cloud.detail_label(center.position, tex, fallback, color);
                }
            }
        }
    }
    cloud.frame(frame.0, frame.1, frame.2);
}

/// Shared long-exposure time factors computed once per cloud.
struct AverageClock {
    age: f64,
    sine: f64,
    cosine: f64,
}
impl AverageClock {
    fn new(time: f64) -> Self {
        let age = time * 0.55;
        let (sine, cosine) = (age.fract() * std::f64::consts::PI).sin_cos();
        Self { age, sine, cosine }
    }
}
/// Geometry, axis and phase of one sample remain fixed during its lifetime.
struct AverageSeed {
    generation: u32,
    parallel: DVec3,
    perpendicular: DVec3,
    cross: DVec3,
    frequency: f64,
}
impl AverageSeed {
    fn new() -> Self {
        Self {
            generation: u32::MAX,
            parallel: DVec3::ZERO,
            perpendicular: DVec3::ZERO,
            cross: DVec3::ZERO,
            frequency: 0.0,
        }
    }
    fn regenerate(&mut self, i: u32, generation: u32) {
        self.generation = generation;
        let seed = i
            .wrapping_mul(0x9E3779B9)
            .wrapping_add(generation.wrapping_mul(731));
        let u = |s| physbox_common::noise::unit_hash(seed.wrapping_add(s)).clamp(1e-9, 1.0 - 1e-9);
        let r = -(0.84075 / 12.0_f64.sqrt()) * (u(51) * u(99) * u(156)).ln();
        let z = 2.0 * u(910) - 1.0;
        let (s, c) = (std::f64::consts::TAU * u(1314)).sin_cos();
        let xy = (1.0 - z * z).sqrt();
        let p = r * DVec3::new(xy * c, xy * s, z);
        let axis = DVec3::new(2.0 * u(231) - 1.0, 2.0 * u(457) - 1.0, 2.0 * u(811) - 1.0)
            .normalize_or_zero();
        self.parallel = axis * axis.dot(p);
        self.perpendicular = p - self.parallel;
        self.cross = axis.cross(p);
        self.frequency = std::f64::consts::TAU * (0.7 + u(719));
    }
}
/// Birth phases are shared across nucleon sample indices, but each lifetime's geometry differs.
static AVERAGE_PHASES: std::sync::LazyLock<Vec<(f64, f64, f64)>> = std::sync::LazyLock::new(|| {
    (0u32..98304)
        .map(|i| {
            let phase = physbox_common::noise::unit_hash(i.wrapping_mul(17).wrapping_add(41));
            let (s, c) = (phase * std::f64::consts::PI).sin_cos();
            (phase, s, c)
        })
        .collect()
});
/// The cache belongs to one nucleon and changes only when a sample is born.
/// It contains neither physical nucleon coordinates nor camera state.
#[derive(Default)]
pub(crate) struct AverageCloudCache {
    seeds: Vec<AverageSeed>,
}
impl AverageCloudCache {
    fn sample(&mut self, i: usize, clock: &AverageClock) -> (Motion, f32) {
        if self.seeds.len() <= i {
            self.seeds.extend(
                (self.seeds.len()..((i + 768) / 768 * 768).clamp(24576, 98304))
                    .map(|_| AverageSeed::new()),
            );
        }
        let seed = &mut self.seeds[i];
        let (phase, opacity_sine, opacity_cosine) = AVERAGE_PHASES[i];
        let age = clock.age + phase;
        let generation = age.floor() as u32;
        if seed.generation != generation {
            seed.regenerate(i as u32, generation);
        }
        let (s, c) = (age.fract() * seed.frequency).sin_cos();
        let motion = Motion {
            position: seed.parallel + c * seed.perpendicular + s * seed.cross,
            velocity: 0.55 * seed.frequency * (c * seed.cross - s * seed.perpendicular),
        };
        let alpha = (clock.sine * opacity_cosine + clock.cosine * opacity_sine)
            .abs()
            .sqrt() as f32;
        (motion, alpha)
    }
}

/// Spherical exponential density with rms 0.84075 fm (proton calibration).
/// For neutrons this is a positive matter shell, not signed charge density.
fn averaged_cloud(
    cloud: &mut CloudLayer<'_>,
    sim: &Hadron,
    intensity: f32,
    mut cache: Option<&mut AverageCloudCache>,
) {
    let _profile = physbox_common::profile::scope("averaged cloud");
    let color = if sim.species() == Baryon::NEUTRON {
        Color32::from_rgb(118, 198, 255)
    } else {
        Color32::from_rgb(255, 151, 124)
    };
    let clock = AverageClock::new(cloud.time);
    let filling = intensity.sqrt();
    let count = cloud.sample_count(24576);
    let end = (filling * (count + 128) as f32).ceil().min(count as f32) as u32;
    for i in (0..end).step_by(cloud.stride.max(1)) {
        let (motion, alpha) = if let Some(cache) = cache.as_deref_mut() {
            cache.sample(i as usize, &clock)
        } else {
            averaged_motion(i, cloud.time)
        };
        let packet = Gaussian::new(motion, 1.0, Deformation::at(0.0, 0.0));
        cloud.sample(
            &packet,
            DVec3::ZERO,
            i as usize,
            color,
            intensity
                * alpha
                * physbox_common::exposure::population_weight(filling, i as usize, count),
        );
    }
    if cloud.full_detail() {
        let packet = Gaussian::new(
            Motion::stationary(DVec3::ZERO),
            0.41,
            Deformation::at(cloud.time * 0.2, 0.0),
        );
        cloud.shell(packet, 0, color, intensity * 0.65);
    }
}

/// Sample a spatial position from the normalized exponential density.
#[cfg(test)]
fn averaged_sample(i: u32, time: f64) -> (DVec3, f32) {
    let (m, a) = averaged_motion(i, time);
    (m.position, a)
}

/// Position and analytic internal-transport velocity for short point traces.
fn averaged_motion(i: u32, time: f64) -> (Motion, f32) {
    use physbox_common::noise::unit_hash;
    let a = 0.84075 / 12.0_f64.sqrt();
    let age = time * 0.55 + unit_hash(i.wrapping_mul(17).wrapping_add(41));
    let seed = i
        .wrapping_mul(0x9E3779B9)
        .wrapping_add((age.floor() as u32).wrapping_mul(731));
    let u = |s| unit_hash(seed.wrapping_add(s)).clamp(1e-9, 1.0 - 1e-9);
    let r = -a * (u(51) * u(99) * u(156)).ln();
    let z = 2.0 * u(910) - 1.0;
    let phi = std::f64::consts::TAU * u(1314);
    let xy = (1.0 - z * z).sqrt();
    (
        {
            let p = r * DVec3::new(xy * phi.cos(), xy * phi.sin(), z);
            let axis = DVec3::new(2.0 * u(231) - 1.0, 2.0 * u(457) - 1.0, 2.0 * u(811) - 1.0)
                .normalize_or_zero();
            let angle = age.fract() * std::f64::consts::TAU * (0.7 + u(719));
            let (s, c) = angle.sin_cos();
            {
                let position = p * c + axis.cross(p) * s + axis * axis.dot(p) * (1.0 - c);
                Motion {
                    position,
                    velocity: axis.cross(position)
                        * (0.55 * std::f64::consts::TAU * (0.7 + u(719))),
                }
            }
        },
        (age.fract() * std::f64::consts::PI).sin().sqrt() as f32,
    )
}

/// Display free products until decay or departure from the observation region.
fn outgoing_clouds(cloud: &mut CloudLayer<'_>, sim: &Hadron, exposure: Exposure) {
    for flight in &sim.outgoing {
        if let Some((motion, opacity)) = flight.sample(sim.time) {
            cloud.set_object_context(flight.id(), [None; 3], 0);
            if let ProductKind::Meson(m) = flight.product.kind {
                let saved_frame = cloud.current_frame();
                let saved_time = cloud.time;
                let transport = cloud.transport_velocity;
                cloud.frame(motion.position, PRODUCT_MESON_SCALE, opacity);
                cloud.transport_velocity =
                    motion.velocity.clamp_length_max(2.0 * PRODUCT_MESON_SCALE);
                cloud.time = product_meson_time(sim.time, flight.start_time(), flight.id());
                cloud.animation = physbox_common::cloud::SampleAnimation::new(cloud.time);
                let colors = meson_pair_colors(cloud.time, flight.bank as u32);
                meson_clouds_colored(
                    cloud,
                    m,
                    exposure,
                    colors,
                    true,
                    Some((sim.time - flight.start_time()).max(0.0)),
                );
                cloud.frame(saved_frame.0, saved_frame.1, saved_frame.2);
                cloud.time = saved_time;
                cloud.animation = physbox_common::cloud::SampleAnimation::new(saved_time);
                cloud.transport_velocity = transport;
                cloud.label(
                    motion.position,
                    m.state().tex,
                    physbox_common::i18n::translate(m.state().name),
                    GOLD.gamma_multiply(opacity),
                );
            } else {
                product(cloud, motion, flight.product.kind, flight.bank, opacity);
            }
        }
    }
    for vertex in &sim.weak_vertices {
        if let Some(motion) = vertex.flight.sample(sim.time) {
            cloud.set_object_context(vertex.id, [None; 3], 0);
            mediator(cloud, motion, vertex.flight.kind);
        }
    }
}

/// Display virtual W before releasing beta-decay products.
fn decay_clouds(cloud: &mut CloudLayer<'_>, decay: &Decay, time: f64) {
    if let Some(motion) = decay.mediator.sample(time) {
        cloud.set_object_context(crate::inspection::MEDIATOR_ID, [None; 3], 0);
        mediator(cloud, motion, decay.mediator.kind);
    }
}

/// Display beam approach and virtual vertex before product release.
fn collision_clouds(cloud: &mut CloudLayer<'_>, collision: &Collision, time: f64) {
    let age = (time - collision.start).max(0.0);
    let [target, beam] = collision.reaction.incoming;
    let baryon_target = target.baryon().is_some();
    if age < IMPACT {
        cloud.set_object_context(crate::inspection::BEAM_ID, [None; 3], 0);
        product(cloud, incoming(age, IMPACT), beam, 9, 1.0);
        if !baryon_target {
            cloud.set_object_context(crate::inspection::TARGET_ID, [None; 3], 0);
            product(cloud, Motion::stationary(DVec3::ZERO), target, 10, 1.0);
        }
    } else if let Some(motion) = collision.mediator.sample(time) {
        cloud.set_object_context(crate::inspection::MEDIATOR_ID, [None; 3], 0);
        mediator(cloud, motion, collision.mediator.kind);
    }
}

/// Display incoming beam and a short flash at the transformation vertex.
fn baryon_clouds(cloud: &mut CloudLayer<'_>, event: &Event, time: f64) {
    let flash = |cloud: &mut CloudLayer<'_>, origin, age| {
        let opacity = (1.0 - age / PRODUCT_RELEASE) as f32;
        cloud.packet(Motion::stationary(origin), 0.040, 8, GOLD, opacity);
    };
    match event {
        Event::Formation { channel, start } => {
            let age = time - start;
            if age < BEAM_TRAVEL {
                cloud.set_object_context(crate::inspection::BEAM_ID, [None; 3], 0);
                product(cloud, incoming(age, BEAM_TRAVEL), channel.beam, 9, 1.0);
            } else if age < BEAM_TRAVEL + PRODUCT_RELEASE {
                flash(cloud, DVec3::ZERO, age - BEAM_TRAVEL);
            }
        }
        Event::Decay { origin, start, .. } => {
            let age = time - start;
            if age < PRODUCT_RELEASE {
                flash(cloud, *origin, age);
            }
        }
    }
}

/// Move the beam uniformly toward the model center.
pub(crate) fn incoming(age: f64, duration: f64) -> Motion {
    let from = -1.25 * DVec3::X;
    Motion {
        position: from * (1.0 - age / duration),
        velocity: -from / duration,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn down_flavor_changes_packet_width_without_moving_its_center() {
        let sim = Hadron::default();
        let motion = sim.strong_motion();
        let up = valence_packet(&motion, sim.time, 0, Flavor::Up, 1.0);
        let down = valence_packet(&motion, sim.time, 0, Flavor::Down, 1.0);
        assert_eq!(
            up.sample(DVec3::ZERO).position,
            down.sample(DVec3::ZERO).position
        );
        assert!(
            (down.offset(DVec3::X).length() / up.offset(DVec3::X).length() - 1.5).abs() < 1e-12
        );
        assert_eq!(meson_display_scale(Meson::from_key("pi+").unwrap(), 1), 1.2);
        assert_eq!(meson_display_scale(Meson::from_key("pi-").unwrap(), 0), 1.2);
        let neutral = Meson::from_key("pi0").unwrap();
        assert_eq!(
            meson_display_scale(neutral, 0),
            meson_display_scale(neutral, 1)
        );
    }
    #[test]
    fn paused_quark_and_current_gluon_are_clickable_in_the_rendered_view() {
        let ctx = egui::Context::default();
        let mut sim = Hadron::default();
        sim.channel = Some(crate::model::Channel::Direct);
        for _ in 0..240 {
            sim.tick(1.0 / 120.0);
            if crate::inspection::targets(&sim, Exposure(0.0))
                .iter()
                .any(|t| t.priority == 2)
            {
                break;
            }
        }
        sim.playing = false;
        let targets = crate::inspection::targets(&sim, Exposure(0.0));
        assert_eq!(targets.len(), 5);
        let mut camera = Camera::default();
        let mut inspection = physbox_common::inspection::Inspection::default();
        let mut frame = |events| {
            let mut view = None;
            let mut scene = Rect::NOTHING;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1050.0, 850.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    scene = ui.available_rect_before_wrap();
                    view = Some(camera.view(scene));
                    draw(
                        ui,
                        &mut sim,
                        &mut camera,
                        (CloudDisplay::default(), Exposure(0.0)),
                        None,
                        &mut inspection,
                    );
                },
            );
            out.textures_delta.clear();
            let mut view = view.unwrap();
            view.pan_to(inspection.camera());
            // Outside the workspace the card overlays the scene's right side.
            let card = inspection.panel_rect(scene).unwrap_or(Rect::NOTHING);
            (out, view, inspection.selected(), card)
        };
        let (_, mut v, _, card) = frame(vec![]);
        let quark = targets
            .iter()
            .take(3)
            .find(|t| {
                let pos = v.project(t.position).0;
                !card.contains(pos)
                    && physbox_common::inspection::pick(pos, &v, &targets) == Some(t.id)
            })
            .unwrap();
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
        let pos = v.project(quark.position).0;
        frame(events(pos, true));
        let (out, _, selected, _) = frame(events(pos, false));
        assert_eq!(selected, Some(quark.id));
        assert!(
            out.shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Valence quark")
            )
        );
        // The large card covers part of the scene; close it first as in the UI.
        let (_, new_view, _, _) = frame(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        v = new_view;
        let gluon = &targets[3];
        let pos = v.project(gluon.position).0;
        frame(events(pos, true));
        let (out, _, selected, _) = frame(events(pos, false));
        assert_eq!(selected, Some(gluon.id));
        assert!(
            out.shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Active carrier")
            )
        );
    }

    #[test]
    fn primary_hadron_cannot_be_deselected_and_new_meson_gets_its_own_card() {
        use crate::inspection::{DETAIL_ID, ROOT_ID};
        let ctx = egui::Context::default();
        let mut sim = Hadron::default();
        sim.playing = false;
        let mut inspection = physbox_common::inspection::Inspection::default();
        let frame = |sim: &mut Hadron, inspection: &mut physbox_common::inspection::Inspection| {
            let mut camera = Camera::default();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 850.0))),
                    ..Default::default()
                },
                |ui| {
                    draw(
                        ui,
                        sim,
                        &mut camera,
                        (CloudDisplay::default(), Exposure::default()),
                        None,
                        inspection,
                    );
                },
            );
            out.textures_delta.clear();
            out
        };
        let out = frame(&mut sim, &mut inspection);
        assert_eq!(inspection.selected(), Some(ROOT_ID));
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Baryon"))
        );
        inspection.clear();
        frame(&mut sim, &mut inspection);
        assert_eq!(inspection.selected(), Some(ROOT_ID));
        inspection.select(
            DETAIL_ID,
            &crate::inspection::targets(&sim, Exposure::default()),
        );
        frame(&mut sim, &mut inspection);
        assert_eq!(inspection.selected(), Some(DETAIL_ID));
        sim.prepare(Baryon::NEUTRON);
        frame(&mut sim, &mut inspection);
        assert_eq!(inspection.selected(), Some(ROOT_ID));
        let mut key = crate::inspection::scene_key(&sim);
        for name in ["pi+", "pi0"] {
            inspection.clear();
            sim.prepare_meson(Meson::from_key(name).unwrap());
            assert_ne!(key, crate::inspection::scene_key(&sim));
            key = crate::inspection::scene_key(&sim);
            let out = frame(&mut sim, &mut inspection);
            assert_eq!(inspection.selected(), Some(ROOT_ID));
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Meson"))
            );
        }
        inspection.clear();
        sim.reset();
        frame(&mut sim, &mut inspection);
        assert_eq!(inspection.selected(), Some(ROOT_ID));
    }
    /// Long exposure has the specified rms, not an arbitrary shell radius.
    #[test]
    fn averaged_sampling_has_calibrated_rms() {
        let a = averaged_sample(19, 0.7).0;
        let b = averaged_sample(19, 0.701).0;
        assert!(
            a.distance(b) > 1e-5,
            "cloud samples must move between regeneration events"
        );
        assert!(
            (a.length() - b.length()).abs() < 1e-10,
            "internal transport must preserve radial density"
        );
        let rms = ((0..65536)
            .map(|i| averaged_sample(i, 0.7).0.length_squared())
            .sum::<f64>()
            / 65536.0)
            .sqrt();
        assert!((rms / 0.84075 - 1.0).abs() < 0.02, "{rms}");
    }
    /// The cache preserves original distributions, velocities and fades at birth/rewind.
    #[test]
    fn cached_average_samples_match_uncached_positions_and_currents() {
        let mut cache = AverageCloudCache::default();
        for time in [0.0, 0.1, 1.7, 1.81, 7.3, 33.7, 0.0] {
            let clock = AverageClock::new(time);
            for i in (0..98304).step_by(79) {
                let (a, aa) = cache.sample(i, &clock);
                let (b, ba) = averaged_motion(i as u32, time);
                assert!(a.position.distance(b.position) < 1e-12);
                assert!(a.velocity.distance(b.velocity) < 1e-11);
                assert!((aa - ba).abs() < 1e-6);
            }
        }
    }

    /// Different pions start with different components; all three pairs appear during exchange.
    #[test]
    fn meson_colors_vary_per_carrier_and_preserve_matching_anticolor() {
        let pairs = [ColorCharge::Red, ColorCharge::Green, ColorCharge::Blue]
            .map(|color| [charge_color(color), anticolor(color)]);
        for seed in 0..12 {
            assert_eq!(meson_pair_colors(0.0, seed), pairs[seed as usize % 3]);
            let mut seen = [false; 3];
            for frame in 0..30 {
                let time = frame as f64 / 60.0;
                let colors = meson_pair_colors(time, seed);
                let index = pairs
                    .iter()
                    .position(|p| *p == colors)
                    .expect("matching color–anticolor");
                seen[index] = true;
                assert_eq!(colors, meson_pair_colors(time, seed));
            }
            assert!(seen.iter().all(|v| *v));
        }
        // Different rates/directions do not reduce to one synchronized cycle.
        let a: Vec<_> = (0..60)
            .map(|i| meson_pair_colors(i as f64 / 60.0, 0))
            .collect();
        let b: Vec<_> = (0..60)
            .map(|i| meson_pair_colors(i as f64 / 60.0, 3))
            .collect();
        assert_ne!(a, b);
    }

    /// Meson filling has isotropic volume density, not two valence-pair lobes.
    #[test]
    fn filled_meson_samples_cover_all_axes_and_the_center() {
        let animation = physbox_common::cloud::SampleAnimation::new(0.8);
        let mut variance = DVec3::ZERO;
        let mut center = 0;
        for (i, sample) in MESON_CLOUD.packet(0).iter().enumerate() {
            let p = sample.offset(animation.phase(i)) * 0.36;
            variance += p * p;
            center += usize::from(p.length() < 0.25);
        }
        variance /= 16384.0;
        assert!(variance.max_element() / variance.min_element() < 1.06);
        assert!(variance.min_element() > 0.11);
        assert!(center > 800);
    }

    /// The outer shell is independent of sparse samples and disabled common shells.
    #[test]
    fn pion_envelope_remains_visible_with_sparse_points_and_no_shared_shells() {
        let ctx = egui::Context::default();
        for exposure in [0.0, 0.5, 1.0] {
            for density in [0.125, 1.0] {
                let mut counts = Vec::new();
                for opacity in [0.0, 0.7] {
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(900.0))),
                            ..Default::default()
                        },
                        |ui| {
                            let rect = ui.max_rect();
                            let view = Camera::default().view(rect);
                            let mut cloud = cloud_layer(
                                &view,
                                rect,
                                CloudDisplay {
                                    shell_opacity: 0.0,
                                    traces: false,
                                    ..Default::default()
                                },
                                0.4,
                            );
                            cloud.set_density(density);
                            let frame = cloud.current_frame();
                            crate::embedded::append_pion(
                                &mut cloud,
                                1,
                                7,
                                Exposure(exposure),
                                opacity,
                            );
                            assert_eq!(cloud.current_frame(), frame);
                            cloud.paint(ui.painter());
                        },
                    );
                    counts.push(
                        out.shapes
                            .iter()
                            .filter_map(|s| match &s.shape {
                                egui::Shape::Mesh(m) => Some(m.vertices.len()),
                                _ => None,
                            })
                            .sum::<usize>(),
                    );
                    out.textures_delta.clear();
                }
                assert!(
                    counts[1] > counts[0],
                    "exposure={exposure}, density={density}, {counts:?}"
                );
            }
        }
    }

    /// Embedded pions use the same exposure transition as standalone mesons.
    #[test]
    fn embedded_pion_exposes_quarks_and_becomes_a_dense_cloud() {
        let ctx = egui::Context::default();
        for charge in [-1, 0, 1] {
            let mut counts = Vec::new();
            let mut labels = Vec::new();
            for exposure in [0.0, 0.5, 1.0] {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(900.0))),
                        ..Default::default()
                    },
                    |ui| {
                        let rect = ui.max_rect();
                        let view = Camera::default().view(rect);
                        let mut cloud = cloud_layer(
                            &view,
                            rect,
                            CloudDisplay {
                                traces: false,
                                shell_opacity: 0.0,
                                ..Default::default()
                            },
                            0.4,
                        );
                        crate::embedded::append_pion(
                            &mut cloud,
                            charge,
                            7,
                            Exposure(exposure),
                            0.0,
                        );
                        labels.push(cloud.labels.len());
                        cloud.paint(ui.painter());
                    },
                );
                counts.push(
                    out.shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::Mesh(m) => Some(m.vertices.len()),
                            _ => None,
                        })
                        .sum::<usize>(),
                );
                out.textures_delta.clear();
            }
            assert!(labels[0] >= 2 && labels[1] >= 2);
            assert_eq!(labels[2], 0);
            assert!(counts[1] > counts[0] && counts[2] > counts[1], "{counts:?}");
        }
    }

    /// Actual meshes differ in content: sea adds points, while long exposure
    /// loses valence-quark labels; observation does not change simulation.
    #[test]
    fn exposure_changes_observation_without_mutating_simulation() {
        let mut sim = super::Hadron::default();
        for _ in 0..20 {
            sim.tick(0.1);
        }
        let time = sim.time;
        let positions = sim.positions();
        let ctx = egui::Context::default();
        let mut counts = Vec::new();
        let mut labels = Vec::new();
        for value in [0.0, 0.5, 1.0] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(900.0))),
                    ..Default::default()
                },
                |ui| {
                    let rect = ui.max_rect();
                    let view = Camera::default().view(rect);
                    let mut layer = cloud_layer(
                        &view,
                        rect,
                        CloudDisplay {
                            shell_opacity: 0.0,
                            traces: false,
                            ..Default::default()
                        },
                        sim.time,
                    );
                    let motion = sim.strong_motion();
                    observed_clouds(
                        &mut layer,
                        &sim,
                        &motion,
                        sim.interaction(&motion),
                        Exposure(value),
                    );
                    labels.push(layer.labels.len());
                    layer.paint(ui.painter());
                },
            );
            counts.push(
                output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Mesh(m) => Some(m.vertices.len()),
                        _ => None,
                    })
                    .sum::<usize>(),
            );
            output.textures_delta.clear();
        }
        assert!(counts[1] > counts[0]);
        // Medium exposure now retains most valence points over the sea.
        // Their total count can exceed the count of one averaged cloud.
        assert!(counts[2] > counts[0]);
        assert_ne!(counts[2], counts[1]);
        assert!(labels[0] >= 3);
        assert_eq!(labels[2], 0);
        assert_eq!(sim.time, time);
        assert_eq!(sim.positions(), positions);
    }

    #[test]
    fn compact_gluon_keeps_point_count_with_a_smaller_cloud() {
        let mut sim = Hadron::default();
        sim.channel = Some(crate::model::Channel::Direct);
        let mut flight = loop {
            sim.tick(1.0 / 120.0);
            if let Some(event) = sim.interaction(&sim.strong_motion())
                && let Carriers::One(flight) = event.carriers
            {
                break flight;
            }
        };
        flight.motion = Motion::stationary(DVec3::ZERO);
        let ctx = egui::Context::default();
        let render = |width| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(900.0));
                let view = Camera::default().view(rect);
                let mut layer = cloud_layer(
                    &view,
                    rect,
                    CloudDisplay {
                        shell_opacity: 0.0,
                        traces: false,
                        ..Default::default()
                    },
                    0.7,
                );
                gluon(&mut layer, flight, 3, width);
                layer.paint(ui.painter());
            });
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .find_map(|s| match s.shape {
                    egui::Shape::Mesh(mesh) => Some(mesh),
                    _ => None,
                })
                .unwrap()
        };
        let compact = render(1.0);
        let old_radius = render(0.039 / 0.024);
        assert_eq!(compact.vertices.len(), old_radius.vertices.len());
        assert_eq!(compact.indices.len(), old_radius.indices.len());
        let spread = |mesh: &egui::Mesh| {
            let centers: Vec<_> = mesh
                .vertices
                .chunks_exact(4)
                .map(|q| (q[0].pos.to_vec2() + q[2].pos.to_vec2()) * 0.5)
                .collect();
            let mean = centers.iter().fold(Vec2::ZERO, |sum, p| sum + *p) / centers.len() as f32;
            centers.iter().map(|p| (*p - mean).length_sq()).sum::<f32>() / centers.len() as f32
        };
        assert!(spread(&compact) < 0.42 * spread(&old_radius));
    }

    use super::*;

    #[test]
    fn product_quark_labels_are_subordinate_to_the_particle_label() {
        let mut sim = Hadron::default();
        let sigma = Meson::from_key("sigma").unwrap();
        sim.prepare_meson(sigma);
        sim.clock.pause_on_decay = true;
        sim.decay_meson(&crate::meson_decay::MesonMode::for_meson(sigma)[0]);
        let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(850.0));
        let view = Camera::default().view(rect);
        let mut layer = cloud_layer(&view, rect, CloudDisplay::default(), sim.time);
        outgoing_clouds(&mut layer, &sim, Exposure::default());
        let main = layer
            .labels
            .iter()
            .find(|l| l.tex == Meson::from_key("pi+").unwrap().state().tex)
            .unwrap();
        let mut count = 0;
        for label in layer
            .labels
            .iter()
            .filter(|l| matches!(l.tex, "u" | "d" | r"\bar u" | r"\bar d"))
        {
            assert!(label.size < 0.7 * main.size);
            assert!(label.color.a() < main.color.a());
            assert!(label.offset.y > 0.0 && main.offset.y < 0.0);
            count += 1;
        }
        assert!(count >= 4);
    }

    #[test]
    fn mixed_meson_packets_are_broader_and_time_dependent_without_selecting_a_flavor() {
        let mixed = Meson::from_key("pi0").unwrap();
        let charged = Meson::from_key("pi+").unwrap();
        assert!(mixture_width(mixed, 0.0, 0) > mixture_width(charged, 0.0, 0));
        assert_ne!(mixture_width(mixed, 0.0, 0), mixture_width(mixed, 0.4, 0));
        assert_eq!(mixture_width(mixed, 0.4, 0), mixture_width(mixed, 0.4, 0));
        assert_eq!(mixed.valence().0[0], "q");
        assert!(product_meson_time(1.0, 0.0, 1) != product_meson_time(1.0, 0.0, 2));
    }
    use crate::reaction::DecayMode;
    use egui::Pos2;

    /// Verify moving-W labels and products of the charged-pion chain.
    #[test]
    fn weak_decay_clouds_show_the_mediator_and_muon_cascade() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(850.0));
        let view = Camera::default().view(rect);
        let frame = |sim: &Hadron| {
            let mut cloud = cloud_layer(&view, rect, CloudDisplay::default(), sim.time);
            if let Some(decay) = &sim.decay {
                decay_clouds(&mut cloud, decay, sim.time);
            }
            outgoing_clouds(&mut cloud, sim, Exposure::default());
            cloud
                .labels
                .into_iter()
                .map(|label| (label.tex, label.position))
                .collect::<Vec<_>>()
        };
        let mut sim = Hadron::default();
        sim.prepare(Baryon::NEUTRON);
        sim.decay_neutron(DecayChannel::Beta);
        let before = frame(&sim);
        assert_eq!(before[0].0, Mediator::WMinus.tex());
        sim.tick(0.1);
        let moving = frame(&sim);
        assert!(before[0].1.distance(moving[0].1) > 0.05);
        sim.playing = false;
        sim.tick(0.1);
        assert_eq!(frame(&sim), moving);

        let omega = Baryon::from_key("Omega-").unwrap();
        let pion = ProductKind::from_key("pi-").unwrap();
        sim.prepare(omega);
        sim.playing = true;
        let mode = DecayMode::for_baryon(omega)
            .iter()
            .find(|mode| mode.products[1..] == [pion])
            .unwrap();
        sim.force_decay_baryon(mode);
        let mut saw = [false; 3];
        for _ in 0..150 {
            let frame = frame(&sim);
            let shows = |kind: ProductKind| frame.iter().any(|(tex, _)| *tex == kind.tex());
            saw[0] |= shows(pion);
            saw[1] |= shows(ProductKind::Muon);
            saw[2] |= shows(ProductKind::Electron)
                && shows(ProductKind::Antineutrino)
                && shows(ProductKind::MuonNeutrino);
            sim.tick(0.02);
        }
        assert_eq!(saw, [true; 3]);
    }

    /// Estimate gaps from deformed-shell reference points in camera projection.
    #[test]
    fn valence_shells_usually_stay_separate_in_default_view() {
        let view = Camera::default().view(Rect::from_min_size(Pos2::ZERO, Vec2::splat(850.0)));
        let mut sim = Hadron::default();
        let frames = 1200;
        let directions: Vec<_> = (0..=12)
            .flat_map(|i| {
                let (r, z) = (std::f64::consts::PI * i as f64 / 12.0).sin_cos();
                (0..24).map(move |j| {
                    let (y, x) = (std::f64::consts::TAU * j as f64 / 24.0).sin_cos();
                    physbox_common::cloud::MAX_RADIUS * DVec3::new(r * x, r * y, z)
                })
            })
            .collect();
        let mut separated = 0;
        for frame in 0..frames {
            let motion = sim.strong_motion();
            let centers = motion.quarks.map(|quark| view.project(quark.position).0);
            let outlines: [Vec<_>; 3] = std::array::from_fn(|i| {
                let packet = valence_packet(&motion, sim.time, i, sim.quarks[i].flavor, 1.0);
                directions
                    .iter()
                    .map(|&d| view.project(packet.position(packet.offset(d))).0)
                    .collect()
            });
            let clear = [(0, 1), (0, 2), (1, 2)].into_iter().all(|(i, j)| {
                let axis = (centers[j] - centers[i]).normalized();
                let left = outlines[i]
                    .iter()
                    .map(|p| p.to_vec2().dot(axis))
                    .fold(f32::NEG_INFINITY, f32::max);
                let right = outlines[j]
                    .iter()
                    .map(|p| p.to_vec2().dot(axis))
                    .fold(f32::INFINITY, f32::min);
                left < right
            });
            if frame == 0 {
                assert!(clear);
            }
            separated += usize::from(clear);
            sim.tick(1.0 / 60.0);
        }
        assert!(
            4 * separated >= 3 * frames,
            "{separated}/{frames} clear frames"
        );
    }

    /// Verify motion, trace/shell preferences and immobility after pause.
    #[test]
    fn probability_mesh_moves_with_the_model_and_freezes_on_pause() {
        let ctx = egui::Context::default();
        let mut camera = Camera::default();
        let mut sim = Hadron::default();
        let display = CloudDisplay::default();
        let mut frame = |sim: &mut Hadron, display: CloudDisplay| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1050.0, 850.0))),
                    ..Default::default()
                },
                |ui| {
                    draw(
                        ui,
                        sim,
                        &mut camera,
                        (display, Exposure::default()),
                        None,
                        &mut Default::default(),
                    );
                },
            );
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .find_map(|entry| match entry.shape {
                    egui::Shape::Mesh(mesh) if mesh.vertices.len() > 1000 => Some(mesh),
                    _ => None,
                })
                .expect("point cloud mesh")
        };

        let before = frame(&mut sim, display);
        let plain = frame(
            &mut sim,
            CloudDisplay {
                traces: false,
                ..display
            },
        );
        assert!(before.vertices.len() > plain.vertices.len());
        let without_shell = frame(
            &mut sim,
            CloudDisplay {
                shell_opacity: 0.0,
                ..display
            },
        );
        assert!(before.indices.len() > without_shell.indices.len());
        sim.tick(0.1);
        let moving = frame(&mut sim, display);
        assert_ne!(moving.vertices, before.vertices);

        sim.playing = false;
        sim.tick(0.1);
        let paused = frame(&mut sim, display);
        assert_eq!(paused.vertices, moving.vertices);
    }
}
