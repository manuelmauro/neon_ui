//! Layout building blocks: screen roots, dividers, modal panels, headers
//! and callouts.

use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    input_focus::FocusedInput,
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
            // Bevy lays roots out in a grid whose row grows with them: in the
            // flow, 100% would be the window's height at least.
            position_type: PositionType::Absolute,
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
/// Esc, or a press on the backdrop, triggers `RequestClose`: Esc as it goes
/// down, not again as it comes up (the key that opened the modal, let go
/// once it is open, doesn't close it). It bubbles up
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

/// A setting, as a row a player can read: its name, a line saying what it
/// does, and its control. A small control (a checkbox, a stepper) sits on
/// the right; a wide one (a [`NeonChoice`](crate::controls::NeonChoice))
/// goes under the words, full width.
///
/// ```ignore
/// bsn! {
///     @NeonSetting {
///         @title: "Show letters",
///         @description: "Writes each spoken letter on screen too.",
///         @control: {bsn_list! { @NeonCheckbox { @label: "ON" } }},
///     }
/// }
/// ```
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonSettingProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonSetting;

/// Props of a [`NeonSetting`].
pub struct NeonSettingProps {
    pub title: String,
    /// What the setting does, in a short plain sentence.
    pub description: String,
    pub control: Box<dyn SceneList>,
    /// Whether the control goes under the words, full width, rather than
    /// beside them.
    pub wide: bool,
}

impl Default for NeonSettingProps {
    fn default() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            control: Box::new(bsn_list! {}),
            wide: false,
        }
    }
}

impl NeonSetting {
    fn scene(props: NeonSettingProps) -> impl Scene {
        let (direction, align) = if props.wide {
            (FlexDirection::Column, AlignItems::Stretch)
        } else {
            (FlexDirection::Row, AlignItems::Center)
        };
        let description = (!props.description.is_empty()).then(|| {
            bsn_list! { @theme::text(props.description, theme::FONT_SM, Tint::TEXT_MUTED) }
        });
        bsn! {
            Node {
                flex_direction: direction,
                align_items: align,
                column_gap: theme::SP_MD,
                row_gap: theme::SP_SM,
                padding: UiRect::vertical(theme::SP_SM),
            }
            Children [
                // The words take the room left, and wrap.
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.,
                    flex_shrink: 1.,
                    flex_basis: px(0),
                    min_width: px(0),
                    row_gap: px(2),
                }
                Children [
                    @theme::text(props.title, theme::FONT_MD, Tint::TEXT)
                    --
                    {description}
                ]
                --
                Node { flex_shrink: 0., flex_direction: FlexDirection::Column }
                Children [ {props.control} ]
            ]
        }
    }
}

/// Stops Esc coming up at the dialog, before Bevy's backdrop: that closes
/// the modal on Esc down and up alike, so the key that opened a modal (a
/// game's pause), let go once it is open, closed it again. A global
/// observer runs at every step of a key's way up, ahead of the entity's
/// own observers.
fn keep_escape_release_from_backdrop(
    mut key: On<FocusedInput<KeyboardInput>>,
    dialogs: Query<(), With<ModalDialog>>,
) {
    let input = &key.event().input;
    if input.key_code == KeyCode::Escape
        && input.state == ButtonState::Released
        && dialogs.contains(key.event_target())
    {
        key.propagate(false);
    }
}

pub(crate) struct ContainersPlugin;

impl Plugin for ContainersPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(keep_escape_release_from_backdrop)
            .register_type::<NeonModal>()
            .register_type::<NeonHeader>()
            .register_type::<NeonCallout>()
            .register_type::<NeonSetting>();
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::{InputPlugin, keyboard::Key},
        input_focus::{InputDispatchPlugin, InputFocus},
        ui_widgets::{ModalDialogPlugin, RequestClose},
        window::PrimaryWindow,
    };

    use super::*;

    #[derive(Resource, Default)]
    struct Closes(usize);

    /// Esc closes a modal as it goes down, and not again as it comes up.
    #[test]
    fn esc_closes_a_modal_going_down_only() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            InputPlugin,
            InputDispatchPlugin,
            ModalDialogPlugin,
            ContainersPlugin,
        ))
        .init_resource::<InputFocus>()
        .init_resource::<Closes>();
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let barrier = app
            .world_mut()
            .spawn(ModalDialogBarrier)
            .observe(|mut close: On<RequestClose>, mut closes: ResMut<Closes>| {
                close.propagate(false);
                closes.0 += 1;
            })
            .id();
        let dialog = app.world_mut().spawn((ModalDialog, ChildOf(barrier))).id();
        let button = app.world_mut().spawn(ChildOf(dialog)).id();
        app.update();
        *app.world_mut().resource_mut::<InputFocus>() = InputFocus::from_entity(button);

        let mut esc = |state| {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::Escape,
                logical_key: Key::Escape,
                state,
                text: None,
                repeat: false,
                window,
            });
            app.update();
            std::mem::take(&mut app.world_mut().resource_mut::<Closes>().0)
        };
        assert_eq!(esc(ButtonState::Pressed), 1, "down");
        assert_eq!(esc(ButtonState::Released), 0, "up");
    }
}
