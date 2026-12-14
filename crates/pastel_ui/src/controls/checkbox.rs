//! [`PastelCheckbox`]: a box ticked in ink, and its label.

use bevy::{prelude::*, ui::Checked, ui_widgets::Checkbox};
use headless_ui::a11y::Names;

use crate::{
    scroll::TapToActivate,
    skin::{self, Skin, SkinMark},
    theme::{self, Tint, tinted},
};

/// A check box: a rounded box, ticked when checked, and its label in the
/// handwriting face, on a chip that washes lavender and gingham while
/// checked. It is controlled: it triggers `ValueChange<bool>`, and your
/// observer inserts or removes `Checked`.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(PastelCheckboxProps)]
#[reflect(Component, Clone, Default)]
pub struct PastelCheckbox;

/// Props of a [`PastelCheckbox`].
#[derive(Default)]
pub struct PastelCheckboxProps {
    pub label: String,
    pub checked: bool,
}

/// The box of a [`PastelCheckbox`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct CheckBox;

/// The tick inside a [`PastelCheckbox`]'s box, shown while checked.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct CheckTick;

impl PastelCheckbox {
    fn scene(props: PastelCheckboxProps) -> impl Scene {
        let skin = skin_of(props.checked);
        let text = skin.idle.text;
        let checked = props.checked.then_some(bsn! { Checked });
        let visibility = tick_visibility(props.checked);
        let box_fill = tinted(Tint::CARD, BackgroundColor);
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
                padding: UiRect::new(px(12), px(18), px(4), px(4)),
                column_gap: px(10),
                align_items: AlignItems::Center,
            }
            Children [
                Node {
                    width: px(22),
                    height: px(22),
                    flex_shrink: 0.,
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(7)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                }
                @{box_fill}
                CheckBox
                SkinMark
                Children [
                    // A tick: the bottom and right edges of a narrow box,
                    // turned a quarter of the way round.
                    Node {
                        width: px(6),
                        height: px(11),
                        margin: UiRect::bottom(px(2)),
                        border: UiRect::new(px(0), px(2.5), px(0), px(2.5)),
                    }
                    UiTransform { rotation: Rot2::degrees(40.0) }
                    CheckTick
                    SkinMark
                    visibility
                ]
                --
                @theme::hand(props.label, theme::FONT_LG, text)
                Names
            ]
        }
    }
}

fn skin_of(checked: bool) -> Skin {
    if checked {
        skin::CHIP_ON
    } else {
        skin::CHIP_OFF
    }
}

fn tick_visibility(checked: bool) -> Visibility {
    if checked {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

fn on_checked_insert(
    insert: On<Insert<Checked>>,
    skins: Query<&mut Skin, With<PastelCheckbox>>,
    ticks: Query<&mut Visibility, With<CheckTick>>,
    children: Query<&Children>,
) {
    restyle(insert.entity, true, skins, ticks, children);
}

fn on_checked_remove(
    remove: On<Remove<Checked>>,
    skins: Query<&mut Skin, With<PastelCheckbox>>,
    ticks: Query<&mut Visibility, With<CheckTick>>,
    children: Query<&Children>,
) {
    restyle(remove.entity, false, skins, ticks, children);
}

fn restyle(
    entity: Entity,
    checked: bool,
    mut skins: Query<&mut Skin, With<PastelCheckbox>>,
    mut ticks: Query<&mut Visibility, With<CheckTick>>,
    children: Query<&Children>,
) {
    let Ok(mut skin) = skins.get_mut(entity) else {
        return;
    };
    *skin = skin_of(checked);
    for part in children.iter_descendants(entity) {
        if let Ok(mut visibility) = ticks.get_mut(part) {
            *visibility = tick_visibility(checked);
        }
    }
}
