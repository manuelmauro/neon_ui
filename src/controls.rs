//! Interactive widgets, drawn with [`skin`]s on top of Bevy's headless
//! widgets.
//!
//! Each is a scene component: spawn it with `@NeonButton { @skin: ..., }`,
//! setting only the props you need (the rest have defaults), and patch in a
//! `Node` to size it. Buttons activate on press-down and trigger
//! `Activate`; checkboxes trigger `ValueChange<bool>`. Add
//! `InteractionDisabled` to turn a widget off: it fades to its skin's
//! disabled look and ignores input. A [`NeonPager`] triggers
//! [`PageChanged`], and a [`NeonStepper`] `ValueChange<i64>`.

use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    ui::{Checked, InteractionDisabled},
    ui_widgets::{Activate, ActivateOnPress, Button, Checkbox, ValueChange},
};

use crate::{
    skin::{self, Skin},
    theme::{self, Palette, Tint, tinted},
};

/// A skinned button with its caption centred.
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
            skin: skin::ROW,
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
                @{frame}
                CheckFrame
                Children [
                    Node { width: px(10), height: px(10) }
                    @{mark}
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

/// Previous and next buttons around a "page / pages" label, for a list too
/// long for one screen. Pages count from 0; the label from 1.
///
/// The page lives on the component. The buttons move it within
/// `0..pages` and trigger a [`PageChanged`] on the pager; the game's
/// observer shows that page. Setting `page` from code moves the label but
/// triggers nothing.
///
/// ```ignore
/// bsn! { @NeonPager { pages: 3 } on(show_page) }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonPagerProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonPager {
    pub page: usize,
    pub pages: usize,
}

/// Props of a [`NeonPager`]; it has none of its own.
#[derive(Default)]
pub struct NeonPagerProps {}

impl NeonPager {
    fn scene(_: NeonPagerProps) -> impl Scene {
        bsn! {
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: theme::SP_SM,
            }
            Children [
                @NeonTextButton { @label: "‹", @skin: skin::KEY }
                PagerStep::Previous
                on(step_pager)
                Node { width: px(36), height: px(32) }
                --
                @theme::text("", theme::FONT_SM, Tint::TEXT_MUTED)
                PagerLabel
                Node { min_width: px(56), justify_content: JustifyContent::Center }
                --
                @NeonTextButton { @label: "›", @skin: skin::KEY }
                PagerStep::Next
                on(step_pager)
                Node { width: px(36), height: px(32) }
            ]
        }
    }

    /// The label, as "page / pages" counted from 1.
    pub fn label(&self) -> String {
        format!("{} / {}", self.page + 1, self.pages.max(1))
    }
}

/// Which way a [`NeonPager`]'s button turns the page.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub enum PagerStep {
    #[default]
    Previous,
    Next,
}

/// The "page / pages" text of a [`NeonPager`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct PagerLabel;

/// Triggered on a [`NeonPager`] when its buttons turn it to a new page.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct PageChanged {
    pub entity: Entity,
    pub page: usize,
}

fn step_pager(
    activate: On<Activate>,
    steps: Query<&PagerStep>,
    parents: Query<&ChildOf>,
    mut pagers: Query<&mut NeonPager>,
    mut commands: Commands,
) {
    let Ok(step) = steps.get(activate.entity) else {
        return;
    };
    let Some(entity) = parents
        .iter_ancestors(activate.entity)
        .find(|&entity| pagers.contains(entity))
    else {
        return;
    };
    let Ok(mut pager) = pagers.get_mut(entity) else {
        return;
    };
    let last = pager.pages.saturating_sub(1);
    let page = match step {
        PagerStep::Previous => pager.page.saturating_sub(1),
        PagerStep::Next => (pager.page + 1).min(last),
    };
    if page != pager.page {
        pager.page = page;
        commands.trigger(PageChanged { entity, page });
    }
}

/// Writes each new or changed pager's label.
fn label_pagers(
    pagers: Query<(Entity, &NeonPager), Changed<NeonPager>>,
    children: Query<&Children>,
    mut labels: Query<&mut Text, With<PagerLabel>>,
) {
    for (entity, pager) in &pagers {
        for part in children.iter_descendants(entity) {
            if let Ok(mut text) = labels.get_mut(part) {
                text.0 = pager.label();
            }
        }
    }
}

