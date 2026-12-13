//! [`NeonCheckbox`]: a labelled check box, restyled as it is checked and
//! unchecked.

use bevy::{ecs::system::SystemParam, prelude::*, ui::Checked, ui_widgets::Checkbox};

use super::Names;
use crate::{
    scroll::TapToActivate,
    skin::{self, Skin},
    theme::{self, Palette, Tint, tinted},
};

/// A labelled check box, the row lit in the pointer's colour while checked.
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
        let frame = tinted(frame, BorderColor::all);
        let mark = tinted(mark, BackgroundColor);
        let checked = props.checked.then_some(bsn! { Checked });
        let text = skin.idle.text;
        bsn! {
            @skin::interactive()
            @skin::skinned(skin)
            Checkbox
            TapToActivate
            @{checked}
            on(on_checked_insert)
            on(on_checked_remove)
            Node {
                min_width: px(theme::TARGET_MIN),
                min_height: px(theme::TARGET_MIN),
                padding: UiRect::axes(px(12), px(6)),
                column_gap: px(10),
                align_items: AlignItems::Center,
            }
            Children [
                Node {
                    width: px(18),
                    height: px(18),
                    flex_shrink: 0.,
                    border: UiRect::all(px(1)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                }
                @{frame}
                CheckFrame
                Children [
                    Node { width: px(8), height: px(8) }
                    @{mark}
                    CheckMark
                ]
                --
                @theme::display(props.label, theme::FONT_MD, text)
                Names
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
        skin::TOGGLE_ON
    } else {
        skin::TOGGLE_OFF
    }
}

/// Frame of the check box and fill of its mark.
fn mark_colors(checked: bool) -> (Tint, Tint) {
    if checked {
        (Tint::POINTER, Tint::POINTER)
    } else {
        (Tint::CHROME_DIM, Tint::NONE)
    }
}

#[derive(SystemParam)]
struct Checkboxes<'w, 's> {
    skins: Query<'w, 's, &'static mut Skin, With<NeonCheckbox>>,
    children: Query<'w, 's, &'static Children>,
    frames: Query<'w, 's, &'static mut BorderColor, With<CheckFrame>>,
    marks: Query<'w, 's, &'static mut BackgroundColor, With<CheckMark>>,
    palette: Res<'w, Palette>,
}

impl Checkboxes<'_, '_> {
    /// Restyles a checkbox for its new state; the skin eases the row over.
    fn restyle(&mut self, entity: Entity, checked: bool) {
        let Ok(mut skin) = self.skins.get_mut(entity) else {
            return;
        };
        *skin = checkbox_skin(checked);
        let (frame, mark) = mark_colors(checked);
        let (frame, mark) = (frame.resolve(&self.palette), mark.resolve(&self.palette));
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
