//! Buttons: [`PastelButton`], with any caption, and [`PastelTextButton`],
//! labelled in the handwriting face.

use bevy::{prelude::*, ui_widgets::Button};
use headless_ui::a11y::Names;

use crate::{
    scroll::TapToActivate,
    skin::{self, Skin},
    theme::{self, Face},
};

/// A skinned button with its caption centred, at least
/// [`theme::TARGET_MIN`] in both directions.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(PastelButtonProps)]
#[reflect(Component, Clone, Default)]
pub struct PastelButton;

/// Props of a [`PastelButton`].
pub struct PastelButtonProps {
    /// What the button shows. Text anywhere in it takes the skin's text
    /// colour, unless marked [`skin::OwnTextColor`].
    pub caption: Box<dyn SceneList>,
    pub skin: Skin,
}

impl Default for PastelButtonProps {
    fn default() -> Self {
        Self {
            caption: Box::new(bsn_list! {}),
            skin: skin::BUTTON,
        }
    }
}

impl PastelButton {
    fn scene(props: PastelButtonProps) -> impl Scene {
        bsn! {
            @skin::interactive()
            @skin::skinned(props.skin)
            Button
            TapToActivate
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                min_width: px(theme::TARGET_MIN),
                min_height: px(theme::TARGET_MIN),
                padding: UiRect::axes(px(18), px(4)),
            }
            Children [ {props.caption} ]
        }
    }
}

/// A [`PastelButton`] labelled in the handwriting face.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(PastelTextButtonProps)]
#[reflect(Component, Clone, Default)]
pub struct PastelTextButton;

/// Props of a [`PastelTextButton`].
pub struct PastelTextButtonProps {
    pub label: String,
    pub skin: Skin,
    /// [`theme::FONT_XL`] unless set: handwriting reads smaller than a
    /// sans, so keep it at [`theme::HAND_MIN`] or larger.
    pub font_size: FontSize,
    /// [`Face::Hand`] unless set; a symbol (− + ‹ ›) reads better in
    /// [`Face::Body`], whose are drawn larger.
    pub face: Face,
}

impl Default for PastelTextButtonProps {
    fn default() -> Self {
        Self {
            label: String::new(),
            skin: skin::BUTTON,
            font_size: theme::FONT_XL,
            face: Face::Hand,
        }
    }
}

impl PastelTextButton {
    fn scene(props: PastelTextButtonProps) -> impl Scene {
        let color = props.skin.idle.text;
        let caption = bsn_list! {
            @theme::in_face(props.label, props.face, props.font_size, color)
            Names
        };
        bsn! {
            @PastelButton { @skin: {props.skin}, @caption: {caption} }
        }
    }
}
