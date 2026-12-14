//! The framed panel surfaces are drawn on. Spacing and touch-target
//! tokens are the shared ones (`headless_ui::tokens`).

use bevy::prelude::*;

use super::themed;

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
