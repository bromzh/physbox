//! Atom tab: one metric object from electron shells down to quarks.
pub use physbox_atom::electrons;
mod model;
pub use physbox_nucleus::nuclide;
pub use physbox_nucleus::radii;
pub mod scale;
mod scene;
mod ui;

use bevy::{
    ecs::{schedule::common_conditions::resource_equals, system::SystemParam},
    prelude::*,
};
use bevy_egui::EguiPrimaryContextPass;
use model::Explorer;
pub use model::MultiscalePreferences;
use physbox_common::ui::{ContentSet, Tab};
/// Register an independent tab using neighboring crates' embeddable views.
#[derive(Default)]
pub struct MultiscalePlugin {
    pub preferences: MultiscalePreferences,
}
impl Plugin for MultiscalePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Explorer::new(self.preferences))
            .add_systems(Update, advance.run_if(resource_equals(Tab::Multiscale)))
            .add_systems(
                EguiPrimaryContextPass,
                ui::interface
                    .in_set(ContentSet::Content)
                    .run_if(resource_equals(Tab::Multiscale)),
            );
    }
}
/// Preferences snapshot for shared storage.
#[derive(SystemParam)]
pub struct MultiscaleSettings<'w> {
    explorer: Res<'w, Explorer>,
}
impl MultiscaleSettings<'_> {
    pub fn snapshot(&self) -> MultiscalePreferences {
        self.explorer.prefs
    }
}
fn advance(time: Res<Time>, mut explorer: ResMut<Explorer>) {
    explorer.tick(time.delta_secs_f64());
}
