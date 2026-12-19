//! Behaviour without a look, shared by the Bevy UI kits built on it
//! (`neon_ui`, `pastel_ui`): everything a kit does that doesn't depend on
//! how it looks.
//!
//! Nothing here knows of a palette, a skin or a face. Where a piece must
//! draw something (a focus ring, an overscroll glow), it draws it with a
//! resource the kit keeps in step with its palette ([`focus::FocusRing`],
//! [`overscroll::OverscrollGlow`]).
//!
//! - [`headless`]: steppers, pagers, page swipes, carousels and dropdowns,
//!   for widgets Bevy's `bevy_ui_widgets` lacks.
//! - [`interaction`]: [`interactive`](interaction::interactive) widgets and
//!   the [`VisualState`](interaction::VisualState) a kit's look follows,
//!   worked out from the mouse, the fingers, the keyboard and scrolls; the
//!   fix for quick taps that would leave buttons stuck pressed.
//! - [`paint`]: colours the text, icons and marks inside a widget with its
//!   look's [`ContentInk`](paint::ContentInk).
//! - [`redraw`]: [`ImageRedraw`](redraw::ImageRedraw), which changes how
//!   an image is drawn, its colour, the part of its texture it shows or the
//!   texture itself, without laying the screen out again.
//! - [`scroll`]: [`Scroll`](scroll::Scroll), a column that scrolls by touch
//!   drag and wheel, flings, and lets controls in it activate on a tap.
//! - [`overscroll`]: the edge glow of a scroll or swipe pulled past its end.
//! - [`anim`]: [`FadeOut`](anim::FadeOut), which fades a node and all under
//!   it, whatever its look.
//! - [`popup`]: [`PopupOf`](popup::PopupOf), a layer over the window that
//!   is a UI root of its own and still lies under the node it is for.
//! - [`focus`]: focus rings for keyboard navigation.
//! - [`safe_area`]: keeps screen roots clear of notches and rounded corners
//!   on phones.
//! - [`layout`]: the [`WindowClass`](layout::WindowClass) screens adapt
//!   to, and a bounded fallback scale for very narrow windows.
//! - [`tokens`]: the mobile-first spacing, touch targets and type scale,
//!   and the player's [`TextScale`](tokens::TextScale).
//! - [`a11y`]: names controls to screen readers by what they say, and
//!   keeps from them what isn't to be read.
//! - [`schedule`]: the [`UiPhase`](schedule::UiPhase)s of a frame every
//!   system here and in the kits runs in, which games order against.
//! - [`color`]: compositing and WCAG contrast, for palettes and their tests.
//!
//! A kit adds [`HeadlessUiPlugin`] (it may be added more than once: each
//! kit adds it, and it sets up once) and draws its looks in
//! [`UiPhase::Looks`](schedule::UiPhase::Looks).

use bevy::prelude::*;

pub mod a11y;
pub mod anim;
pub mod children;
pub mod color;
pub mod focus;
pub mod grip;
pub mod headless;
mod hold;
pub mod interaction;
pub mod layout;
pub mod overscroll;
pub mod paint;
pub mod popup;
pub mod redraw;
pub mod safe_area;
pub mod schedule;
pub mod scroll;
pub mod tokens;

pub use layout::ResponsivePlugin;

/// Everything here but [`ResponsivePlugin`]: the headless widgets, scrolls,
/// fades, focus rings, the safe area, interaction states and content
/// painting. Kits add it; a game that wants only the behaviour adds it
/// alone. Added more than once, it sets up once.
pub struct HeadlessUiPlugin;

impl Plugin for HeadlessUiPlugin {
    fn build(&self, app: &mut App) {
        // While a plugin builds it isn't counted as added yet, so this
        // finds only an earlier one.
        if app.is_plugin_added::<HeadlessUiPlugin>() {
            return;
        }
        use interaction::VisualState;
        use schedule::UiPhase;
        schedule::add_phases(app);
        hold::watch::<interaction::LooksDisabled>(app);
        hold::watch::<a11y::HiddenFromScreenReaders>(app);
        app.init_resource::<tokens::TextScale>()
            .register_type::<tokens::TextScale>()
            .register_type::<VisualState>()
            .register_type::<interaction::Interactive>()
            .register_type::<paint::ContentInk>()
            .register_type::<paint::OwnTextColor>()
            .register_type::<paint::InkIcon>()
            .register_type::<paint::InkMark>()
            .register_type::<a11y::Names>()
            .register_type::<a11y::HiddenFromScreenReaders>()
            .add_systems(
                PostUpdate,
                tokens::apply_text_scale
                    .run_if(resource_changed::<tokens::TextScale>)
                    .in_set(UiPhase::Structure),
            )
            .add_systems(
                PreUpdate,
                // Before picking sets the window's cursor from the widget's
                // (in `PickingSystems::Last`, after `Ready`): the game's
                // writes to a cursor held at "not allowed" held back. The
                // cursor is held and let go of as the lock changes.
                hold::hold_back::<bevy::picking::cursor::EntityCursor>.in_set(UiPhase::Ready),
            )
            .add_observer(interaction::lock_put_on)
            .add_observer(interaction::lock_taken_off)
            .add_observer(interaction::track_touch_presses)
            .add_systems(
                Update,
                (
                    // A tap picking missed is activated while its press
                    // still shows; the quick taps' presses are then let go,
                    // and the states follow both.
                    (
                        scroll::activate_missed_taps,
                        interaction::release_touch_presses,
                        interaction::update_visual_states,
                    )
                        .chain()
                        .in_set(UiPhase::VisualStates),
                    // Whichever runs first, a newcomer ends the frame in its
                    // widget's ink: a skin whose ink changes paints all of
                    // its content, as `ContentInk` asks of it.
                    (paint::paint_newcomers, a11y::name_controls).in_set(UiPhase::Looks),
                ),
            )
            .add_plugins((
                anim::AnimPlugin,
                headless::HeadlessPlugin,
                focus::FocusPlugin,
                safe_area::SafeAreaPlugin,
                scroll::ScrollPlugin,
                overscroll::OverscrollPlugin,
            ));
    }

    fn is_unique(&self) -> bool {
        false
    }
}
