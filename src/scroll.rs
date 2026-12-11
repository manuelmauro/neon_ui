//! [`NeonScroll`]: a column that scrolls by touch drag and by mouse wheel,
//! for content that may not fit: long screens, and any screen at a large
//! [`TextScale`](crate::theme::TextScale).
//!
//! On a touch screen a drag that starts on a control must scroll, not
//! press it. So controls inside a scroll activate on a tap, as native
//! lists do, rather than on press: the kit takes their
//! `ActivateOnPress` away. Once a drag passes [`DRAG_SLOP`] the scroll
//! takes the gesture, and the control under the finger lets go without
//! activating; a drag that goes sideways is left to a swipe around the
//! scroll (a [`PageSwipe`](crate::headless::PageSwipe)). Dragged past its top or bottom, the scroll lights that
//! edge (see [`overscroll`](crate::overscroll)).

use bevy::{
    input::touch::{TouchInput, TouchPhase},
    picking::events::{PointerDrag, PointerDragEnd},
    prelude::*,
    ui::{Checked, InteractionDisabled, Pressed, UiScale},
    ui_widgets::{
        Activate, ActivateOnPress, Button, Checkbox, RadioButton, RadioGroup, ScrollArea,
        ValueChange,
    },
};

use crate::{
    overscroll::{Edge, Overscroll},
    skin::TouchPress,
};

/// How far, in dp, a finger moves before a press becomes a scroll.
pub const DRAG_SLOP: f32 = 8.0;

/// A column whose content scrolls vertically when it overflows: by touch
/// drag, mouse wheel or trackpad. Give it a bounded height (a fixed one,
/// or `flex_grow` with `min_height: px(0)` in a column) for it to have
/// anything to scroll.
///
/// ```ignore
/// bsn! {
///     @NeonScroll
///     Node { flex_grow: 1., min_height: px(0) }
///     Children [ /* rows */ ]
/// }
/// ```
#[derive(SceneComponent, Clone, Default, Reflect)]
#[scene(NeonScrollProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonScroll;

/// Props of a [`NeonScroll`]; it has none of its own.
#[derive(Default)]
pub struct NeonScrollProps {}

impl NeonScroll {
    fn scene(_: NeonScrollProps) -> impl Scene {
        bsn! {
            ScrollArea
            ScrollDrag
            Overscroll
            Node {
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
            }
            on(drag_scroll)
            on(end_drag)
        }
    }
}

/// How far the current drag on a [`NeonScroll`] has gone, and whether it
/// has become a scroll.
#[derive(Component, Clone, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct ScrollDrag {
    /// How far the drag went, in dp, until it picks its way.
    travelled: Vec2,
    scrolling: bool,
    /// The drag went sideways: it is not the scroll's, but a swipe's
    /// around it.
    sideways: bool,
    /// The control the drag started on, held off while the scroll runs.
    held: Option<Entity>,
}

/// A control inside a [`NeonScroll`]: it activates on a tap, not on press.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct TapToActivate;

/// A control a scroll or swipe took the gesture from: disabled until the
/// drag ends, so the release doesn't activate it, but still looking
/// enabled.
///
/// A hold shares `InteractionDisabled` with whoever locks the control, so
/// it never takes a lock away: it holds only an enabled control, and a
/// lock or unlock during the hold is kept for when it lets go.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct HeldByScroll {
    /// Whether the control was locked during the hold, and stays disabled
    /// when the hold lets go.
    pub locked: bool,
}

/// Holds off `control`, the target of a gesture a scroll or swipe took:
/// its release must not activate it. A locked control refuses it anyway,
/// and isn't held.
pub(crate) fn hold(mut control: EntityWorldMut) {
    if control.contains::<InteractionDisabled>() {
        return;
    }
    control.remove::<Pressed>();
    // The marker before the hold, so the hold's own insert doesn't read
    // as a lock (see `lock_held`).
    control.insert(InteractionDisabled);
    control.insert(HeldByScroll::default());
}

