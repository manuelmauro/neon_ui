//! A neon-over-deep-space UI kit for Bevy games.
//!
//! - [`theme`]: the palette, typography, spacing and panels.
//! - [`skin`]: the animated [`Skin`](skin::Skin)s of interactive widgets
//!   (with a fix for quick taps that would leave buttons stuck pressed).
//! - [`controls`]: buttons, checkboxes, pagers, steppers, choices and
//!   dropdowns, as scene components with props.
//! - [`headless`]: the behaviour of steppers, pagers, carousels and dropdowns,
//!   without a look, for widgets Bevy's headless `bevy_ui_widgets` lacks;
//!   [`OpenDropdowns`](headless::OpenDropdowns) lets a game's Back close
//!   an open dropdown first.
//! - [`containers`]: screen roots and modal panels.
//! - [`scroll`]: [`NeonScroll`](scroll::NeonScroll), a column that scrolls
//!   by touch drag and wheel, its controls activating on a tap.
//! - [`chart`]: 2D charts (lines, steps, markers over scaled axes).
//! - [`display`]: bars, meters, stat tiles, step dots and tables, which show
//!   values.
//! - [`focus`]: focus rings for keyboard navigation.
//! - [`safe_area`]: keeps screen roots clear of notches and rounded corners
//!   on phones.
//! - [`layout`]: the [`WindowClass`](layout::WindowClass) screens adapt
//!   to, and a bounded fallback scale for very narrow windows.
//!
//! The kit is mobile first: every size is in real dp (Bevy's logical
//! pixels) at `UiScale(1.0)`, interactive controls are at least
//! [`theme::TARGET_MIN`] in both directions, and the type tokens follow
//! the player's [`theme::TextScale`]. See
//! `docs/adr/mobile-first-dp-layout.md`.
//!
//! Add [`NeonUiPlugins`]. Insert a
//! [`theme::Palette`] and [`theme::Fonts`] of your own to restyle the kit;
//! by default it is [`theme::Palette::NEON`] in the Rajdhani it embeds.
//! Load the fonts before the first screen (e.g. in a loading state) so no
//! frame shows without text. Scenes are written with `bsn!`; controls activate on a tap
//! (on lift, cancelled by sliding off; see [`scroll::TapToActivate`]) and report `Activate` (buttons) or `ValueChange<bool>` (checkboxes).
//!
//! On Android, the activity reports the safe area through JNI; see
//! [`export_android_safe_area!`].

use bevy::{
    app::{PluginGroup, PluginGroupBuilder},
    asset::embedded_asset,
    input_focus::tab_navigation::TabNavigationPlugin,
    picking::cursor::CursorIconPlugin,
    prelude::*,
};
pub use layout::ResponsivePlugin;

pub mod anim;
pub mod chart;
mod children;
pub mod containers;
pub mod controls;
pub mod display;
pub mod focus;
pub mod headless;
pub mod layout;
pub mod overscroll;
pub mod safe_area;
pub mod scroll;
pub mod skin;
pub mod theme;

/// The kit, the Bevy plugins it needs that `DefaultPlugins` leaves out (tab
/// navigation and cursor icons), and [`ResponsivePlugin`].
///
/// A game that sets `UiScale` itself disables the fallback scale:
/// `NeonUiPlugins.build().disable::<ResponsivePlugin>()`.
///
/// A game that also adds `bevy_feathers`' `FeathersPlugins`, which adds
/// both of them too, disables them here (Bevy refuses a plugin added twice):
///
/// ```ignore
/// app.add_plugins(
///     NeonUiPlugins
///         .build()
///         .disable::<TabNavigationPlugin>()
///         .disable::<CursorIconPlugin>(),
/// );
/// ```
pub struct NeonUiPlugins;

impl PluginGroup for NeonUiPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(TabNavigationPlugin)
            .add(CursorIconPlugin)
            .add(NeonUiPlugin)
            .add(ResponsivePlugin)
    }
}

/// The kit alone: palette, fonts, skins, headless parts, controls, charts,
/// focus rings and the safe area. Usually added through [`NeonUiPlugins`].
pub struct NeonUiPlugin;

impl Plugin for NeonUiPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "fonts/Rajdhani-SemiBold.ttf");
        embedded_asset!(app, "fonts/Rajdhani-Bold.ttf");
        app.add_plugins((
            theme::ThemePlugin,
            skin::SkinPlugin,
            anim::AnimPlugin,
            headless::HeadlessPlugin,
            controls::ControlsPlugin,
            containers::ContainersPlugin,
            chart::ChartPlugin,
            display::DisplayPlugin,
            focus::FocusPlugin,
            safe_area::SafeAreaPlugin,
            scroll::ScrollPlugin,
            overscroll::OverscrollPlugin,
        ));
    }
}
