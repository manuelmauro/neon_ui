//! Interactive widgets, drawn with the [`theme`]'s skins on top of Bevy's
//! headless widgets.
//!
//! Each is a scene component: spawn it with `@NeonButton { @skin: ..., }`,
//! setting only the props you need (the rest have defaults), and patch in a
//! `Node` to size it. Buttons activate on press-down and trigger
//! `Activate`; checkboxes trigger `ValueChange<bool>`. Add
//! `InteractionDisabled` to turn a widget off: it fades to its skin's
//! disabled look and ignores input.

use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    ui::Checked,
    ui_widgets::{ActivateOnPress, Button, Checkbox},
};

use crate::theme::{self, Skin};

/// A skinned button with its caption centred.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonButtonProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonButton;

/// Props of a [`NeonButton`].
pub struct NeonButtonProps {
    /// What the button shows. Text anywhere in it takes the skin's text
    /// colour, unless marked [`theme::OwnTextColor`].
    pub caption: Box<dyn SceneList>,
    pub skin: Skin,
}

impl Default for NeonButtonProps {
    fn default() -> Self {
        Self {
            caption: Box::new(bsn_list! {}),
            skin: theme::ROW,
        }
    }
}

impl NeonButton {
    fn scene(props: NeonButtonProps) -> impl Scene {
        bsn! {
            @theme::interactive()
            @theme::skinned(props.skin)
            Button
            ActivateOnPress
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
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
            skin: theme::ROW,
            font_size: theme::FONT_MD,
        }
    }
}

impl NeonTextButton {
    fn scene(props: NeonTextButtonProps) -> impl Scene {
        let color = props.skin.idle.text;
        let caption = bsn_list! { @theme::display(props.label, props.font_size, color) };
        bsn! {
            @NeonButton { @skin: {props.skin}, @caption: {caption} }
        }
    }
}

/// A labelled check box, the row lit mint while checked.
///
/// Like Bevy's headless [`Checkbox`] it is controlled: activating it
/// triggers a `ValueChange<bool>`, and the game's observer inserts or
/// removes [`Checked`] (or refuses the change). The look follows
/// [`Checked`].
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonCheckboxProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonCheckbox;

/// Props of a [`NeonCheckbox`].
#[derive(Default)]
pub struct NeonCheckboxProps {
    pub label: String,
    /// Whether it starts checked.
    pub checked: bool,
}

impl NeonCheckbox {
    fn scene(props: NeonCheckboxProps) -> impl Scene {
        let skin = checkbox_skin(props.checked);
        let (frame, mark) = mark_colors(props.checked);
        let checked = props.checked.then_some(bsn! { Checked });
        let text = skin.idle.text;
        bsn! {
            @theme::interactive()
            @theme::skinned(skin)
            Checkbox
            ActivateOnPress
            @{checked}
            on(on_checked_insert)
            on(on_checked_remove)
            Node {
                height: px(52),
                padding: UiRect::horizontal(px(16)),
                column_gap: px(14),
                align_items: AlignItems::Center,
            }
            Children [
                Node {
                    width: px(20),
                    height: px(20),
                    border: UiRect::all(px(1)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                }
                BorderColor::all(frame)
                CheckFrame
                Children [
                    Node { width: px(10), height: px(10) }
                    BackgroundColor(mark)
                    CheckMark
                ]
                --
                @theme::display(props.label, theme::FONT_MD, text)
            ]
        }
    }
}

/// The square box of a [`NeonCheckbox`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct CheckFrame;

/// The check indicator inside a [`NeonCheckbox`]'s [`CheckFrame`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct CheckMark;

fn on_checked_insert(insert: On<Insert<Checked>>, mut checkboxes: Checkboxes) {
    checkboxes.restyle(insert.entity, true);
}

fn on_checked_remove(remove: On<Remove<Checked>>, mut checkboxes: Checkboxes) {
    checkboxes.restyle(remove.entity, false);
}

fn checkbox_skin(checked: bool) -> Skin {
    if checked {
        theme::TOGGLE_ON
    } else {
        theme::TOGGLE_OFF
    }
}

/// Frame of the check box and fill of its mark.
fn mark_colors(checked: bool) -> (Color, Color) {
    if checked {
        (theme::MINT, theme::MINT)
    } else {
        (theme::VIOLET_DIM, Color::NONE)
    }
}

#[derive(SystemParam)]
struct Checkboxes<'w, 's> {
    skins: Query<'w, 's, &'static mut Skin, With<NeonCheckbox>>,
    children: Query<'w, 's, &'static Children>,
    frames: Query<'w, 's, &'static mut BorderColor, With<CheckFrame>>,
    marks: Query<'w, 's, &'static mut BackgroundColor, With<CheckMark>>,
}

impl Checkboxes<'_, '_> {
    /// Restyles a checkbox for its new state; the skin eases the row over.
    fn restyle(&mut self, entity: Entity, checked: bool) {
        let Ok(mut skin) = self.skins.get_mut(entity) else {
            return;
        };
        *skin = checkbox_skin(checked);
        let (frame, mark) = mark_colors(checked);
        for part in self.children.iter_descendants(entity) {
            if let Ok(mut border) = self.frames.get_mut(part) {
                *border = BorderColor::all(frame);
            }
            if let Ok(mut fill) = self.marks.get_mut(part) {
                fill.0 = mark;
            }
        }
    }
}

pub(crate) struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonButton>()
            .register_type::<NeonTextButton>()
            .register_type::<NeonCheckbox>()
            .register_type::<CheckFrame>()
            .register_type::<CheckMark>();
    }
}
