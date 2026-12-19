//! [`NeonScroll`]: a column that scrolls by touch drag and by mouse wheel,
//! for content that may not fit: long screens, and any screen at a large
//! [`TextScale`](crate::theme::TextScale).
//!
//! The behaviour is the shared [`headless_ui::scroll`], re-exported here:
//! drags past [`DRAG_SLOP`](crate::grip::DRAG_SLOP) scroll instead of pressing the control they
//! started on, flings slow as native lists do, controls activate on a tap
//! ([`TapToActivate`]), and an edge pulled past glows (see
//! [`overscroll`](crate::overscroll)), in the palette's chrome.

use bevy::prelude::*;
pub use headless_ui::scroll::*;

/// A column whose content scrolls vertically when it overflows: by touch
/// drag, mouse wheel or trackpad. Give it a bounded height (a fixed one,
/// or `flex_grow` with `min_height: px(0)` in a column) for it to have
/// anything to scroll. A [`Scroll`] in the neon kit.
///
/// ```ignore
/// bsn! {
///     @NeonScroll
///     Node { flex_grow: 1., min_height: px(0) }
///     Children [ /* rows */ ]
/// }
/// ```
#[derive(SceneComponent, Clone, Default, Reflect)]
#[scene(NeonScrollProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonScroll;

/// Props of a [`NeonScroll`]; it has none of its own.
#[derive(Default)]
pub struct NeonScrollProps {}

impl NeonScroll {
    fn scene(_: NeonScrollProps) -> impl Scene {
        bsn! { @Scroll }
    }
}

pub(crate) struct ScrollPlugin;

impl Plugin for ScrollPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonScroll>();
    }
}
