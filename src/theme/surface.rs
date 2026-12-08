//! Spacing and the framed panel surfaces are drawn on.

use bevy::prelude::*;

use super::themed;

pub const SP_XS: Val = Val::Px(4.0);
pub const SP_SM: Val = Val::Px(8.0);
pub const SP_MD: Val = Val::Px(16.0);
pub const SP_LG: Val = Val::Px(24.0);
pub const SP_XL: Val = Val::Px(32.0);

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
        themed(|p| BoxShadow::new(p.glow_chrome.with_alpha(0.06), px(0), px(0), px(0), px(40)));
    bsn! {
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            padding: UiRect::new(px(28), px(28), px(24), px(24)),
            row_gap: px(14),
            border: UiRect::new(px(1), px(1), px(3), px(1)),
        }
        @{background}
        @{border}
        @{glow}
    }
}
