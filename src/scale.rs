//! Scales the UI uniformly with the window, so that `Val::Px` values
//! authored for a reference size keep their proportions on any screen.

use bevy::{prelude::*, ui::UiScale, window::PrimaryWindow};

/// Scales the UI uniformly so that the reference size fits the window: the
/// largest `UiScale` at which it does. Part of [`crate::NeonUiPlugins`];
/// disable it there if the game sets `UiScale` itself.
pub struct ScaleToFitPlugin {
    /// The window size, in logical pixels, that the UI's `Val::Px` values
    /// are authored for.
    pub reference_size: Vec2,
}

impl Plugin for ScaleToFitPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ReferenceSize(self.reference_size))
            .add_systems(Update, fit_ui_scale);
    }
}

/// The window size the UI is authored for.
#[derive(Resource, Clone, Copy)]
struct ReferenceSize(Vec2);

/// The largest scale at which the reference size fits in the window.
fn scale_to_fit(window: Vec2, reference: Vec2) -> f32 {
    (window / reference).min_element()
}

/// Keeps the UI scale in sync with the window size.
fn fit_ui_scale(
    reference: Res<ReferenceSize>,
    mut ui_scale: ResMut<UiScale>,
    window: Single<&Window, (With<PrimaryWindow>, Changed<Window>)>,
) {
    let scale = scale_to_fit(window.size(), reference.0);
    if ui_scale.0 != scale {
        ui_scale.0 = scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tighter_side_sets_the_scale() {
        let reference = Vec2::new(720.0, 1280.0);
        assert_eq!(scale_to_fit(reference, reference), 1.0);
        // A wide desktop window: the height limits the scale.
        assert_eq!(scale_to_fit(Vec2::new(1920.0, 640.0), reference), 0.5);
        // A narrow phone: the width does.
        assert_eq!(scale_to_fit(Vec2::new(360.0, 1280.0), reference), 0.5);
    }
}
