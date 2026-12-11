//! Layout building blocks: screen roots, dividers, modal panels, headers
//! and callouts.

use bevy::{
    input_focus::tab_navigation::TabGroup,
    prelude::*,
    ui::{FixedNode, OverrideClip},
    ui_widgets::{ModalDialog, ModalDialogBarrier},
};

use crate::{
    safe_area::SafeAreaRoot,
    theme::{self, Tint, themed, tinted},
};

/// The root of a full-screen UI: fills the window (or, on a phone, its
/// safe area) as a column, with its own keyboard tab order. Patch in the
/// alignment and padding, and despawn it with the screen's state.
pub fn screen_root() -> impl Scene {
    bsn! {
        SafeAreaRoot
        TabGroup
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
        }
    }
}

/// A divider: a one-pixel line fading out to the right, between groups of
/// controls.
pub fn rule() -> impl Scene {
    let gradient = themed(|p| {
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::auto(p.chrome.with_alpha(0.7)),
            ColorStop::auto(p.chrome.with_alpha(0.0)),
        ]))
    });
    bsn! {
        Node { width: percent(100), height: px(1) }
        @{gradient}
    }
}

/// How high modals are drawn over the rest of the UI.
pub const MODAL_Z: i32 = 10;

/// A [`theme::panel`] over a backdrop that dims everything behind it,
/// built on Bevy's headless [`ModalDialog`]: keyboard focus stays inside
/// the panel and moves into it when it opens (to an `AutoFocus` widget if
/// there is one, otherwise to the last one).
///
/// Esc, or a press on the backdrop, triggers `RequestClose`. It bubbles up
/// from the backdrop, the modal's own entity, so close the modal from an
/// observer on it: `on(|_: On<RequestClose>, ...| ...)`.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonModalProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonModal;

/// Props of a [`NeonModal`].
pub struct NeonModalProps {
    /// What the panel holds.
    pub contents: Box<dyn SceneList>,
    /// The panel's width; it never grows past the screen.
    pub width: Val,
}

impl Default for NeonModalProps {
    fn default() -> Self {
        Self {
            contents: Box::new(bsn_list! {}),
            width: Val::Auto,
        }
    }
}

impl NeonModal {
    fn scene(props: NeonModalProps) -> impl Scene {
        let backdrop = tinted(Tint::BACKDROP, BackgroundColor);
        bsn! {
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                // Clear of the screen's edges on the narrowest phone.
                padding: UiRect::all(theme::SP_LG),
            }
            ModalDialogBarrier
            FixedNode
            OverrideClip
            @{backdrop}
            GlobalZIndex(MODAL_Z)
            Children [
                @theme::panel()
                ModalDialog
                Node { width: {props.width}, max_width: percent(100) }
                Children [ {props.contents} ]
            ]
        }
    }
}

/// A screen's or section's heading: its title as a caption on the left,
/// and on the right whatever goes with it (a subtitle, a counter,
/// buttons). Patch in a `Node` to size it.
///
/// ```ignore
/// bsn! { @NeonHeader { @title: "PROGRESS", @aside: {bsn_list! { @theme::caption("LAST 9 GAMES") }} } }
/// ```
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonHeaderProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonHeader;

/// Props of a [`NeonHeader`].
pub struct NeonHeaderProps {
    pub title: String,
    /// What sits on the right.
    pub aside: Box<dyn SceneList>,
}

impl Default for NeonHeaderProps {
    fn default() -> Self {
        Self {
            title: String::new(),
            aside: Box::new(bsn_list! {}),
        }
    }
}

impl NeonHeader {
    fn scene(props: NeonHeaderProps) -> impl Scene {
        bsn! {
            Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
            }
            Children [
                @theme::caption(props.title)
                --
                {props.aside}
            ]
        }
    }
}

/// A row on a deep surface with a thick stripe of colour on its left, for
/// cases, rules or results told apart by colour (a hit in mint, a miss in
/// magenta). Its contents are laid out in a row; patch in a `Node` to
/// change that.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonCalloutProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonCallout;

/// Props of a [`NeonCallout`].
pub struct NeonCalloutProps {
    /// The stripe's colour.
    pub color: Tint,
    pub contents: Box<dyn SceneList>,
}

impl Default for NeonCalloutProps {
    fn default() -> Self {
        Self {
            color: Tint::CHROME,
            contents: Box::new(bsn_list! {}),
        }
    }
}

impl NeonCallout {
    fn scene(props: NeonCalloutProps) -> impl Scene {
        let stripe = tinted(props.color, BorderColor::all);
        let surface = tinted(Tint::SURFACE_DEEP, BackgroundColor);
        bsn! {
            Node {
                padding: UiRect::axes(px(12), px(8)),
                border: UiRect::left(px(2)),
                align_items: AlignItems::Center,
            }
            @{stripe}
            @{surface}
            Children [ {props.contents} ]
        }
    }
}

pub(crate) struct ContainersPlugin;

impl Plugin for ContainersPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonModal>()
            .register_type::<NeonHeader>()
            .register_type::<NeonCallout>();
    }
}
