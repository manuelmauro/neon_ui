//! Spacing, touch-target sizes and the framed panel surfaces are drawn on.
//!
//! Sizes are in dp: Bevy's logical pixels, which are Android's dp and
//! iOS's and the web's pt (see `docs/adr/mobile-first-dp-layout.md`).

use bevy::prelude::*;

use super::themed;

/// Spacing on a 4 dp grid.
pub const SP_XS: Val = Val::Px(4.0);
pub const SP_SM: Val = Val::Px(8.0);
pub const SP_MD: Val = Val::Px(12.0);
pub const SP_LG: Val = Val::Px(16.0);
pub const SP_XL: Val = Val::Px(24.0);

/// The smallest touch target, in both directions: Android's 48 dp (iOS
/// asks for 44 pt).
pub const TARGET_MIN: f32 = 48.0;
/// A comfortable target, for primary actions and those near an edge.
pub const TARGET_COMFORT: f32 = 56.0;
/// The least space between two adjacent targets.
pub const TARGET_GAP: f32 = 8.0;

/// A framed translucent panel: hairline edges, a thick chrome top and a
/// faint glow, like the screens of a ship's console.
pub fn panel() -> impl Scene {
    let background = themed(|p| {
        BackgroundGradient::from(LinearGradient::to_bottom(vec![
            ColorStop::auto(p.surface),
            ColorStop::auto(p.surface_deep),
        ]))
    });
    let border = themed(|p| BorderColor {
        top: p.chrome,
        right: p.edge,
        bottom: p.edge,
        left: p.edge,
    });
    let glow =
        themed(|p| BoxShadow::new(p.glow_chrome.with_alpha(0.06), px(0), px(0), px(0), px(24)));
    bsn! {
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            padding: UiRect::all(px(16)),
            row_gap: px(10),
            border: UiRect::new(px(1), px(1), px(2), px(1)),
        }
        @{background}
        @{border}
        @{glow}
    }
}
