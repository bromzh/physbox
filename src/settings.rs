//! Persist preferences without storing the quantum-system state.
//! Native builds replace the file atomically; browsers use localStorage.

use bevy::prelude::*;
use physbox_atom::{AtomPreferences, AtomSettings, Coloring, CurrentModel};
use physbox_common::workspace::{COLUMN_MAX, COLUMN_MIN, Dock, SavedLayout};
use physbox_common::{cloud::CloudDisplay, ui::Tab, viewport::Orbit};
use physbox_hadron::{HadronPreferences, HadronSettings};
use physbox_multiscale::{MultiscalePreferences, MultiscaleSettings};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::{fmt::Write, ops::RangeInclusive, str::FromStr};

/// Active tab and display preferences for every scene.
/// Wavefunctions, particle composition and current events are not persisted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Preferences {
    /// Interface language, independent of simulation state.
    pub locale: physbox_common::i18n::Locale,
    /// Tab to open on the next launch.
    pub tab: Tab,
    /// Atom model and camera preferences.
    pub atom: AtomPreferences,
    pub hadron: HadronPreferences,
    pub multiscale: MultiscalePreferences,
    pub menus: SavedLayout,
}
/// A pair of finite `x,y` numbers.
fn pair(data: &str) -> Option<[f32; 2]> {
    let (x, y) = data.split_once(',')?;
    let (x, y) = (x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?);
    (x.is_finite() && y.is_finite()).then_some([x, y])
}
/// Read panel layout keys; return `false` for other keys.
/// Keep reading legacy `menu.N` and `menu_position.N`; new keys are optional.
fn read_layout(layout: &mut SavedLayout, key: &str, data: &str) -> bool {
    let Some((field, i)) = key.split_once('.') else {
        return false;
    };
    if !matches!(
        field,
        "menu" | "menu_position" | "menu_collapsed" | "menu_size" | "menu_height" | "column"
    ) {
        return false;
    }
    let Ok(i) = i.parse::<usize>() else {
        return true;
    };
    if field == "column" {
        if let Some(widths) = layout.columns.get_mut(i)
            && let Some(value) = pair(data)
            && value.iter().all(|w| (COLUMN_MIN..=COLUMN_MAX).contains(w))
        {
            *widths = value;
        }
        return true;
    }
    let Some(state) = layout.panels.get_mut(i) else {
        return true;
    };
    match field {
        "menu" => {
            if let Some((dock, open)) = data.split_once(',') {
                state.dock = match dock {
                    "Left" => Dock::Left,
                    "Right" => Dock::Right,
                    "Floating" => Dock::Floating,
                    _ => state.dock,
                };
                flag(&mut state.open, open);
            }
        }
        "menu_position" => state.position = pair(data).or(state.position),
        "menu_collapsed" => flag(&mut state.collapsed, data),
        "menu_size" => {
            if let Some([w, h]) = pair(data)
                && (COLUMN_MIN..=4000.0).contains(&w)
                && (40.0..=4000.0).contains(&h)
            {
                state.size = Some([w, h]);
            }
        }
        _ => {
            if let Ok(h) = data.parse::<f32>()
                && (1.0..=4000.0).contains(&h)
            {
                state.height = Some(h);
            }
        }
    }
    true
}
/// Update a field only if its value is valid and within the UI range.
fn number<T: FromStr + PartialOrd>(field: &mut T, data: &str, range: RangeInclusive<T>) {
    if let Ok(value) = data.parse()
        && range.contains(&value)
    {
        *field = value;
    }
}

/// Read a boolean in the preferences file format.
fn flag(field: &mut bool, data: &str) {
    if let Ok(value) = data.parse() {
        *field = value;
    }
}

/// Shared camera and cloud format for hadron and nucleus scenes.
fn read_scene(key: &str, data: &str, orbit: &mut Orbit, cloud: &mut CloudDisplay, min_zoom: f32) {
    match key {
        "yaw" => number(&mut orbit.yaw, data, f32::MIN..=f32::MAX),
        "pitch" => number(
            &mut orbit.pitch,
            data,
            -std::f32::consts::FRAC_PI_2..=std::f32::consts::FRAC_PI_2,
        ),
        "zoom" => number(&mut orbit.zoom, data, min_zoom..=2.4),
        "point_size" => number(&mut cloud.point_size, data, 0.35..=2.4),
        "opacity" => number(&mut cloud.opacity, data, 0.04..=0.95),
        "shell_opacity" => number(&mut cloud.shell_opacity, data, 0.0..=0.55),
        "traces" => flag(&mut cloud.traces, data),
        _ => {}
    }
}

