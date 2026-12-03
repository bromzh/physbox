//! Snapshots and frame timings for reproducible checks of the tabs.

use bevy::prelude::*;
use physbox_common::ui::Tab;

const HADRON_PREVIEWS: [&str; 18] = [
    "proton",
    "proton-sea",
    "proton-fusion",
    "neutron",
    "neutron-beta",
    "neutron-radiative",
    "neutron-bound",
    "neutron-w",
    "weak-w",
    "weak-z",
    "weak-w-result",
    "baryon-formation",
    "baryon-cascade",
    "pion-charged",
    "pion-neutral",
    "pion-exit",
    "scalar-decay",
    "decay-pause",
];

/// Read the selected scenario only in capture mode.
pub fn preview() -> Option<String> {
    std::env::var_os("PHYSBOX_CAPTURE")?;
    Some(std::env::var("PHYSBOX_PREVIEW").unwrap_or_default())
}

/// Logical capture window dimensions from `PHYSBOX_WINDOW=WIDTHxHEIGHT`.
/// Use scale 1.0 so layout does not depend on monitor DPI.
pub fn resolution(capture: bool) -> Option<bevy::window::WindowResolution> {
    if !capture {
        return None;
    }
    let (width, height) = parse_size(&std::env::var("PHYSBOX_WINDOW").ok()?)?;
    Some(bevy::window::WindowResolution::new(width, height).with_scale_factor_override(1.0))
}

/// Parse `1366x768`; invalid dimensions retain the default window.
fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.trim().split_once(['x', 'X', '×'])?;
    let (width, height) = (width.trim().parse().ok()?, height.trim().parse().ok()?);
    ((640..=7680).contains(&width) && (480..=4320).contains(&height)).then_some((width, height))
}

/// `PHYSBOX_PANELS=all` opens every panel at its saved default dock.
pub fn panels(
    capture: bool,
    mut layout: physbox_common::workspace::SavedLayout,
) -> physbox_common::workspace::SavedLayout {
    if capture && std::env::var("PHYSBOX_PANELS").as_deref() == Ok("all") {
        for state in &mut layout.panels {
            state.open = true;
        }
    }
    layout
}

/// Choose the capture tab or restore the last active tab.
pub fn initial_tab(saved: Tab, preview: Option<&str>) -> Tab {
    match preview {
        Some(name) if HADRON_PREVIEWS.contains(&name) => Tab::Hadron,
        Some("nucleus") => Tab::Multiscale,
        Some(
            "multiscale-argon" | "multiscale" | "multiscale-nucleus" | "multiscale-hadron"
            | "multiscale-neon" | "multiscale-sea" | "multiscale-bare" | "multiscale-p",
        ) => Tab::Multiscale,
        Some(_) => Tab::Atom,
        None => saved,
    }
}

/// Collect warmed-up frame timings and request a GPU snapshot in capture mode.
/// Save RGB PPM and exit only after the image is ready.
/// Normal launches do not create snapshots.
pub fn capture_preview(
    mut commands: Commands,
    mut frames: Local<u32>,
    time: Res<Time<Real>>,
    mut timings: Local<Vec<f64>>,
    mut contexts: bevy_egui::EguiContexts,
) {
    *frames += 1;
    let Some(path) = std::env::var_os("PHYSBOX_CAPTURE") else {
        return;
    };
    let target = std::env::var("PHYSBOX_CAPTURE_FRAME")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(90)
        .max(31);
    if *frames == 30 {
        physbox_common::profile::reset();
    }
    if *frames > 30 {
        timings.push(time.delta_secs_f64());
    }
    if *frames != target {
        return;
    }
    physbox_common::profile::print(timings.len());
    // Docked panel layout: scrolling is allowed only when the column is full.
    if let Ok(ctx) = contexts.ctx_mut() {
        for panel in physbox_common::workspace::layout_report(ctx) {
            println!(
                "Layout: {} · {:.0} / {:.0} px · {} · free column space {:.0} px{}",
                panel.title,
                panel.content,
                panel.natural,
                if panel.collapsed {
                    physbox_common::tr!("collapsed")
                } else if panel.scrolls() {
                    physbox_common::tr!("scrolling")
                } else {
                    physbox_common::tr!("fully visible")
                },
                panel.column_free,
                if panel.justified() {
                    ""
                } else {
                    physbox_common::tr!(" · UNNECESSARY SCROLLING")
                }
            );
        }
    }
    timings.sort_by(f64::total_cmp);
    if !timings.is_empty() {
        println!(
            "Frame profile after warmup: median {:.2} ms ({:.1} FPS), p95 {:.2} ms, {} samples, {} compute workers",
            timings[timings.len() / 2] * 1000.0,
            1.0 / timings[timings.len() / 2],
            timings[timings.len() * 95 / 100] * 1000.0,
            timings.len(),
            bevy::tasks::ComputeTaskPool::get().thread_num()
        );
    }
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    commands.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("screenshot image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            std::fs::write(&path, bytes).expect("write renderer snapshot");
            println!("Rendered snapshot: {}", path.to_string_lossy());
            exit.write(AppExit::Success);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_size_accepts_common_separators_and_rejects_nonsense() {
        assert_eq!(parse_size("1366x768"), Some((1366, 768)));
        assert_eq!(parse_size(" 1920 X 1080 "), Some((1920, 1080)));
        assert_eq!(parse_size("1440×900"), Some((1440, 900)));
        assert_eq!(parse_size("1366"), None);
        assert_eq!(parse_size("0x0"), None);
        assert_eq!(parse_size("wide x tall"), None);
    }

    #[test]
    fn overrides_apply_only_to_capture_runs() {
        assert!(resolution(false).is_none());
        let layout = physbox_common::workspace::SavedLayout::default();
        assert_eq!(panels(false, layout), layout);
    }
}
