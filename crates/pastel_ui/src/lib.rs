//! A pastel paper UI kit for Bevy games: soft washes of lavender, mint and
//! rose on cream paper, calligraphy, and printed patterns.
//!
//! It is neon_ui's sibling: both are drawn over the same headless core
//! (`headless_ui`), so they behave alike to the finger, the mouse, the
//! keyboard and the screen reader, and differ only in how they look.
//! The shared parts are re-exported here under the same names neon_ui
//! uses: [`headless`], [`anim`], [`focus`], [`layout`], [`overscroll`],
//! [`safe_area`] and [`scroll`].
//!
//! - [`theme`]: the [`Palette`](theme::Palette) of roles (chrome, pointer,
//!   forward, each as an ink and a wash), the faces (a flourished script
//!   for titles, a handwriting script for labels, a rounded sans for
//!   reading), the shared mobile-first tokens, paper and cards.
//! - [`pattern`]: seamless [`Pattern`](pattern::Pattern)s drawn at start-up
//!   (dots, gingham, stripes, graph paper, waves, rings, sprinkles, paper
//!   grain), printed on looks and nodes inside their rounded corners.
//! - [`calligraphy`]: ornaments written with a broad nib (a divider, a
//!   brushed underline, a curl).
//! - [`skin`]: [`Skin`](skin::Skin)s of paper that lifts, tilts and washes
//!   with colour under the pointer, and settles when pressed.
//! - [`controls`]: buttons, checkboxes, choices, steppers and pagers.
//! - [`containers`]: screen roots, headings, dividers, washi tape and
//!   modal cards.
//!
//! The kit is mobile first, like neon_ui: sizes are in dp, controls are at
//! least 48 dp both ways, text follows the player's text size, and the
//! palette's text meets 4.5:1 and its inks 3:1. Add [`PastelUiPlugins`].

use bevy::{
    app::{PluginGroup, PluginGroupBuilder},
    asset::embedded_asset,
    input_focus::tab_navigation::TabNavigationPlugin,
    picking::cursor::CursorIconPlugin,
    prelude::*,
};
pub use headless_ui::{
    ResponsivePlugin, anim, export_android_safe_area, focus, grip, headless, layout, overscroll,
    popup, safe_area,
};

pub mod calligraphy;
pub mod containers;
pub mod controls;
pub mod pattern;
pub mod scroll;
pub mod skin;
pub mod theme;

/// The kit, the Bevy plugins it needs that `DefaultPlugins` leaves out (tab
/// navigation and cursor icons), and [`ResponsivePlugin`]. Disable those
/// that another plugin group adds too (`bevy_feathers`' does).
pub struct PastelUiPlugins;

impl PluginGroup for PastelUiPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(TabNavigationPlugin)
            .add(CursorIconPlugin)
            .add(PastelUiPlugin)
            .add(ResponsivePlugin)
    }
}

/// The kit alone: palette, fonts, patterns, ornaments, skins and controls,
/// over the shared headless core. Usually added through
/// [`PastelUiPlugins`].
pub struct PastelUiPlugin;

impl Plugin for PastelUiPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "fonts/Nunito.ttf");
        embedded_asset!(app, "fonts/DancingScript.ttf");
        embedded_asset!(app, "fonts/GreatVibes-Regular.ttf");
        app.add_plugins((
            headless_ui::HeadlessUiPlugin,
            theme::ThemePlugin,
            pattern::PatternPlugin,
            calligraphy::CalligraphyPlugin,
            skin::SkinPlugin,
            controls::ControlsPlugin,
        ))
        .register_type::<scroll::PastelScroll>()
        .register_type::<containers::PastelModal>();
    }
}