/// Append camera and cloud preferences with the tab prefix.
fn write_scene(text: &mut String, prefix: &str, orbit: Orbit, cloud: CloudDisplay) {
    let Orbit { yaw, pitch, zoom } = orbit;
    let CloudDisplay {
        point_size,
        opacity,
        shell_opacity,
        traces,
    } = cloud;
    write!(text,
        "{prefix}.yaw={yaw}\n{prefix}.pitch={pitch}\n{prefix}.zoom={zoom}\n{prefix}.point_size={point_size}\n{prefix}.opacity={opacity}\n{prefix}.shell_opacity={shell_opacity}\n{prefix}.traces={traces}\n"
    ).unwrap();
}

impl Preferences {
    /// Read key/value pairs, preserving legacy atom keys and the active tab.
    pub fn parse(text: &str) -> Self {
        let mut value = Self::default();
        for line in text.lines() {
            let Some((key, data)) = line.split_once('=') else {
                continue;
            };
            let (key, data) = (key.trim(), data.trim());
            if read_layout(&mut value.menus, key, data) {
                continue;
            }
            let atom = &mut value.atom;
            match key {
                "locale" => value.locale = physbox_common::i18n::Locale::parse(data),
                "tab" => match data {
                    "atom" => value.tab = Tab::Atom,
                    "hadron" | "proton" => value.tab = Tab::Hadron,
                    "nucleus" => value.tab = Tab::Multiscale,
                    "multiscale" => value.tab = Tab::Multiscale,
                    _ => {}
                },
                "atom.time_speed" => number(&mut atom.time_speed, data, 0.25..=4.0),
                "vacuum" => flag(&mut atom.vacuum, data),
                "auto_fit" => flag(&mut atom.auto_fit, data),
                "zoom" => number(&mut atom.zoom, data, 0.5..=5.0),
                "camera_extent" => number(&mut atom.camera_extent, data, 1.0..=4096.0),
                "atom.yaw" => number(&mut atom.yaw, data, f32::MIN..=f32::MAX),
                "atom.pitch" => number(
                    &mut atom.pitch,
                    data,
                    -std::f32::consts::FRAC_PI_2..=std::f32::consts::FRAC_PI_2,
                ),
                "atom.current" => match data {
                    "schrodinger" => atom.current = CurrentModel::Schrodinger,
                    "pauli" => atom.current = CurrentModel::Pauli,
                    _ => {}
                },
                "atom.spin" if data == "-1" => atom.spin = -1,
                "atom.spin" if data == "1" => atom.spin = 1,
                "atom.count" => number(&mut atom.count, data, 3_000..=40_000),
                "atom.point_size" => number(&mut atom.point_size, data, 0.35..=3.5),
                "atom.opacity" => number(&mut atom.opacity, data, 0.02..=1.0),
                "atom.coloring" => match data {
                    "phase" => atom.coloring = Coloring::Phase,
                    "density" => atom.coloring = Coloring::Density,
                    "current" => atom.coloring = Coloring::Current,
                    _ => {}
                },
                "atom.flow" => flag(&mut atom.flow, data),
                "atom.trails" => flag(&mut atom.trails, data),
                "atom.arrows" => flag(&mut atom.arrows, data),
                "atom.cutaway" => flag(&mut atom.cutaway, data),
                "atom.orbital_forms" => flag(&mut atom.orbital_forms, data),
                "atom.forms_shell" => number(&mut atom.forms_shell, data, 1..=5),

                "multiscale.auto_points" => flag(&mut value.multiscale.auto_points, data),
                "multiscale.point_multiplier" => {
                    number(&mut value.multiscale.point_multiplier, data, 0.25..=4.0)
                }

                "multiscale.log_span" => number(
                    &mut value.multiscale.log_span,
                    data,
                    physbox_multiscale::scale::MIN_LOG..=physbox_multiscale::scale::MAX_LOG,
                ),
                "multiscale.z" => number(&mut value.multiscale.nuclide.z, data, 1..=18),
                "multiscale.a" => number(&mut value.multiscale.nuclide.a, data, 1..=40),
                "multiscale.selected" => number(&mut value.multiscale.selected, data, 0..=39),
                "multiscale.highlighted" => flag(&mut value.multiscale.highlighted, data),
                "multiscale.pauli_current" => flag(&mut value.multiscale.pauli_current, data),
                "multiscale.spin_up" => flag(&mut value.multiscale.spin_up, data),
                "multiscale.orbital_mask" => {
                    number(&mut value.multiscale.orbital_mask, data, 0..=511)
                }
                "multiscale.time_speed" => {
                    number(&mut value.multiscale.time_speed, data, 0.05..=4.0)
                }
                "multiscale.pion_shell_opacity" => {
                    number(&mut value.multiscale.pion_shell_opacity, data, 0.0..=1.0)
                }
                "multiscale.pions" => flag(&mut value.multiscale.pions, data),
                "multiscale.p_shell" => flag(&mut value.multiscale.p_shell, data),
                "multiscale.background_opacity" => {
                    number(&mut value.multiscale.background_opacity, data, 0.0..=1.0)
                }
                "multiscale.exposure" => number(&mut value.multiscale.exposure.0, data, 0.0..=1.0),
                "hadron.brightness" => number(&mut value.hadron.brightness, data, 0.1..=2.0),
                "hadron.auto_fit" => flag(&mut value.hadron.auto_fit, data),
                "hadron.pause_on_decay" => flag(&mut value.hadron.pause_on_decay, data),
                "hadron.auto_decay" => flag(&mut value.hadron.auto_decay, data),
                "hadron.exit_policy" => {
                    value.hadron.exit_policy = match data {
                        "all" => physbox_hadron::ExitPolicy::All,
                        "nobody" => physbox_hadron::ExitPolicy::Nobody,
                        _ => physbox_hadron::ExitPolicy::Stable,
                    };
                }
                "hadron.exit_delay" => number(&mut value.hadron.exit_delay, data, 0.0..=120.0),
                "hadron.auto_time_seconds" => {
                    number(&mut value.hadron.auto_time_seconds, data, 5.0..=15.0)
                }
                "hadron.time_log_rate" => {
                    number(&mut value.hadron.time_log_rate, data, -30.0..=4.0)
                }
                "hadron.time_speed" => number(&mut value.hadron.time_speed, data, 0.25..=4.0),
                "hadron.exposure" => number(&mut value.hadron.exposure.0, data, 0.0..=1.0),
                "multiscale.envelope_opacity" => {
                    number(&mut value.multiscale.envelope_opacity, data, 0.0..=0.55)
                }
                "multiscale.core" => flag(&mut value.multiscale.core, data),
                "multiscale.valence" => flag(&mut value.multiscale.valence, data),
                "multiscale.quarks" => flag(&mut value.multiscale.quarks, data),
                "hadron.picker_transparency" => {
                    number(&mut value.hadron.picker_transparency, data, 0.0..=90.0)
                }
                _ => {
                    if let Some(key) = key.strip_prefix("multiscale.") {
                        read_scene(
                            key,
                            data,
                            &mut value.multiscale.camera,
                            &mut value.multiscale.display,
                            0.01,
                        );
                    } else if let Some(key) = key.strip_prefix("hadron.") {
                        read_scene(
                            key,
                            data,
                            &mut value.hadron.camera,
                            &mut value.hadron.cloud,
                            0.19,
                        );
                    }
                }
            }
        }
        if !value.multiscale.nuclide.valid() {
            value.multiscale.nuclide = Default::default();
        }
        value.multiscale.selected = value
            .multiscale
            .selected
            .min(value.multiscale.nuclide.a as usize - 1);
        value
    }