/// Lets go of a held control: enabled again, unless locked meanwhile.
pub(crate) fn release(mut control: EntityWorldMut) {
    if let Some(held) = control.take::<HeldByScroll>()
        && !held.locked
    {
        control.remove::<InteractionDisabled>();
    }
}

/// A control locked while held stays disabled when the hold lets go.
fn lock_held(insert: On<Insert<InteractionDisabled>>, mut held: Query<&mut HeldByScroll>) {
    if let Ok(mut held) = held.get_mut(insert.entity) {
        held.locked = true;
    }
}

/// A control unlocked while held is enabled when the hold lets go; until
/// then the hold keeps it from activating.
fn unlock_held(remove: On<Remove<InteractionDisabled>>, mut commands: Commands) {
    let entity = remove.entity;
    commands
        .entity(entity)
        .queue_silenced(|mut control: EntityWorldMut| {
            // Gone: the hold let go (which removes `HeldByScroll` first), or the
            // control was despawned.
            if control.take::<HeldByScroll>().is_none() {
                return;
            }
            control.insert(InteractionDisabled);
            control.insert(HeldByScroll { locked: false });
        });
}

/// Buttons, checkboxes and radio buttons: the controls a scroll knows of.
pub(crate) type Controls<'w, 's> =
    Query<'w, 's, (), Or<(With<Button>, With<Checkbox>, With<RadioButton>)>>;

/// Tapped controls that may have missed their click: still pressed, by a
/// touch, and not held off by a scroll.
type PressedTaps<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static TouchPress,
        Has<Checkbox>,
        Has<RadioButton>,
        Has<Checked>,
    ),
    (
        With<TapToActivate>,
        With<Pressed>,
        Without<InteractionDisabled>,
    ),
>;

/// The control `entity` is, or is inside.
pub(crate) fn control_of(
    entity: Entity,
    parents: &Query<&ChildOf>,
    controls: &Controls,
) -> Option<Entity> {
    std::iter::once(entity)
        .chain(parents.iter_ancestors(entity))
        .find(|&e| controls.contains(e))
}

/// Scrolls by the drag once it passes [`DRAG_SLOP`], and holds off the
/// control the drag started on.
fn drag_scroll(
    mut drag: On<PointerDrag>,
    mut scrolls: Query<(
        &mut ScrollDrag,
        &mut ScrollPosition,
        &mut Overscroll,
        &ComputedNode,
    )>,
    parents: Query<&ChildOf>,
    controls: Controls,
    ui_scale: Res<UiScale>,
    mut commands: Commands,
) {
    let Ok((mut state, mut position, mut overscroll, node)) = scrolls.get_mut(drag.entity) else {
        return;
    };
    if state.sideways {
        return;
    }
    let scale = ui_scale.0.max(f32::EPSILON);
    let delta = drag.delta / scale;
    if !state.scrolling {
        // Until the drag picks its way, a swipe around the scroll follows
        // it too, and both pick the same way at the same slop.
        state.travelled += delta;
        if state.travelled.length() < DRAG_SLOP {
            return;
        }
        if state.travelled.x.abs() > state.travelled.y.abs() {
            state.sideways = true;
            return;
        }
        state.scrolling = true;
        if let Some(control) = control_of(drag.original_event_target(), &parents, &controls) {
            commands.entity(control).queue_silenced(hold);
            state.held = Some(control);
        }
    }
    // An inner scroll takes the drag; outer ones don't move with it.
    drag.propagate(false);
    let visible = node.size().y * node.inverse_scale_factor;
    let content = node.content_size().y * node.inverse_scale_factor;
    let max = (content - visible).max(0.0);
    position.y = overscroll.scroll(position.y, max, -delta.y, Edge::Top, Edge::Bottom);
}

