//! Responsive layout: the [`WindowClass`] screens adapt to, and the
//! bounded fallback scale for windows narrower than the kit is laid out
//! for.
//!
//! The kit's sizes are real dp at `UiScale(1.0)` (see
//! `docs/adr/mobile-first-dp-layout.md`). Layouts take up the differences
//! between phones with flexible rows and columns, and switch arrangement
//! by [`WindowClass`] on tablets, foldables and in landscape. Only a
//! window under [`MIN_LAYOUT_WIDTH`] scales the UI down, and never below
//! [`MIN_FALLBACK_SCALE`]: past that, content scrolls.

use bevy::{prelude::*, ui::UiScale, window::PrimaryWindow};

/// The narrowest window, in dp, the kit and the screens built on it are
/// laid out for: the narrowest common phone.
pub const MIN_LAYOUT_WIDTH: f32 = 360.0;
/// The least the fallback scales the UI down: 48 dp targets stay over
/// 40 dp, and 12 sp text over 10 sp.
pub const MIN_FALLBACK_SCALE: f32 = 0.85;

/// The window's width class, as in Material 3: what arrangement a screen
/// should take. Kept up to date by [`ResponsivePlugin`].
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub enum WindowClass {
    /// Under 600 dp: phones in portrait. One column.
    #[default]
    Compact,
    /// 600 to 840 dp: small tablets, unfolded foldables, phones in
    /// landscape. Wider content, or two panes.
    Medium,
    /// 840 dp and over: tablets in landscape, desktops. Two panes.
    Expanded,
}

impl WindowClass {
    /// Where `Medium` starts, in dp.
    pub const MEDIUM: f32 = 600.0;
    /// Where `Expanded` starts, in dp.
    pub const EXPANDED: f32 = 840.0;

    /// The class of a window `width` dp wide.
    pub fn of_width(width: f32) -> Self {
        if width >= Self::EXPANDED {
            Self::Expanded
        } else if width >= Self::MEDIUM {
            Self::Medium
        } else {
            Self::Compact
        }
    }

    /// Whether there is room for two panes side by side.
    pub fn is_wide(self) -> bool {
        self >= Self::Medium
    }
}

/// The UI scale for a window `width` dp wide: 1 from
/// [`MIN_LAYOUT_WIDTH`] up, in proportion below it, and never under
/// [`MIN_FALLBACK_SCALE`].
pub fn fallback_scale(width: f32) -> f32 {
    if !(width.is_finite() && width > 0.0) {
        return 1.0;
    }
    (width / MIN_LAYOUT_WIDTH).clamp(MIN_FALLBACK_SCALE, 1.0)
}

/// Keeps `UiScale` at the [`fallback_scale`] and [`WindowClass`] in step
/// with the primary window. Part of a kit's plugin group; disable it
/// there if the game sets `UiScale` itself (and then keep `WindowClass`
/// up to date too, if it reads it).
pub struct ResponsivePlugin;

impl Plugin for ResponsivePlugin {
    fn build(&self, app: &mut App) {
        crate::schedule::add_phases(app);
        app.init_resource::<WindowClass>()
            .register_type::<WindowClass>()
            .add_systems(
                PreUpdate,
                follow_window.in_set(crate::schedule::UiPhase::Input),
            );
    }
}

fn follow_window(
    window: Single<&Window, (With<PrimaryWindow>, Changed<Window>)>,
    mut ui_scale: ResMut<UiScale>,
    mut class: ResMut<WindowClass>,
) {
    let width = window.width();
    let scale = fallback_scale(width);
    if ui_scale.0 != scale {
        ui_scale.0 = scale;
    }
    // Scaled down only under MIN_LAYOUT_WIDTH, where the class is compact
    // either way.
    class.set_if_neq(WindowClass::of_width(width));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_and_up_are_not_scaled() {
        assert_eq!(fallback_scale(360.0), 1.0);
        assert_eq!(fallback_scale(412.0), 1.0);
        assert_eq!(fallback_scale(1920.0), 1.0);
    }

    #[test]
    fn narrow_windows_scale_down_within_the_floor() {
        assert_eq!(fallback_scale(324.0), 0.9);
        assert_eq!(fallback_scale(200.0), MIN_FALLBACK_SCALE);
        assert_eq!(fallback_scale(0.0), 1.0);
        assert_eq!(fallback_scale(f32::NAN), 1.0);
    }

    #[test]
    fn width_classes_follow_material_breakpoints() {
        assert_eq!(WindowClass::of_width(412.0), WindowClass::Compact);
        assert_eq!(WindowClass::of_width(599.9), WindowClass::Compact);
        assert_eq!(WindowClass::of_width(600.0), WindowClass::Medium);
        assert_eq!(WindowClass::of_width(839.0), WindowClass::Medium);
        assert_eq!(WindowClass::of_width(840.0), WindowClass::Expanded);
        assert!(!WindowClass::Compact.is_wide());
        assert!(WindowClass::Medium.is_wide());
        assert!(WindowClass::Expanded.is_wide());
    }
}