    /// Serialize the same format for disk and browser storage.
    fn encode(self) -> String {
        let tab = match self.tab {
            Tab::Atom => "atom",
            Tab::Hadron => "hadron",
            Tab::Multiscale => "multiscale",
        };
        let AtomPreferences {
            vacuum,
            time_speed,
            auto_fit,
            zoom,
            camera_extent,
            yaw,
            pitch,
            current,
            spin,
            count,
            point_size,
            opacity,
            coloring,
            flow,
            trails,
            arrows,
            cutaway,
            orbital_forms,
            forms_shell,
        } = self.atom;
        let current = match current {
            CurrentModel::Schrodinger => "schrodinger",
            CurrentModel::Pauli => "pauli",
        };
        let coloring = match coloring {
            Coloring::Phase => "phase",
            Coloring::Density => "density",
            Coloring::Current => "current",
        };
        let mut text = format!(
            "vacuum={vacuum}\nauto_fit={auto_fit}\nzoom={zoom}\ncamera_extent={camera_extent}\ntab={tab}\n\
             atom.yaw={yaw}\natom.pitch={pitch}\natom.current={current}\natom.spin={spin}\natom.count={count}\n\
             atom.point_size={point_size}\natom.opacity={opacity}\natom.coloring={coloring}\n\
             atom.flow={flow}\natom.trails={trails}\natom.arrows={arrows}\natom.cutaway={cutaway}\n\
             atom.orbital_forms={orbital_forms}\natom.forms_shell={forms_shell}\n",
        );
        writeln!(text, "locale={}", self.locale.code()).unwrap();
        writeln!(text, "atom.time_speed={time_speed}").unwrap();
        for (i, state) in self.menus.panels.iter().enumerate() {
            writeln!(text, "menu.{i}={:?},{}", state.dock, state.open).unwrap();
            writeln!(text, "menu_collapsed.{i}={}", state.collapsed).unwrap();
            if let Some([x, y]) = state.position {
                writeln!(text, "menu_position.{i}={x},{y}").unwrap();
            }
            if let Some([w, h]) = state.size {
                writeln!(text, "menu_size.{i}={w},{h}").unwrap();
            }
            if let Some(h) = state.height {
                writeln!(text, "menu_height.{i}={h}").unwrap();
            }
        }
        for (i, [left, right]) in self.menus.columns.iter().enumerate() {
            writeln!(text, "column.{i}={left},{right}").unwrap();
        }
        writeln!(
            text,
            "hadron.exit_policy={}",
            match self.hadron.exit_policy {
                physbox_hadron::ExitPolicy::All => "all",
                physbox_hadron::ExitPolicy::Stable => "stable",
                physbox_hadron::ExitPolicy::Nobody => "nobody",
            }
        )
        .unwrap();
        writeln!(text, "hadron.exit_delay={}", self.hadron.exit_delay).unwrap();
        writeln!(text, "hadron.brightness={}", self.hadron.brightness).unwrap();
        writeln!(text, "hadron.auto_decay={}", self.hadron.auto_decay).unwrap();
        writeln!(text, "hadron.auto_fit={}", self.hadron.auto_fit).unwrap();
        writeln!(text, "hadron.pause_on_decay={}", self.hadron.pause_on_decay).unwrap();
        writeln!(text, "hadron.time_log_rate={}", self.hadron.time_log_rate).unwrap();
        writeln!(
            text,
            "hadron.auto_time_seconds={}",
            self.hadron.auto_time_seconds
        )
        .unwrap();
        write_scene(&mut text, "hadron", self.hadron.camera, self.hadron.cloud);
        writeln!(text, "hadron.time_speed={}", self.hadron.time_speed).unwrap();
        writeln!(text, "hadron.exposure={}", self.hadron.exposure.0).unwrap();
        let multi = self.multiscale;
        writeln!(
            text,
            "multiscale.pauli_current={}\nmultiscale.spin_up={}",
            multi.pauli_current, multi.spin_up
        )
        .unwrap();
        writeln!(text, "multiscale.auto_points={}", multi.auto_points).unwrap();
        writeln!(
            text,
            "multiscale.point_multiplier={}",
            multi.point_multiplier
        )
        .unwrap();
        writeln!(text, "multiscale.orbital_mask={}", multi.orbital_mask).unwrap();
        writeln!(text, "multiscale.time_speed={}", multi.time_speed).unwrap();
        writeln!(
            text,
            "multiscale.pion_shell_opacity={}",
            multi.pion_shell_opacity
        )
        .unwrap();
        writeln!(text, "multiscale.pions={}", multi.pions).unwrap();
        writeln!(text,"multiscale.highlighted={}\nmultiscale.p_shell={}\nmultiscale.background_opacity={}\nmultiscale.exposure={}",multi.highlighted,multi.p_shell,multi.background_opacity,multi.exposure.0).unwrap();
        write_scene(&mut text, "multiscale", multi.camera, multi.display);
        writeln!(text,"multiscale.log_span={}\nmultiscale.z={}\nmultiscale.a={}\nmultiscale.selected={}\nmultiscale.envelope_opacity={}\nmultiscale.core={}\nmultiscale.valence={}\nmultiscale.quarks={}",multi.log_span,multi.nuclide.z,multi.nuclide.a,multi.selected,multi.envelope_opacity,multi.core,multi.valence,multi.quarks).unwrap();
        writeln!(
            text,
            "hadron.picker_transparency={}",
            self.hadron.picker_transparency
        )
        .unwrap();
        text
    }
}

