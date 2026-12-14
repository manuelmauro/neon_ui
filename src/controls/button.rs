//! Buttons: [`NeonButton`], with any caption, and [`NeonTextButton`],
//! labelled in the display face.

use bevy::{prelude::*, ui_widgets::Button};

use super::Names;
use crate::{
    scroll::TapToActivate,
    skin::{self, Skin},
    theme,
};

/// A skinned button with its caption centred, at least
/// [`theme::TARGET_MIN`] in both directions.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonButtonProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonButton;

/// Props of a [`NeonButton`].
pub struct NeonButtonProps {
    /// What the button shows. Text anywhere in it takes the skin's text
    /// colour, unless marked [`skin::OwnTextColor`].
    pub caption: Box<dyn SceneList>,
    pub skin: Skin,
}

impl Default for NeonButtonProps {
    fn default() -> Self {
        Self {
            caption: Box::new(bsn_list! {}),
            skin: skin::ROW,
        }
    }
}

impl NeonButton {
    fn scene(props: NeonButtonProps) -> impl Scene {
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
            }
            Children [ {props.caption} ]
        }
    }
}

/// A [`NeonButton`] labelled in the display face.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonTextButtonProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonTextButton;

/// Props of a [`NeonTextButton`].
pub struct NeonTextButtonProps {
    pub label: String,
    pub skin: Skin,
    pub font_size: FontSize,
}

impl Default for NeonTextButtonProps {
    fn default() -> Self {
        Self {
            label: String::new(),
            skin: skin::ROW,
            font_size: theme::FONT_MD,
        }
    }
}

impl NeonTextButton {
    fn scene(props: NeonTextButtonProps) -> impl Scene {
        let color = props.skin.idle.text;
        let caption = bsn_list! { @theme::display(props.label, props.font_size, color) Names };
        bsn! {
            @NeonButton { @skin: {props.skin}, @caption: {caption} }
        }
    }
}
