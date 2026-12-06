//! Widgets and whole-screen building blocks made of the [`theme`]'s parts.

use bevy::{
    ecs::system::SystemParam,
    input_focus::tab_navigation::TabGroup,
    prelude::*,
    state::state::FreelyMutableState,
    ui::Checked,
    ui_widgets::{ActivateOnPress, Checkbox},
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

/// A [`theme::panel`] of the given width over a backdrop that dims
/// everything behind it. Keyboard focus stays inside the panel while it is
/// open.
pub fn modal(width: f32, content: impl SceneList) -> impl Scene {
    bsn! {
        Node {
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            position_type: PositionType::Absolute,
        }
        BackgroundColor(theme::BACKDROP)
        GlobalZIndex(10)
        Children [
            @theme::panel()
            TabGroup { modal: true }
            Node { width: px(width) }
            Children [ {content} ]
        ]
    }
}

/// A system that goes to the state `to` when Esc is pressed: the way back
/// from a screen.
pub fn back_on_escape<S: FreelyMutableState + Clone>(
    to: S,
) -> impl FnMut(Res<ButtonInput<KeyCode>>, ResMut<NextState<S>>) {
    move |keyboard: Res<ButtonInput<KeyCode>>, mut next: ResMut<NextState<S>>| {
        if keyboard.just_pressed(KeyCode::Escape) {
            next.set(to.clone());
        }
    }
}

/// A labelled check box, the row lit mint while checked.
///
/// Like Bevy's headless [`Checkbox`] it is controlled: activating it
/// triggers a `ValueChange<bool>`, and the game's observer inserts or
/// removes [`Checked`] (or refuses the change). The look follows
/// [`Checked`].
pub fn checkbox(label: impl Into<String>, checked: bool) -> impl Scene {
    let label = label.into();
    let skin = checkbox_skin(checked);
    let (box_edge, mark) = mark_colors(checked);
    let checked = checked.then_some(bsn! { Checked });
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
            BorderColor::all(box_edge)
            Children [
                Node { width: px(10), height: px(10) }
                BackgroundColor(mark)
                CheckMark
            ]
            --
            @theme::display(label, theme::FONT_MD, text)
        ]
    }
}

/// The check indicator inside a [`checkbox`].
#[derive(Component, Clone, Default)]
pub struct CheckMark;

fn on_checked_insert(insert: On<Insert<Checked>>, mut checkboxes: Checkboxes) {
    checkboxes.restyle(insert.entity, true);
}

fn on_checked_remove(remove: On<Remove<Checked>>, mut checkboxes: Checkboxes) {
    checkboxes.restyle(remove.entity, false);
}

fn checkbox_skin(checked: bool) -> theme::Skin {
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
    rows: Query<'w, 's, (&'static mut theme::Skin, &'static Children), With<Checkbox>>,
    boxes: Query<'w, 's, (&'static mut BorderColor, &'static Children), Without<Checkbox>>,
    marks: Query<'w, 's, &'static mut BackgroundColor, With<CheckMark>>,
}

impl Checkboxes<'_, '_> {
    /// Restyles a checkbox for its new state; the skin eases the row over.
    fn restyle(&mut self, entity: Entity, checked: bool) {
        let Ok((mut skin, children)) = self.rows.get_mut(entity) else {
            return;
        };
        *skin = checkbox_skin(checked);
        let (edge, mark) = mark_colors(checked);
        for child in children.iter() {
            let Ok((mut border, marks)) = self.boxes.get_mut(child) else {
                continue;
            };
            *border = BorderColor::all(edge);
            for mark_entity in marks.iter() {
                if let Ok(mut bg) = self.marks.get_mut(mark_entity) {
                    bg.0 = mark;
                }
            }
        }
    }
}