/// File preferences backend for the desktop application.
#[cfg(not(target_arch = "wasm32"))]
struct Storage(PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl Storage {
    /// Return the normal-launch preferences path.
    fn open() -> Option<Self> {
        if std::env::var_os("PHYSBOX_CAPTURE").is_some() {
            return None;
        }
        let path = std::env::var_os("PHYSBOX_SETTINGS")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| {
                        std::env::var_os("HOME")
                            .map(PathBuf::from)
                            .unwrap_or_else(std::env::temp_dir)
                            .join(".config")
                    })
                    .join("Physbox")
                    .join("settings.conf")
            });
        Some(Self(path))
    }

    /// Read the file if preferences have already been saved.
    fn read(&self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }

    /// Replace the file with an atomic rename in the same directory.
    fn write(&self, prefs: Preferences) -> std::io::Result<()> {
        if let Some(parent) = self.0.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = self.0.with_extension("tmp");
        std::fs::write(&temporary, prefs.encode())?;
        std::fs::rename(temporary, &self.0)
    }
}

/// Browser preferences backend isolated by origin.
#[cfg(target_arch = "wasm32")]
struct Storage;

#[cfg(target_arch = "wasm32")]
impl Storage {
    const KEY: &str = "physbox.settings";

    /// Browser privacy settings may make storage unavailable.
    fn browser_storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    /// Enable persistence only when localStorage is available.
    fn open() -> Option<Self> {
        Self::browser_storage().map(|_| Self)
    }

