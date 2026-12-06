//! Whole-screen building blocks: screen roots and modal panels.

use bevy::{
    input_focus::tab_navigation::TabGroup,
    prelude::*,
    ui::{FixedNode, OverrideClip},
    ui_widgets::{ModalDialog, ModalDialogBarrier},
};

use crate::{safe_area::SafeAreaRoot, theme};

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
    /// The panel's width.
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
        bsn! {
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
            }
            ModalDialogBarrier
            FixedNode
            OverrideClip
            BackgroundColor(theme::BACKDROP)
            GlobalZIndex(MODAL_Z)
            Children [
                @theme::panel()
                ModalDialog
                Node { width: {props.width} }
                Children [ {props.contents} ]
            ]
        }
    }
}

pub(crate) struct ContainersPlugin;

impl Plugin for ContainersPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonModal>();
    }
}
