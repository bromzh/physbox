//! Launch Physbox and register sandbox tabs.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
mod capture;
mod settings;
mod shell;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use physbox_atom::AtomPlugin;
use physbox_common::ui::Tab;
use physbox_hadron::HadronPlugin;

/// Run one window with a shared header and independent tab systems.
fn main() {
    let (preferences, store) = settings::SettingsStore::load();
    physbox_common::i18n::set_locale(preferences.locale);
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(code) = std::env::var("PHYSBOX_LOCALE") {
        physbox_common::i18n::set_locale(physbox_common::i18n::Locale::parse(&code));
    }
    #[cfg(not(target_arch = "wasm32"))]
    let (initial_tab, preview) = {
        let preview = capture::preview();
        (
            capture::initial_tab(preferences.tab, preview.as_deref()),
            preview,
        )
    };
    #[cfg(target_arch = "wasm32")]
    let (initial_tab, preview) = (preferences.tab, None);
    let mut multiscale = preferences.multiscale;
    match preview.as_deref() {
        Some("multiscale-p") => {
            multiscale.nuclide = physbox_multiscale::nuclide::Nuclide { z: 5, a: 11 };
            multiscale.orbital_mask = 4;
            multiscale.log_span = -9.0;
        }
        Some("multiscale-argon") => {
            multiscale.nuclide = physbox_multiscale::nuclide::Nuclide { z: 18, a: 40 };
            multiscale.log_span = -9.4;
        }
        Some("multiscale-nucleus") => multiscale.log_span = physbox_multiscale::scale::NUCLEUS_LOG,
        Some("multiscale-hadron") => multiscale.log_span = physbox_multiscale::scale::HADRON_LOG,
        Some("multiscale-neon" | "multiscale-sea" | "multiscale-bare") => {
            multiscale.log_span = physbox_multiscale::scale::NUCLEUS_LOG;
            multiscale.exposure.0 = if preview.as_deref() == Some("multiscale-bare") {
                0.0
            } else {
                0.5
            };
            if preview.as_deref() == Some("multiscale-neon") {
                multiscale.nuclide = physbox_multiscale::nuclide::Nuclide { z: 10, a: 22 };
            }
        }
        _ => {}
    }
    // Reference measurements do not change preferences on disk.
    #[cfg(not(target_arch = "wasm32"))]
    if preview.is_some() {
        if let Ok(value) = std::env::var("PHYSBOX_LOG_SPAN")
            && let Ok(log) = value.parse::<f64>()
            && log.is_finite()
        {
            multiscale.log_span = log.clamp(
                physbox_multiscale::scale::MIN_LOG,
                physbox_multiscale::scale::MAX_LOG,
            );
        }
        if let Ok(value) = std::env::var("PHYSBOX_EXPOSURE")
            && let Ok(exposure) = value.parse::<f32>()
            && exposure.is_finite()
        {
            multiscale.exposure.0 = exposure.clamp(0.0, 1.0);
        }
        if let Ok(value) = std::env::var("PHYSBOX_NUCLIDE")
            && let Some((z, a)) = value.split_once(',')
            && let (Ok(z), Ok(a)) = (z.parse(), a.parse())
        {
            let n = physbox_multiscale::nuclide::Nuclide { z, a };
            if n.valid() {
                multiscale.nuclide = n;
            }
        }
    }
    let preview_counts = {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let parse = |name| {
                std::env::var(name)
                    .ok()
                    .and_then(|s| s.parse::<f32>().ok())
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.25, 4.0))
            };
            if preview.is_some() {
                parse("PHYSBOX_POINT_SCALE")
            } else {
                None
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            None::<f32>
        }
    };
    if let Some(value) = preview_counts {
        multiscale.point_multiplier = value;
        // An explicit reference budget must not be reduced by the automatic FPS controller.
        multiscale.auto_points = false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let (preferences, resolution) = (
        settings::Preferences {
            menus: capture::panels(preview.is_some(), preferences.menus),
            ..preferences
        },
        capture::resolution(preview.is_some()).unwrap_or_else(|| (1440, 940).into()),
    );
    #[cfg(target_arch = "wasm32")]
    let resolution: bevy::window::WindowResolution = (1440, 940).into();
    let (atom_preview, hadron_preview) = match initial_tab {
        Tab::Atom => (preview, None),
        Tab::Hadron => (None, preview),
        Tab::Multiscale => (None, None),
    };
    let mut app = App::new();
    app.insert_resource(physbox_common::workspace::MenuLayout::new(
        preferences.menus,
    ))
    .insert_resource(store)
    .insert_resource(ClearColor(Color::srgb(0.025, 0.035, 0.05)))
    .add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: physbox_common::tr!("Physbox · Quantum Sandbox").into(),
            resolution,
            #[cfg(target_arch = "wasm32")]
            canvas: Some("#physbox".into()),
            #[cfg(target_arch = "wasm32")]
            fit_canvas_to_parent: true,
            #[cfg(target_arch = "wasm32")]
            prevent_default_event_handling: true,
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .add_plugins(physbox_common::cloud::gpu::CloudGpuPlugin)
    .add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
    .add_plugins((
        shell::ShellPlugin { initial_tab },
        AtomPlugin {
            preferences: preferences.atom,
            preview: atom_preview,
        },
        HadronPlugin {
            preview: hadron_preview,
            preferences: preferences.hadron,
        },
        physbox_multiscale::MultiscalePlugin {
            preferences: multiscale,
        },
    ))
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn(Camera2d);
    })
    .add_systems(Last, settings::persist);
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.add_systems(Update, capture::capture_preview);
        // Captures without animation must use identical physical states.
        if std::env::var_os("PHYSBOX_CAPTURE").is_some()
            && std::env::var_os("PHYSBOX_ANIMATED").is_none()
        {
            app.world_mut().resource_mut::<Time<Virtual>>().pause();
        }
    }
    #[cfg(target_arch = "wasm32")]
    app.add_systems(
        bevy_egui::EguiPrimaryContextPass,
        browser_ready.after(physbox_common::ui::ContentSet::Content),
    );
    app.run();
}

/// Remove the HTML loader after the first completed UI pass, once per launch.
#[cfg(target_arch = "wasm32")]
fn browser_ready(mut sent: Local<bool>, mut contexts: bevy_egui::EguiContexts) {
    if *sent || contexts.ctx_mut().is_err() {
        return;
    }
    if let Some(window) = web_sys::window()
        && let Ok(event) = web_sys::Event::new("physbox-ready")
        && window.dispatch_event(&event).is_ok()
    {
        *sent = true;
    }
}