/// Lets go of the held control when the drag ends. Picking sends the
/// release's click before the drag's end, so the control has already
/// refused it.
fn end_drag(
    end: On<PointerDragEnd>,
    mut scrolls: Query<(&mut ScrollDrag, &mut Overscroll)>,
    mut commands: Commands,
) {
    let Ok((mut state, mut overscroll)) = scrolls.get_mut(end.entity) else {
        return;
    };
    overscroll.release();
    // Swipes and scrolls around this one followed the drag until it
    // picked its way: they hear its end too.
    if let Some(control) = state.held.take() {
        commands.entity(control).queue_silenced(release);
    }
    *state = ScrollDrag::default();
}

/// Makes controls inside a scroll activate on a tap rather than on press.
pub(crate) fn tap_inside_scrolls(
    added: Query<Entity, Added<ActivateOnPress>>,
    parents: Query<&ChildOf>,
    scrolls: Query<(), With<NeonScroll>>,
    mut commands: Commands,
) {
    for entity in &added {
        if parents.iter_ancestors(entity).any(|e| scrolls.contains(e)) {
            commands
                .entity(entity)
                .remove::<ActivateOnPress>()
                .insert(TapToActivate);
        }
    }
}

/// Activates tapped controls whose tap picking missed.
///
/// Picking sends `Release` (and so `Click`) to what the pointer hovered
/// the frame before. A tap that starts and ends within one frame has no
/// frame before, so the control never hears its click. A control that
/// should activate on a tap and is still pressed when its touch ends, and
/// not held by a scroll, missed it: activate it here. This runs before the
/// kit's release of quick taps clears the press (see `SkinPlugin`).
pub(crate) fn activate_missed_taps(
    mut touches: MessageReader<TouchInput>,
    pressed: PressedTaps,
    parents: Query<&ChildOf>,
    groups: Query<(), With<RadioGroup>>,
    mut commands: Commands,
) {
    for touch in touches.read() {
        if !matches!(touch.phase, TouchPhase::Ended) {
            continue;
        }
        for (entity, press, checkbox, radio, checked) in &pressed {
            if press.0 != touch.id {
                continue;
            }
            if radio {
                // As Bevy's radio button does on a click: it reports being
                // checked, and its group which one is.
                if checked {
                    continue;
                }
                commands.trigger(ValueChange {
                    source: entity,
                    value: true,
                    is_final: true,
                });
                if let Some(group) = parents.iter_ancestors(entity).find(|&e| groups.contains(e)) {
                    commands.trigger(ValueChange {
                        source: group,
                        value: entity,
                        is_final: true,
                    });
                }
            } else if checkbox {
                commands.trigger(ValueChange {
                    source: entity,
                    value: !checked,
                    is_final: true,
                });
            } else {
                commands.trigger(Activate { entity });
            }
        }
    }
}

pub(crate) struct ScrollPlugin;

