//! [`PastelScroll`]: a column that scrolls by touch drag and by mouse
//! wheel. The behaviour is the shared [`headless_ui::scroll`], re-exported
//! here; an edge pulled past glows in the palette's chrome.

use bevy::prelude::*;
pub use headless_ui::scroll::*;

/// A column whose content scrolls vertically when it overflows. Give it a
/// bounded height for it to have anything to scroll. A [`Scroll`] in the
/// pastel kit.
#[derive(SceneComponent, Clone, Default, Reflect)]
#[scene(PastelScrollProps)]
#[reflect(Component, Clone, Default)]
pub struct PastelScroll;

/// Props of a [`PastelScroll`]; it has none of its own.
#[derive(Default)]
pub struct PastelScrollProps {}

impl PastelScroll {
    fn scene(_: PastelScrollProps) -> impl Scene {
        bsn! { @Scroll }
    }
}