/// A whole number between − and + keys, such as a level: `[-] 3-BACK [+]`.
///
/// Like Bevy's headless widgets it is controlled: a key triggers a
/// `ValueChange<i64>` with the value one step over, kept within
/// `min..=max`, and the game's observer sets `value` (or refuses the
/// change). The text follows `value`, and a key turns disabled at its end
/// of the range.
///
/// ```ignore
/// bsn! {
///     @NeonStepper { @suffix: "-BACK", value: 3, min: 1, max: 9 }
///     on(|change: On<ValueChange<i64>>, mut steppers: Query<&mut NeonStepper>| {
///         steppers.get_mut(change.source).unwrap().value = change.value;
///     })
/// }
/// ```
#[derive(SceneComponent, Clone, Debug, PartialEq, Reflect)]
#[scene(NeonStepperProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonStepper {
    pub value: i64,
    pub min: i64,
    pub max: i64,
}

impl Default for NeonStepper {
    fn default() -> Self {
        Self {
            value: 0,
            min: i64::MIN,
            max: i64::MAX,
        }
    }
}

/// Props of a [`NeonStepper`].
pub struct NeonStepperProps {
    /// Written after the number, as in "3-BACK".
    pub suffix: String,
    /// The width the number takes, so the keys stay put as it changes.
    pub value_width: Val,
    /// The number's size.
    pub font_size: FontSize,
}

impl Default for NeonStepperProps {
    fn default() -> Self {
        Self {
            suffix: String::new(),
            value_width: px(150),
            font_size: theme::FONT_2XL,
        }
    }
}

impl NeonStepper {
    fn scene(props: NeonStepperProps) -> impl Scene {
        bsn! {
            Node { align_items: AlignItems::Center, column_gap: theme::SP_MD }
            Children [
                @stepper_key("-", StepperKey::Down)
                --
                Node { min_width: {props.value_width}, justify_content: JustifyContent::Center }
                Children [
                    @theme::display("", props.font_size, Tint::TEXT)
                    StepperValue { suffix: {props.suffix} }
                ]
                --
                @stepper_key("+", StepperKey::Up)
            ]
        }
    }

    /// The text the stepper shows.
    pub fn label(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.value)
    }
}

fn stepper_key(label: &'static str, key: StepperKey) -> impl Scene {
    bsn! {
        @NeonTextButton { @label: label, @skin: skin::KEY, @font_size: theme::FONT_LG }
        key
        on(step_stepper)
        Node { width: px(48), height: px(48) }
    }
}

/// Which way a [`NeonStepper`]'s key steps.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub enum StepperKey {
    #[default]
    Down,
    Up,
}

/// The number of a [`NeonStepper`], and what's written after it.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct StepperValue {
    pub suffix: String,
}

fn step_stepper(
    activate: On<Activate>,
    keys: Query<&StepperKey>,
    parents: Query<&ChildOf>,
    steppers: Query<&NeonStepper>,
    mut commands: Commands,
) {
    let Ok(key) = keys.get(activate.entity) else {
        return;
    };
    let Some((source, stepper)) = parents
        .iter_ancestors(activate.entity)
        .find_map(|entity| steppers.get(entity).ok().map(|stepper| (entity, stepper)))
    else {
        return;
    };
    let value = match key {
        StepperKey::Down => stepper.value.saturating_sub(1),
        StepperKey::Up => stepper.value.saturating_add(1),
    }
    .clamp(stepper.min, stepper.max);
    if value != stepper.value {
        commands.trigger(ValueChange {
            source,
            value,
            is_final: true,
        });
    }
}

/// Writes each new or changed stepper's number, and disables a key at its
/// end of the range.
fn update_steppers(
    steppers: Query<(Entity, &NeonStepper), Changed<NeonStepper>>,
    children: Query<&Children>,
    mut values: Query<(&mut Text, &StepperValue)>,
    keys: Query<&StepperKey>,
    mut commands: Commands,
) {
    for (entity, stepper) in &steppers {
        for part in children.iter_descendants(entity) {
            if let Ok((mut text, value)) = values.get_mut(part) {
                text.0 = stepper.label(&value.suffix);
            }
            if let Ok(key) = keys.get(part) {
                let at_end = match key {
                    StepperKey::Down => stepper.value <= stepper.min,
                    StepperKey::Up => stepper.value >= stepper.max,
                };
                if at_end {
                    commands.entity(part).try_insert(InteractionDisabled);
                } else {
                    commands.entity(part).try_remove::<InteractionDisabled>();
                }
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
            .register_type::<CheckMark>()
            .register_type::<NeonPager>()
            .register_type::<PagerStep>()
            .register_type::<PagerLabel>()
            .register_type::<NeonStepper>()
            .register_type::<StepperKey>()
            .register_type::<StepperValue>()
            .add_systems(Update, (label_pagers, update_steppers));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pager_label_counts_from_one() {
        assert_eq!(NeonPager { page: 0, pages: 3 }.label(), "1 / 3");
        assert_eq!(NeonPager { page: 2, pages: 3 }.label(), "3 / 3");
        assert_eq!(NeonPager { page: 0, pages: 0 }.label(), "1 / 1");
    }
}