impl Plugin for ScrollPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonScroll>()
            .register_type::<ScrollDrag>()
            .register_type::<TapToActivate>()
            .register_type::<HeldByScroll>()
            .add_systems(PreUpdate, tap_inside_scrolls)
            .add_observer(lock_held)
            .add_observer(unlock_held);
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::InputPlugin, input_focus::InputFocusPlugin, scene::ScenePlugin, ui::UiScale,
    };

    use super::*;
    use crate::{NeonUiPlugin, controls::NeonTextButton};

    #[derive(Resource, Default)]
    struct Activated(usize);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            ScenePlugin,
            InputPlugin,
            InputFocusPlugin,
            NeonUiPlugin,
        ))
        .init_resource::<UiScale>()
        .init_resource::<Activated>()
        .init_asset::<Font>()
        .add_message::<TouchInput>()
        .add_observer(|_: On<Activate>, mut activated: ResMut<Activated>| activated.0 += 1);
        app
    }

    fn button(app: &mut App) -> Entity {
        app.world_mut().commands().spawn_scene(bsn! {
            @NeonScroll
            Children [ @NeonTextButton { @label: "OK" } ]
        });
        app.update();
        app.update();
        app.world_mut()
            .query_filtered::<Entity, With<Button>>()
            .single(app.world())
            .unwrap()
    }

    fn end_touch(app: &mut App, id: u64) {
        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Ended,
            position: Vec2::ZERO,
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
        app.update();
    }

    #[test]
    fn controls_in_a_scroll_activate_on_a_tap() {
        let mut app = app();
        let button = button(&mut app);
        let world = app.world();
        assert!(!world.entity(button).contains::<ActivateOnPress>());
        assert!(world.entity(button).contains::<TapToActivate>());
    }

    /// A tap too quick for picking to click still activates its control,
    /// once; one a scroll held off doesn't.
    #[test]
    fn a_missed_tap_activates_and_a_held_one_does_not() {
        let mut app = app();
        let button = button(&mut app);
        app.world_mut()
            .entity_mut(button)
            .insert((Pressed, TouchPress(7)));
        end_touch(&mut app, 3);
        assert_eq!(app.world().resource::<Activated>().0, 0, "another touch");
        end_touch(&mut app, 7);
        assert_eq!(app.world().resource::<Activated>().0, 1);
        assert!(!app.world().entity(button).contains::<Pressed>());
        end_touch(&mut app, 7);
        assert_eq!(app.world().resource::<Activated>().0, 1, "released");

        app.world_mut().entity_mut(button).insert((
            Pressed,
            TouchPress(8),
            InteractionDisabled,
            HeldByScroll::default(),
        ));
        end_touch(&mut app, 8);
        assert_eq!(app.world().resource::<Activated>().0, 1, "held");
    }

    /// A missed tap on a checkbox in a scroll toggles it.
    #[test]
    fn a_missed_tap_toggles_a_checkbox() {
        use crate::controls::NeonCheckbox;

        #[derive(Resource, Default)]
        struct Changed(Vec<bool>);

        let mut app = app();
        app.init_resource::<Changed>().add_observer(
            |change: On<ValueChange<bool>>, mut changed: ResMut<Changed>| {
                changed.0.push(change.value);
            },
        );
        app.world_mut().commands().spawn_scene(bsn! {
            @NeonScroll
            Children [ @NeonCheckbox { @label: "SOUND" } ]
        });
        app.update();
        app.update();
        let checkbox = app
            .world_mut()
            .query_filtered::<Entity, With<Checkbox>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(checkbox)
            .insert((Pressed, TouchPress(4)));
        end_touch(&mut app, 4);
        app.world_mut()
            .entity_mut(checkbox)
            .insert((Pressed, TouchPress(4), Checked));
        end_touch(&mut app, 4);
        assert_eq!(app.world().resource::<Changed>().0, [true, false]);
    }

    /// A missed tap on an option of a choice in a scroll chooses it.
    #[test]
    fn a_missed_tap_chooses_an_option() {
        use crate::controls::{ChoiceOption, NeonChoice};

        let mut app = app();
        app.world_mut().commands().spawn_scene(bsn! {
            @NeonScroll
            Children [ @NeonChoice { @options: vec!["A".into(), "B".into()] } ]
        });
        app.update();
        app.update();
        let world = app.world_mut();
        let second = world
            .query::<(Entity, &ChoiceOption)>()
            .iter(world)
            .find(|(_, option)| option.0 == 1)
            .unwrap()
            .0;
        assert!(!world.entity(second).contains::<ActivateOnPress>());
        world.entity_mut(second).insert((Pressed, TouchPress(5)));
        end_touch(&mut app, 5);
        let world = app.world_mut();
        let choice = world.query::<&NeonChoice>().single(world).unwrap();
        assert_eq!(choice.selected, 1);
    }

    fn touch() -> bevy::picking::events::Pointer {
        use bevy::{
            camera::NormalizedRenderTarget,
            picking::pointer::{Location, PointerId},
        };
        let location = Location {
            target: NormalizedRenderTarget::None {
                width: 400,
                height: 800,
            },
            position: Vec2::ZERO,
        };
        bevy::picking::events::Pointer::new(PointerId::Touch(1), location)
    }

    fn drag_by(app: &mut App, on: Entity, delta: Vec2) {
        app.world_mut().trigger(PointerDrag {
            entity: on,
            pointer: touch(),
            button: bevy::picking::pointer::PointerButton::Primary,
            distance: Vec2::ZERO,
            delta,
        });
        app.update();
    }

    fn drag(app: &mut App, on: Entity, dy: f32) {
        drag_by(app, on, Vec2::new(0.0, dy));
    }

    fn end_drag_on(app: &mut App, on: Entity) {
        app.world_mut().trigger(PointerDragEnd {
            entity: on,
            pointer: touch(),
            button: bevy::picking::pointer::PointerButton::Primary,
            distance: Vec2::ZERO,
        });
        app.update();
    }

    /// A paged list in a scroll: its `PageSwipe` area holds a pager at
    /// page 1 of 3 and a button, inside a scroll 200 dp taller than it is.
    fn paged(app: &mut App) -> (Entity, Entity, Entity) {
        use crate::headless::{PageSwipe, Pager};
        app.world_mut().commands().spawn_scene(bsn! {
            @NeonScroll
            Children [
                PageSwipe
                Node
                Children [
                    Pager { page: 1, pages: 3 }
                    --
                    @NeonTextButton { @label: "ROW" }
                ]
            ]
        });
        app.update();
        let world = app.world_mut();
        let scroll = world
            .query_filtered::<Entity, With<NeonScroll>>()
            .single(world)
            .unwrap();
        let pager = world
            .query_filtered::<Entity, With<Pager>>()
            .single(world)
            .unwrap();
        let button = world
            .query_filtered::<Entity, With<Button>>()
            .single(world)
            .unwrap();
        let mut node = world.get_mut::<ComputedNode>(scroll).unwrap();
        node.size = Vec2::new(200.0, 200.0);
        node.content_size = Vec2::new(200.0, 400.0);
        node.inverse_scale_factor = 1.0;
        (scroll, pager, button)
    }

    /// A sideways drag on a scroll is left to a swipe around it: the page
    /// turns and the scroll stays put. Up or down, the scroll takes it.
    #[test]
    fn a_scroll_leaves_sideways_drags_to_a_swipe_around_it() {
        use crate::headless::{PageSwipe, Pager};

        let mut app = app();
        app.world_mut().commands().spawn_scene(bsn! {
            PageSwipe
            Pager { pages: 2 }
            Node
            Children [
                @NeonScroll
                Children [ @NeonTextButton { @label: "ROW" } ]
            ]
        });
        app.update();
        let world = app.world_mut();
        let scroll = world
            .query_filtered::<Entity, With<NeonScroll>>()
            .single(world)
            .unwrap();
        let pager = world
            .query_filtered::<Entity, With<Pager>>()
            .single(world)
            .unwrap();
        let button = world
            .query_filtered::<Entity, With<Button>>()
            .single(world)
            .unwrap();
        let mut node = world.get_mut::<ComputedNode>(scroll).unwrap();
        node.size = Vec2::new(200.0, 200.0);
        node.content_size = Vec2::new(200.0, 400.0);
        node.inverse_scale_factor = 1.0;

        drag_by(&mut app, button, Vec2::new(-5.0, -2.0));
        drag_by(&mut app, button, Vec2::new(-30.0, -4.0));
        drag_by(&mut app, button, Vec2::new(-30.0, -4.0));
        assert_eq!(scrolled(&app, scroll), 0.0, "the scroll stays put");
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "the swipe turns the page");

        drag_by(&mut app, button, Vec2::new(2.0, -9.0));
        drag_by(&mut app, button, Vec2::new(60.0, -20.0));
        assert!(scrolled(&app, scroll) > 0.0, "up: the scroll's");
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "and no page turns");
    }

    fn page(app: &App, pager: Entity) -> usize {
        app.world()
            .get::<crate::headless::Pager>(pager)
            .unwrap()
            .page
    }

    /// A sideways swipe turns the page, without scrolling or pressing the
    /// button it started on; up or down, the drag scrolls and turns
    /// nothing.
    #[test]
    fn a_sideways_swipe_turns_the_page_and_does_not_scroll() {
        let mut app = app();
        let (scroll, pager, button) = paged(&mut app);
        app.world_mut().entity_mut(button).insert(Pressed);

        drag_by(&mut app, button, Vec2::new(-30.0, 4.0));
        drag_by(&mut app, button, Vec2::new(-30.0, -6.0));
        assert_eq!(scrolled(&app, scroll), 0.0, "the scroll stays put");
        let held = app.world().entity(button);
        assert!(held.contains::<HeldByScroll>() && !held.contains::<Pressed>());
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 2, "to the left: the next page");
        assert!(!app.world().entity(button).contains::<HeldByScroll>());
        assert_eq!(app.world().resource::<Activated>().0, 0);

        drag_by(&mut app, button, Vec2::new(-60.0, 0.0));
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 2, "no page past the last");

        drag_by(&mut app, button, Vec2::new(30.0, 0.0));
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 2, "too short to turn");

        drag_by(&mut app, button, Vec2::new(60.0, 0.0));
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "to the right: the previous page");

        drag_by(&mut app, button, Vec2::new(4.0, -30.0));
        drag_by(&mut app, button, Vec2::new(60.0, -10.0));
        assert!(scrolled(&app, scroll) > 0.0, "up or down: the scroll's");
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "and it turns nothing");
    }

    /// A drag never unlocks a locked control: it isn't held, and stays
    /// locked after.
    #[test]
    fn a_drag_leaves_a_locked_control_locked() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);

        drag(&mut app, button, -30.0);
        assert!(scrolled(&app, scroll) > 0.0, "it still scrolls");
        assert!(!app.world().entity(button).contains::<HeldByScroll>());
        end_drag_on(&mut app, button);
        assert!(app.world().entity(button).contains::<InteractionDisabled>());
    }

    /// A control locked while held stays locked when the hold lets go; one
    /// locked and unlocked again is enabled, and held off until then.
    #[test]
    fn a_lock_during_a_hold_outlasts_it() {
        let mut app = app();
        let (_, button) = scroll(&mut app);

        drag(&mut app, button, -30.0);
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        end_drag_on(&mut app, button);
        let locked = app.world().entity(button);
        assert!(locked.contains::<InteractionDisabled>() && !locked.contains::<HeldByScroll>());

        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        drag(&mut app, button, -30.0);
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert!(
            app.world().entity(button).contains::<InteractionDisabled>(),
            "still held off"
        );
        end_drag_on(&mut app, button);
        let released = app.world().entity(button);
        assert!(
            !released.contains::<InteractionDisabled>() && !released.contains::<HeldByScroll>()
        );
    }

    /// A scroll whose content is 200 dp taller than it is.
    fn scroll(app: &mut App) -> (Entity, Entity) {
        let button = button(app);
        let scroll = app
            .world_mut()
            .query_filtered::<Entity, With<NeonScroll>>()
            .single(app.world())
            .unwrap();
        let mut node = app.world_mut().get_mut::<ComputedNode>(scroll).unwrap();
        // In physical pixels, at a scale factor of 2.
        node.size = Vec2::new(200.0, 200.0);
        node.content_size = Vec2::new(200.0, 600.0);
        node.inverse_scale_factor = 0.5;
        (scroll, button)
    }

    fn scrolled(app: &App, scroll: Entity) -> f32 {
        app.world().get::<ScrollPosition>(scroll).unwrap().y
    }

    /// A drag scrolls once it passes the slop, within the content, and
    /// holds off the control it started on until it ends.
    #[test]
    fn a_drag_past_the_slop_scrolls_and_holds_the_control_off() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        app.world_mut().entity_mut(button).insert(Pressed);

        drag(&mut app, button, -3.0);
        drag(&mut app, button, -4.0);
        assert_eq!(scrolled(&app, scroll), 0.0, "within the slop");
        assert!(app.world().entity(button).contains::<Pressed>());

        drag(&mut app, button, -5.0);
        assert_eq!(scrolled(&app, scroll), 5.0, "up the drag, past the slop");
        let held = app.world().entity(button);
        assert!(held.contains::<HeldByScroll>() && held.contains::<InteractionDisabled>());
        assert!(!held.contains::<Pressed>());

        drag(&mut app, button, 2.0);
        assert_eq!(scrolled(&app, scroll), 3.0, "and back down");
        drag(&mut app, button, -1000.0);
        assert_eq!(scrolled(&app, scroll), 200.0, "no further than the content");
        let pulled = |app: &App| {
            app.world()
                .get::<Overscroll>(scroll)
                .unwrap()
                .pulled(Edge::Bottom)
        };
        assert_eq!(pulled(&app), 803.0, "the rest pulls past the bottom");
        drag(&mut app, button, 800.0);
        assert_eq!(
            scrolled(&app, scroll),
            200.0,
            "dragging back gives the pull back first"
        );
        drag(&mut app, button, 1000.0);
        assert_eq!(scrolled(&app, scroll), 0.0, "no further than the top");
        drag(&mut app, button, -100.0);
        assert_eq!(scrolled(&app, scroll), 0.0, "still giving the pull back");

        end_drag_on(&mut app, button);
        let released = app.world().entity(button);
        assert!(!released.contains::<HeldByScroll>());
        assert!(!released.contains::<InteractionDisabled>());
        let overscroll = app.world().get::<Overscroll>(scroll).unwrap();
        assert_eq!(
            overscroll.pulled(Edge::Top),
            0.0,
            "letting go lets the pull go"
        );

        // A new drag starts within the slop again.
        drag(&mut app, button, -7.0);
        assert_eq!(scrolled(&app, scroll), 0.0);
        drag(&mut app, button, -3.0);
        assert_eq!(scrolled(&app, scroll), 3.0, "past the slop: it scrolls");
    }

    /// A drag of exactly the slop is a scroll.
    #[test]
    fn a_drag_of_the_slop_scrolls() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        drag(&mut app, button, -DRAG_SLOP);
        assert_eq!(scrolled(&app, scroll), DRAG_SLOP);
    }

    /// Drags are in window pixels; the scroll moves in the UI's dp.
    #[test]
    fn a_drag_scrolls_in_the_uis_units() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        app.insert_resource(UiScale(0.5));
        drag(&mut app, button, -10.0);
        drag(&mut app, button, -10.0);
        // The first drag (20 dp) passes the slop and scrolls too.
        assert_eq!(scrolled(&app, scroll), 40.0);
    }

    /// The control a scroll holds off keeps its enabled look.
    #[test]
    fn a_held_control_looks_enabled() {
        let mut app = app();
        let button = button(&mut app);
        hold(app.world_mut().entity_mut(button));
        for _ in 0..30 {
            app.update();
        }
        // The disabled look's frame is fainter than the idle one's.
        let idle = crate::theme::Palette::NEON.edge;
        let border = app.world().get::<BorderColor>(button).unwrap();
        assert_eq!(border.right, idle);
        app.world_mut().entity_mut(button).remove::<HeldByScroll>();
        for _ in 0..30 {
            app.update();
        }
        let border = app.world().get::<BorderColor>(button).unwrap();
        assert_ne!(border.right, idle, "disabled for real");
    }
}