    /// Load preferences for the current origin.
    fn read(&self) -> Option<String> {
        Self::browser_storage()?.get_item(Self::KEY).ok().flatten()
    }

    /// Write preferences through the browser API.
    fn write(&self, prefs: Preferences) -> Result<(), &'static str> {
        Self::browser_storage()
            .ok_or(physbox_common::tr!("localStorage is unavailable"))?
            .set_item(Self::KEY, &prefs.encode())
            .map_err(|_| physbox_common::tr!("the browser rejected the localStorage write"))
    }
}

/// Persistence state: backend, last write and pending changes.
#[derive(Resource)]
pub struct SettingsStore {
    storage: Option<Storage>,
    /// Last successfully persisted values.
    saved: Preferences,
    /// Latest observed values awaiting persistence.
    pending: Preferences,
    /// Time of the last change on Bevy's real clock, in seconds.
    changed_at: f64,
    /// Avoid repeating the same error every frame.
    failed: bool,
}
impl SettingsStore {
    /// Connect the platform backend and load preferences.
    pub fn load() -> (Preferences, Self) {
        let storage = Storage::open();
        let prefs = storage
            .as_ref()
            .and_then(Storage::read)
            .map(|s| Preferences::parse(&s))
            .unwrap_or_default();
        (
            prefs,
            Self {
                storage,
                saved: prefs,
                pending: prefs,
                changed_at: 0.0,
                failed: false,
            },
        )
    }
}
/// Save browser changes at the end of the frame so they survive reloads.
/// Coalesce disk changes for 350 ms and flush immediately on exit.
/// Use Bevy's real clock so persistence works while physics is paused.
pub fn persist(
    mut store: ResMut<SettingsStore>,
    mut atom: AtomSettings,
    (hadron, multiscale): (HadronSettings, MultiscaleSettings),
    tab: Res<Tab>,
    menus: Option<Res<physbox_common::workspace::MenuLayout>>,
    time: Res<Time<Real>>,
    mut exit: MessageReader<AppExit>,
) {
    let store = &mut *store;
    let Some(storage) = &store.storage else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let current = Preferences {
        locale: physbox_common::i18n::locale(),
        tab: *tab,
        atom: atom.snapshot(),
        hadron: hadron.snapshot(),
        multiscale: multiscale.snapshot(),
        menus: menus.map_or(store.pending.menus, |m| m.snapshot()),
    };
    if current != store.pending {
        store.pending = current;
        store.changed_at = now;
        store.failed = false;
    }
    let closing = exit.read().next().is_some();
    let browser_ready = cfg!(target_arch = "wasm32") && !store.failed;
    if current != store.saved && (closing || browser_ready || now - store.changed_at >= 0.35) {
        match storage.write(current) {
            Ok(()) => {
                store.saved = current;
                store.failed = false;
            }
            Err(error) => {
                if !store.failed {
                    atom.note(physbox_common::tr_format!(
                        "Could not save preferences: {error}"
                    ));
                }
                store.failed = true;
                store.changed_at = now;
            }
        }
    }
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #[test]
    fn locale_round_trips_and_old_preferences_default_to_english() {
        use physbox_common::i18n::Locale;
        for locale in [Locale::English, Locale::Russian] {
            let preferences = super::Preferences {
                locale,
                ..Default::default()
            };
            assert_eq!(
                super::Preferences::parse(&preferences.encode()).locale,
                locale
            );
        }
        assert_eq!(
            super::Preferences::parse("vacuum=false").locale,
            Locale::English
        );
        assert_eq!(
            super::Preferences::parse("locale=invalid").locale,
            Locale::English
        );
    }
    #[test]
    fn argon_current_and_full_orbital_mask_round_trip() {
        let p = Preferences::parse(
            "tab=multiscale\nmultiscale.z=18\nmultiscale.a=40\nmultiscale.orbital_mask=511\nmultiscale.pauli_current=false\nmultiscale.spin_up=false",
        );
        assert_eq!(p.multiscale.nuclide.z, 18);
        assert_eq!(p.multiscale.nuclide.a, 40);
        assert_eq!(p.multiscale.orbital_mask, 511);
        assert!(!p.multiscale.pauli_current);
        assert!(!p.multiscale.spin_up);
        assert_eq!(Preferences::parse(&p.encode()), p);
    }
    #[test]
    fn menu_layout_and_speeds_survive_round_trip_and_legacy_nucleus_maps_to_atom() {
        let prefs = Preferences::parse(
            "tab=nucleus\nmenu.3=Right,true\nmenu_position.3=442.5,150\nmenu.999=Left,true\nmenu_position.0=NaN,0\natom.time_speed=2\nhadron.time_speed=0.5",
        );
        assert_eq!(prefs.tab, Tab::Multiscale);
        assert_eq!(prefs.menus.panels[3].dock, Dock::Right);
        assert_eq!(prefs.menus.panels[3].position, Some([442.5, 150.0]));
        assert_eq!(prefs.menus.panels[0].position, None);
        assert_eq!(Preferences::parse(&prefs.encode()), prefs);
        assert!(!prefs.encode().contains("nucleus."));
    }

    #[test]
    fn panel_sizes_collapse_and_column_widths_round_trip_and_legacy_layout_still_reads() {
        // Legacy file before layout changes: docking, visibility and position only.
        let legacy =
            Preferences::parse("menu.5=Left,true\nmenu_position.2=400,120\nmenu.6=Floating,true");
        let defaults = SavedLayout::default();
        assert_eq!(legacy.menus.panels[5].dock, Dock::Left);
        assert_eq!(legacy.menus.panels[2].position, Some([400.0, 120.0]));
        assert_eq!(legacy.menus.columns, defaults.columns);
        assert!(
            legacy.menus.panels[6].collapsed,
            "Debug params is collapsed by default"
        );
        assert!(!legacy.menus.panels[5].collapsed);
        assert_eq!(legacy.menus.panels[5].size, None);
        let prefs = Preferences::parse(
            "column.2=420,260\nmenu_collapsed.4=true\nmenu_size.13=380,420\nmenu_height.0=150\n\
             column.1=9999,260\nmenu_size.1=NaN,3\nmenu_height.3=-5\ncolumn.7=300,300\nmenu_collapsed.99=true",
        );
        assert_eq!(prefs.menus.columns[2], [420.0, 260.0]);
        assert_eq!(prefs.menus.columns[1], defaults.columns[1]);
        assert!(prefs.menus.panels[4].collapsed);
        assert_eq!(prefs.menus.panels[13].size, Some([380.0, 420.0]));
        assert_eq!(prefs.menus.panels[0].height, Some(150.0));
        assert_eq!(prefs.menus.panels[1].size, None);
        assert_eq!(prefs.menus.panels[3].height, None);
        assert_eq!(Preferences::parse(&prefs.encode()), prefs);
    }

    #[test]
    fn obsolete_track_preferences_do_not_override_or_persist_in_point_mode() {
        let prefs = super::Preferences::parse(
            "nucleus.tracks=true\nnucleus.track_multiplier=4\nmultiscale.nuclear_tracks=true\nmultiscale.track_multiplier=0.25\nnucleus.point_multiplier=1.5\nmultiscale.point_multiplier=2\nmultiscale.exposure=0.5",
        );
        assert_eq!(prefs.multiscale.point_multiplier, 2.0);
        assert_eq!(prefs.multiscale.exposure.0, 0.5);
        let saved = prefs.encode();
        assert!(!saved.contains("tracks="));
        assert!(!saved.contains("track_multiplier="));
        assert_eq!(super::Preferences::parse(&saved), prefs);
    }

    use super::*;
    #[test]
    fn obsolete_hadron_envelope_is_ignored_without_changing_the_shared_shell() {
        let prefs = Preferences::parse(
            "hadron.shell_opacity=0.31\nhadron.envelope_opacity=0.5\nhadron.opacity=0.7",
        );
        assert_eq!(prefs.hadron.cloud.shell_opacity, 0.31);
        assert_eq!(prefs.hadron.cloud.opacity, 0.7);
        let encoded = prefs.encode();
        assert!(!encoded.contains("hadron.envelope_opacity"));
        assert_eq!(Preferences::parse(&encoded).hadron, prefs.hadron);
    }
    /// Verify immediate flushing on exit before the debounce interval expires.
    #[test]
    fn exit_flushes_latest_preferences_before_debounce() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("physbox-exit-{}-{unique}", std::process::id()));
        let path = dir.join("settings.conf");
        let prefs = Preferences::default();
        let store = SettingsStore {
            storage: Some(Storage(path.clone())),
            saved: prefs,
            pending: prefs,
            changed_at: 0.0,
            failed: false,
        };
        let mut app = App::new();
        app.add_message::<AppExit>();
        let atom = AtomPreferences {
            vacuum: false,
            auto_fit: true,
            zoom: 2.25,
            camera_extent: 64.0,
            ..Default::default()
        };
        let hadron = HadronPreferences {
            exposure: physbox_common::exposure::Exposure(0.83),
            ..Default::default()
        };

        let multiscale = MultiscalePreferences {
            nuclide: physbox_multiscale::nuclide::Nuclide { z: 5, a: 11 },
            exposure: physbox_common::exposure::Exposure(0.66),
            highlighted: true,
            selected: 3,
            background_opacity: 0.35,
            ..Default::default()
        };
        app.add_plugins((
            physbox_atom::AtomPlugin {
                preferences: atom,
                ..Default::default()
            },
            physbox_hadron::HadronPlugin {
                preferences: hadron,
                ..Default::default()
            },
            physbox_multiscale::MultiscalePlugin {
                preferences: multiscale,
            },
        ));
        app.init_resource::<Tab>().init_resource::<Time>();
        app.insert_resource(store)
            .insert_resource(Time::<Real>::default())
            .add_systems(Last, persist);
        app.update();
        assert!(!path.exists());
        app.insert_resource(Tab::Hadron);
        app.world_mut().write_message(AppExit::Success);
        app.update();
        assert_eq!(
            Preferences::parse(&std::fs::read_to_string(&path).unwrap()),
            Preferences {
                tab: Tab::Hadron,
                locale: Default::default(),
                atom,
                hadron,
                multiscale,
                menus: Default::default(),
            }
        );
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    /// Verify safe loading of unknown keys, NaN and invalid zoom.
    #[test]
    fn invalid_settings_never_produce_nan_or_invalid_zoom() {
        let p = Preferences::parse(
            "vacuum=false\nzoom=NaN\ncamera_extent=-2\ntab=invalid\nunknown=ok\nnucleus.envelope_opacity=NaN\nnucleus.envelope_opacity=0.8",
        );
        assert_eq!(p.tab, Tab::Atom);
        assert!(!p.atom.vacuum);
        assert_eq!(p.atom.zoom, 1.0);
        assert_eq!(p.atom.camera_extent, 16.0);
        assert_eq!(
            Preferences::parse("multiscale.nucleus=false").multiscale,
            MultiscalePreferences::default()
        );
        let multi = Preferences::parse(
            "tab=multiscale\nmultiscale.log_span=NaN\nmultiscale.z=2\nmultiscale.a=1\nmultiscale.selected=12",
        );
        assert_eq!(multi.tab, Tab::Multiscale);
        assert_eq!(multi.multiscale.nuclide, Default::default());
        assert!(multi.multiscale.selected < multi.multiscale.nuclide.a as usize);
        assert!(multi.multiscale.log_span.is_finite());
    }
    /// Verify repeated atomic writes, round-trip values and temporary-file cleanup.
    #[test]
    fn settings_round_trip_and_replace_existing_file() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("physbox-prefs-{}-{unique}", std::process::id()));
        let path = dir.join("settings.conf");
        let storage = Storage(path.clone());
        storage.write(Preferences::default()).unwrap();
        let p = Preferences {
            locale: physbox_common::i18n::Locale::Russian,
            menus: Default::default(),
            tab: Tab::Hadron,
            atom: AtomPreferences {
                time_speed: 2.0,
                vacuum: false,
                auto_fit: true,
                zoom: 2.75,
                camera_extent: 64.0,
                yaw: 2.67,
                pitch: -0.48,
                current: CurrentModel::Pauli,
                spin: -1,
                count: 14_123,
                point_size: 1.71,
                opacity: 0.54,
                coloring: Coloring::Current,
                flow: false,
                trails: false,
                arrows: true,
                cutaway: true,
                orbital_forms: true,
                forms_shell: 5,
            },
            hadron: HadronPreferences {
                time_speed: 0.5,
                brightness: 0.8,
                auto_decay: true,
                auto_fit: true,
                pause_on_decay: true,
                time_log_rate: -8.0,
                auto_time_seconds: 12.5,
                exit_policy: physbox_hadron::ExitPolicy::Nobody,
                exit_delay: 17.0,
                camera: Orbit {
                    yaw: -1.31,
                    pitch: 0.14,
                    zoom: 0.24,
                },
                cloud: CloudDisplay {
                    point_size: 2.1,
                    opacity: 0.91,
                    shell_opacity: 0.0,
                    traces: false,
                },
                picker_transparency: 27.0,
                exposure: physbox_common::exposure::Exposure(0.9),
            },

            multiscale: MultiscalePreferences {
                log_span: -14.7,
                nuclide: physbox_multiscale::nuclide::Nuclide { z: 3, a: 11 },
                selected: 8,
                highlighted: true,
                background_opacity: 0.42,
                exposure: physbox_common::exposure::Exposure(0.3),
                p_shell: false,
                pions: false,
                point_multiplier: 1.8,
                auto_points: true,
                pion_shell_opacity: 0.63,
                orbital_mask: 20,
                time_speed: 2.75,
                envelope_opacity: 0.31,
                core: false,
                quarks: false,
                ..Default::default()
            },
        };
        storage.write(p).unwrap();
        assert_eq!(
            Preferences::parse(&std::fs::read_to_string(&path).unwrap()),
            p
        );
        assert!(!path.with_extension("tmp").exists());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
