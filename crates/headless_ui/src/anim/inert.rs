//! What makes the nodes under a fade inert besides what the fade holds
//! back of them: letting go of the focus on one.

use bevy::{input_focus::InputFocus, prelude::*};

use super::FadeOut;
use crate::popup::UiTree;

/// Lets go of the focus on a node under a fade, its own or one around it.
/// In `PostUpdate`, after a menu has put focus on what it opens and before
/// Bevy sends the frame's focus events and the focus rings are drawn, for
/// focus put there or a fade begun before; and in `PreUpdate`, before keys
/// are sent to what has focus, for a node moved under a fade or focused
/// later in the frame before.
pub(super) fn let_go_of_faded_focus(
    focus: Option<ResMut<InputFocus>>,
    tree: UiTree,
    fades: Query<(), With<FadeOut>>,
) {
    if let Some(mut focus) = focus
        && let Some(focused) = focus.get()
        && tree.up(focused).any(|e| fades.contains(e))
    {
        focus.clear();
    }
}

/// The nodes under a fade are inert, as HTML's `inert` attribute makes
/// them: no input reaches them, navigation passes them by, focus on one
/// is let go, and screen readers don't see them; until the fade is taken
/// away.
#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::a11y::HiddenFromScreenReaders;
    use crate::focus::{FocusIndicator, FocusPlugin};
    use bevy::{
        a11y::AccessibilityNode,
        ecs::system::RunSystemOnce,
        input::{
            ButtonState,
            keyboard::{Key, KeyboardInput},
        },
        input_focus::{
            FocusCause, InputDispatchPlugin, InputFocus, InputFocusVisible,
            directional_navigation::DirectionalNavigationPlugin,
            tab_navigation::{TabGroup, TabIndex, TabNavigationPlugin},
        },
        math::CompassOctant,
        ui::{
            UiSystems,
            auto_directional_navigation::{AutoDirectionalNavigation, AutoDirectionalNavigator},
        },
        ui_widgets::{Activate, Button},
    };

    /// How often a button has been activated.
    #[derive(Component, Default)]
    struct Activations(u32);

    /// Three buttons in a row, on the keyboard (tab indices 1, 2 and 3,
    /// so a button put back with the default index would go first) and
    /// on the arrows; the middle one, `b`, in a `card` of its own.
    struct Row {
        a: Entity,
        card: Entity,
        b: Entity,
        c: Entity,
    }

    fn row(app: &mut App) -> Row {
        let row = Node {
            flex_direction: FlexDirection::Row,
            ..default()
        };
        let row = app.world_mut().spawn((row, TabGroup::new(0))).id();
        let button = |app: &mut App, index: i32, parent: Entity| {
            let node = Node {
                width: Val::Px(100.0),
                height: Val::Px(50.0),
                ..default()
            };
            app.world_mut()
                .spawn((
                    node,
                    Button,
                    TabIndex(index),
                    FocusIndicator,
                    AutoDirectionalNavigation::default(),
                    Activations::default(),
                    ChildOf(parent),
                ))
                .id()
        };
        let a = button(app, 1, row);
        let card = app.world_mut().spawn((Node::default(), ChildOf(row))).id();
        let b = button(app, 2, card);
        let c = button(app, 3, row);
        ui_testkit::frames(app, 2);
        Row { a, card, b, c }
    }

    fn app() -> (App, Row) {
        let mut app = ui_testkit::layout_app(
            400,
            800,
            (
                AnimPlugin,
                FocusPlugin,
                InputDispatchPlugin,
                TabNavigationPlugin,
                DirectionalNavigationPlugin,
            ),
        );
        app.add_observer(|on: On<Activate>, mut counts: Query<&mut Activations>| {
            counts.get_mut(on.entity).unwrap().0 += 1;
        });
        let row = row(&mut app);
        (app, row)
    }

    fn activations(app: &App, entity: Entity) -> u32 {
        app.world().get::<Activations>(entity).unwrap().0
    }

    fn focused(app: &App) -> Option<Entity> {
        app.world().resource::<InputFocus>().get()
    }

    /// Focuses `entity` as the keyboard would, with its ring showing.
    fn focus(app: &mut App, entity: Entity) {
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(entity, FocusCause::Navigated);
        app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
        app.update();
    }

    /// Presses and lets go of `key`, a frame each, as a keyboard does.
    fn tap(app: &mut App, key_code: KeyCode, logical_key: Key) {
        let window = ui_testkit::one::<Window>(app);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: logical_key.clone(),
                state,
                text: None,
                repeat: false,
                window,
            });
            app.update();
        }
    }

    fn east(app: &mut App) {
        app.world_mut()
            .run_system_once(|mut nav: AutoDirectionalNavigator| {
                let _ = nav.navigate(CompassOctant::East);
            })
            .unwrap();
    }

    fn ringed(app: &App, entity: Entity) -> bool {
        app.world().get::<Outline>(entity).is_some()
    }

    fn fade(app: &mut App, entity: Entity, seconds: f32) {
        app.world_mut()
            .entity_mut(entity)
            .insert(FadeOut::new(seconds, AfterFade::Stay));
    }

    /// A node on its way out takes no keys: the Enter and Space that
    /// activated it before the fade, sent to what has focus, reach
    /// nothing once it has begun, though it is still mostly opaque.
    ///
    /// Wrong answer: keeping it off the pointer alone (`Pickable`), which
    /// leaves focus on it, and the keys with it. Ruled out by: the same
    /// Enter activating it once before the fade, and never after.
    #[test]
    fn a_fading_node_takes_no_keys() {
        let (mut app, Row { a, b, c, .. }) = app();
        focus(&mut app, b);
        tap(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(activations(&app, b), 1, "activated before the fade");
        fade(&mut app, b, 10.0);
        app.update();
        tap(&mut app, KeyCode::Enter, Key::Enter);
        tap(&mut app, KeyCode::Space, Key::Space);
        assert_eq!(activations(&app, b), 1, "not after");
        assert_eq!((activations(&app, a), activations(&app, c)), (0, 0));
    }

    /// Tab passes a faded node by, there and back.
    ///
    /// Wrong answer: letting go of focus on a faded node but leaving it
    /// in the tab order, so Tab lands on it (and loses focus there).
    /// Ruled out by: Tab from `a` going to `b` before the fade and to
    /// `c` after, and on from `c` round to `a`.
    #[test]
    fn a_faded_node_leaves_the_tab_order() {
        let (mut app, Row { a, b, c, .. }) = app();
        focus(&mut app, a);
        tap(&mut app, KeyCode::Tab, Key::Tab);
        assert_eq!(focused(&app), Some(b), "in the tab order before");
        fade(&mut app, b, 0.0);
        focus(&mut app, a);
        tap(&mut app, KeyCode::Tab, Key::Tab);
        assert_eq!(focused(&app), Some(c));
        tap(&mut app, KeyCode::Tab, Key::Tab);
        assert_eq!(focused(&app), Some(a));
    }

    /// The arrows pass a faded node by.
    ///
    /// Wrong answer: leaving it to automatic directional navigation,
    /// which goes to the nearest node that way. Ruled out by: east of
    /// `a` being `b` before the fade and `c` after.
    #[test]
    fn a_faded_node_leaves_directional_navigation() {
        let (mut app, Row { a, b, c, .. }) = app();
        focus(&mut app, a);
        east(&mut app);
        assert_eq!(focused(&app), Some(b), "on the arrows before");
        fade(&mut app, b, 0.0);
        focus(&mut app, a);
        east(&mut app);
        assert_eq!(focused(&app), Some(c));
    }

    /// Focus on a node under a node that begins to fade is let go, as
    /// HTML lets go of focus on what can no longer take it, and its ring
    /// goes in that frame.
    ///
    /// Wrong answers: letting go of focus only on the faded node itself,
    /// not on what is under it; and letting go after the focus rings
    /// are drawn, which shows the ring for a frame around a node that a
    /// fade of no time has cleared. Ruled out by: the fade put on the
    /// card around the focused button, and the ring checked in the very
    /// next frame.
    #[test]
    fn focus_under_a_fade_is_let_go_as_it_begins() {
        let (mut app, Row { card, b, .. }) = app();
        focus(&mut app, b);
        assert!(ringed(&app, b), "ringed before");
        fade(&mut app, card, 0.0);
        app.update();
        assert_eq!(focused(&app), None);
        assert!(!ringed(&app, b), "the ring goes with it");
    }

    /// A fade elsewhere leaves focus and its ring alone.
    ///
    /// Wrong answer: letting go of focus whenever a fade begins.
    /// Ruled out by: `a` keeping focus and ring while `card` fades.
    #[test]
    fn a_fade_elsewhere_leaves_focus_alone() {
        let (mut app, Row { a, card, .. }) = app();
        focus(&mut app, a);
        fade(&mut app, card, 0.0);
        app.update();
        assert_eq!(focused(&app), Some(a));
        assert!(ringed(&app, a));
    }

    /// Focus put on a node already faded, as a game's own navigation
    /// might put it, is let go before its ring is drawn.
    ///
    /// Wrong answer: letting go of focus only as a fade begins or takes
    /// a node in. Ruled out by: focus put on `b` frames after its fade
    /// began, and the ring checked in that frame.
    #[test]
    fn focus_put_on_a_faded_node_is_let_go() {
        let (mut app, Row { b, .. }) = app();
        fade(&mut app, b, 0.0);
        ui_testkit::frames(&mut app, 2);
        focus(&mut app, b);
        assert_eq!(focused(&app), None);
        assert!(!ringed(&app, b));
    }

    /// Focus on a node moved under a fade late in a frame, after the
    /// rings are drawn, is let go before the next key.
    ///
    /// Wrong answer: letting go of focus only before the rings are
    /// drawn, before the fade takes in what comes late, in `Last`.
    /// Ruled out by: `c` moved under the faded card after
    /// `UiSystems::Content`, and Enter in the next frame.
    #[test]
    fn focus_on_a_node_moved_under_a_fade_late_is_let_go_before_the_next_key() {
        let (mut app, Row { card, c, .. }) = app();
        fade(&mut app, card, 0.0);
        focus(&mut app, c);
        app.add_systems(
            PostUpdate,
            (move |mut commands: Commands, mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    commands.entity(c).insert(ChildOf(card));
                }
            })
            .after(UiSystems::Content),
        );
        app.update();
        tap(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(focused(&app), None);
        assert_eq!(activations(&app, c), 0);
    }

    /// Screen readers don't see what is under a fade; taking the fade
    /// away shows them what they saw before, and only that.
    ///
    /// Wrong answer: showing every node to them again once the fade is
    /// gone. Ruled out by: `c`, hidden from them before it was moved
    /// under the fade, staying hidden after.
    #[test]
    fn a_faded_node_is_hidden_from_screen_readers() {
        let (mut app, Row { a, card, b, c }) = app();
        let hidden = |app: &App, e| app.world().get::<AccessibilityNode>(e).unwrap().is_hidden();
        app.world_mut()
            .get_mut::<AccessibilityNode>(c)
            .unwrap()
            .set_hidden();
        app.world_mut().entity_mut(c).insert(ChildOf(card));
        fade(&mut app, card, 0.0);
        app.update();
        assert!(hidden(&app, b) && hidden(&app, c));
        assert!(!hidden(&app, a), "the one outside");
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        app.update();
        assert!(!hidden(&app, b), "shown again");
        assert!(hidden(&app, c), "as it was");
    }

    /// Taking a fade away puts its nodes back in the tab order, where
    /// they were, and on the arrows.
    ///
    /// Wrong answers: taking them out for good, or putting them back
    /// with the default tab index. Ruled out by: Tab and east from `a`
    /// going to `b` again (with the default index 0, `b` would come
    /// before `a`, and Tab go to `c`).
    #[test]
    fn taking_a_fade_away_makes_its_nodes_focusable_again() {
        let (mut app, Row { a, card, b, .. }) = app();
        fade(&mut app, card, 0.0);
        ui_testkit::frames(&mut app, 2);
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        focus(&mut app, a);
        tap(&mut app, KeyCode::Tab, Key::Tab);
        assert_eq!(focused(&app), Some(b), "by Tab");
        focus(&mut app, a);
        east(&mut app);
        assert_eq!(focused(&app), Some(b), "by the arrows");
        tap(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(activations(&app, b), 1, "and takes keys");
    }

    /// A tab list under a fade, its tab chosen meanwhile, has that tab
    /// selected and in the tab order once the fade is taken away, as
    /// Bevy's tabs have it: the chosen tab at index 0, the other at -1.
    ///
    /// Wrong answer: putting the tabs' indices back and leaving Bevy's
    /// tab list to work them out again only when something it watches
    /// changes, which putting them back is not. Ruled out by: nothing
    /// else changing after the fade is taken away.
    #[test]
    fn a_tab_list_faded_while_its_tab_is_chosen_selects_it_after() {
        use bevy::ui::Selected;
        use bevy::ui_widgets::{SelectedTab, Tab, TabList};
        let (mut app, Row { card, .. }) = app();
        let world = app.world_mut();
        let list = world
            .spawn((Node::default(), TabList::default(), ChildOf(card)))
            .id();
        let tabs = [0, 1].map(|_| world.spawn((Node::default(), Tab, ChildOf(list))).id());
        fade(&mut app, card, 10.0);
        ui_testkit::frames(&mut app, 2);
        app.world_mut()
            .entity_mut(list)
            .insert(SelectedTab(Some(tabs[1])));
        ui_testkit::frames(&mut app, 2);
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        ui_testkit::frames(&mut app, 3);
        let world = app.world();
        assert_eq!(
            tabs.map(|tab| world.get::<TabIndex>(tab).copied()),
            [Some(TabIndex(-1)), Some(TabIndex(0))]
        );
        assert_eq!(
            tabs.map(|tab| world.entity(tab).contains::<Selected>()),
            [false, true]
        );
    }

    fn tab(app: &mut App) {
        tap(app, KeyCode::Tab, Key::Tab);
    }

    /// A tab index put on a faded node meanwhile is held off it too, and
    /// the latest one written is the node's once the fade is taken away.
    ///
    /// Wrong answers: taking the tab index off only as the fade begins,
    /// which leaves one put there later live; and putting back the one
    /// from before the fade. Ruled out by: Tab from `a` going to `c` past
    /// `b` given index 2 under the fade, and, once `b` is given 5 and the
    /// fade taken away, Tab from `c` (3) going on to `b`, not round to `a`
    /// as with the 2 from before.
    #[test]
    fn a_tab_index_put_on_a_faded_node_is_held_off_then_put_back() {
        let (mut app, Row { a, card, b, c }) = app();
        fade(&mut app, card, 0.0);
        app.update();
        app.world_mut().entity_mut(b).insert(TabIndex(2));
        focus(&mut app, a);
        tab(&mut app);
        assert_eq!(focused(&app), Some(c), "held off");
        app.world_mut().entity_mut(b).insert(TabIndex(5));
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        app.update();
        focus(&mut app, c);
        tab(&mut app);
        assert_eq!(focused(&app), Some(b), "the latest written");
    }

    /// A node put on the arrows under a fade is held off them, and on them
    /// once the fade is taken away.
    ///
    /// Wrong answers: taking it off the arrows only as the fade begins,
    /// and putting back only what it had then (nothing). Ruled out by: the
    /// card around `b`, given `AutoDirectionalNavigation` under the fade,
    /// passed by east of `a`, and on the arrows after.
    #[test]
    fn a_node_put_on_the_arrows_under_a_fade_is_held_off_then_put_back() {
        let (mut app, Row { a, card, c, .. }) = app();
        fade(&mut app, card, 0.0);
        app.update();
        app.world_mut()
            .entity_mut(card)
            .insert(AutoDirectionalNavigation::default());
        focus(&mut app, a);
        east(&mut app);
        assert_eq!(focused(&app), Some(c), "held off");
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        app.update();
        assert!(
            app.world().get::<AutoDirectionalNavigation>(card).is_some(),
            "put back"
        );
    }

    fn hidden(app: &App, entity: Entity) -> bool {
        app.world()
            .get::<AccessibilityNode>(entity)
            .unwrap()
            .is_hidden()
    }

    /// The nodes shown to screen readers as Bevy last built the
    /// accessibility tree, in `PostUpdate`.
    #[derive(Resource, Default)]
    struct ReadOut(Vec<Entity>);

    fn watch_read_out(app: &mut App) {
        app.init_resource::<ReadOut>().add_systems(
            PostUpdate,
            (|nodes: Query<(Entity, &AccessibilityNode)>, mut read: ResMut<ReadOut>| {
                read.0 = nodes
                    .iter()
                    .filter(|(_, node)| !node.is_hidden())
                    .map(|(entity, _)| entity)
                    .collect();
            })
            .after(bevy::a11y::AccessibilitySystems::Update),
        );
    }

    fn read_out(app: &App, entity: Entity) -> bool {
        app.world().resource::<ReadOut>().0.contains(&entity)
    }

    /// An accessibility node put on a faded node, by the game or by Bevy,
    /// is hidden from screen readers before they are shown it, and once
    /// the fade is taken away is as it was put.
    ///
    /// Wrong answers: hiding the node there is as the fade begins, which
    /// leaves one put there later read; and showing them every node once
    /// the fade is gone. Ruled out by: `b` given a new node, read, and
    /// the card a hidden one, under the fade; an image under a fade given
    /// its node by Bevy later in the frame; and the card still hidden
    /// after.
    #[test]
    fn an_accessibility_node_put_under_a_fade_is_hidden() {
        let (mut app, Row { card, b, .. }) = app();
        watch_read_out(&mut app);
        let image = app
            .world_mut()
            .spawn((
                Node::default(),
                ImageNode::default(),
                FadeOut::new(0.0, AfterFade::Stay),
            ))
            .id();
        fade(&mut app, card, 0.0);
        app.update();
        let node = || AccessibilityNode::from(accesskit::Node::new(accesskit::Role::Button));
        app.world_mut().entity_mut(b).insert(node());
        let mut hidden_node = node();
        hidden_node.set_hidden();
        app.world_mut().entity_mut(card).insert(hidden_node);
        app.update();
        assert!(!read_out(&app, b), "b");
        assert!(hidden(&app, b) && hidden(&app, card));
        assert!(!read_out(&app, image) && hidden(&app, image), "the image");
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        app.world_mut().entity_mut(image).remove::<FadeOut>();
        app.update();
        assert!(!hidden(&app, b), "b as put");
        assert!(hidden(&app, card), "the card as put");
        assert!(!hidden(&app, image), "the image as Bevy put it");
    }

    /// A faded node shown to screen readers meanwhile is hidden again
    /// before they are shown it, and shown once the fade is taken away.
    ///
    /// Wrong answers: hiding it only as the fade begins; and putting back
    /// what it was before (hidden). Ruled out by: `c`, hidden before it
    /// was moved under the fade, shown by the game under it.
    #[test]
    fn a_faded_node_shown_to_screen_readers_is_hidden_again() {
        let (mut app, Row { card, c, .. }) = app();
        watch_read_out(&mut app);
        app.world_mut()
            .get_mut::<AccessibilityNode>(c)
            .unwrap()
            .set_hidden();
        app.world_mut().entity_mut(c).insert(ChildOf(card));
        fade(&mut app, card, 0.0);
        app.update();
        app.world_mut()
            .get_mut::<AccessibilityNode>(c)
            .unwrap()
            .clear_hidden();
        app.update();
        assert!(!read_out(&app, c) && hidden(&app, c), "held hidden");
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        app.update();
        assert!(!hidden(&app, c), "as written");
    }

    /// A fade and a decoration both keep a node from screen readers, and
    /// it is shown only once neither does.
    ///
    /// Wrong answers: the fade showing a node marked decoration while it
    /// faded as it goes; and the mark taken off a faded node showing it
    /// while it still fades. Ruled out by: `b` marked under the fade and
    /// hidden after it, and `c`, marked before, unmarked under the fade,
    /// hidden until the fade goes.
    #[test]
    fn a_fade_and_a_decoration_each_keep_a_node_from_screen_readers() {
        let (mut app, Row { card, b, c, .. }) = app();
        app.world_mut()
            .entity_mut(c)
            .insert((HiddenFromScreenReaders, ChildOf(card)));
        fade(&mut app, card, 0.0);
        app.update();
        app.world_mut()
            .entity_mut(b)
            .insert(HiddenFromScreenReaders);
        app.world_mut()
            .entity_mut(c)
            .remove::<HiddenFromScreenReaders>();
        app.update();
        assert!(hidden(&app, c), "unmarked, but faded");
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        app.update();
        assert!(hidden(&app, b), "marked, no longer faded");
        assert!(!hidden(&app, c), "neither");
    }

    /// A tree spawned under a fade, a node and one under it, is put back
    /// whole when the fade is taken away.
    ///
    /// Wrong answer: taking each newcomer over once for every newcomer
    /// above it, the second time finding it hidden and keeping it so.
    /// Ruled out by: the inner button shown again after.
    #[test]
    fn a_tree_spawned_under_a_fade_is_put_back_whole() {
        let (mut app, Row { card, .. }) = app();
        fade(&mut app, card, 0.0);
        app.update();
        let outer = app
            .world_mut()
            .spawn((Node::default(), Button, ChildOf(card)))
            .id();
        let inner = app
            .world_mut()
            .spawn((Node::default(), Button, ChildOf(outer)))
            .id();
        app.update();
        assert!(hidden(&app, outer) && hidden(&app, inner));
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        app.update();
        assert!(!hidden(&app, outer), "outer");
        assert!(!hidden(&app, inner), "inner");
    }

    /// A node spawned under a fade is inert from the frame it comes:
    /// focus it takes as it is spawned is let go before its ring is
    /// drawn, and screen readers aren't shown it.
    ///
    /// Wrong answer: making a newcomer inert only as the fade takes it
    /// in, in `Last`, after the rings are drawn and the accessibility tree
    /// built. Ruled out by: a button spawned with `AutoFocus` under the
    /// faded card, checked in that frame. The control: a button spawned
    /// beside the card, not under it, read and in the tab order in that
    /// frame.
    #[test]
    fn a_node_spawned_under_a_fade_is_inert_in_that_frame() {
        let (mut app, Row { a, card, .. }) = app();
        watch_read_out(&mut app);
        fade(&mut app, card, 0.0);
        app.update();
        app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
        let newcomer = app
            .world_mut()
            .spawn((
                Node {
                    width: Val::Px(100.0),
                    height: Val::Px(50.0),
                    ..default()
                },
                Button,
                TabIndex(0),
                FocusIndicator,
                bevy::input_focus::AutoFocus,
                ChildOf(card),
            ))
            .id();
        let row = app.world().get::<ChildOf>(a).unwrap().parent();
        let beside = app
            .world_mut()
            .spawn((Node::default(), Button, TabIndex(0), ChildOf(row)))
            .id();
        app.update();
        assert_eq!(focused(&app), None);
        assert!(!ringed(&app, newcomer), "no ring");
        assert!(!read_out(&app, newcomer), "not read");
        assert!(read_out(&app, beside), "the one beside read");
        assert!(app.world().get::<TabIndex>(beside).is_some());
    }

    /// Focus put on a node as its fade is taken away stays there: the
    /// node is no longer under a fade.
    ///
    /// Wrong answer: letting go of focus on a node the fade has yet to
    /// put back, in `Last`. Ruled out by: focus put on `b` in the frame
    /// the card's fade is taken away.
    #[test]
    fn focus_put_on_a_node_as_its_fade_goes_stays() {
        let (mut app, Row { card, b, .. }) = app();
        fade(&mut app, card, 0.0);
        ui_testkit::frames(&mut app, 2);
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        focus(&mut app, b);
        assert_eq!(focused(&app), Some(b));
        assert!(ringed(&app, b));
    }

    /// Focus a menu puts on a faded node as it opens is let go before the
    /// ring is drawn, and the node loses it in the frame it gained it.
    ///
    /// Wrong answer: letting go of focus at any point in `PostUpdate`
    /// before the rings are drawn, which may come before a menu sets it,
    /// or after Bevy sends the frame's focus events. Ruled out by: focus
    /// set in `MenuFocusSystem`, and `FocusLost` counted in that frame.
    #[test]
    fn focus_a_menu_puts_on_a_faded_node_is_let_go_in_that_frame() {
        use bevy::{
            input_focus::{FocusGained, FocusLost},
            ui_widgets::MenuFocusSystem,
        };
        #[derive(Resource, Default)]
        struct Seen(Vec<&'static str>);
        let (mut app, Row { b, .. }) = app();
        fade(&mut app, b, 0.0);
        ui_testkit::frames(&mut app, 2);
        app.init_resource::<Seen>()
            .add_observer(move |on: On<FocusGained>, mut seen: ResMut<Seen>| {
                if on.event_target() == b {
                    seen.0.push("gained");
                }
            })
            .add_observer(move |on: On<FocusLost>, mut seen: ResMut<Seen>| {
                if on.event_target() == b {
                    seen.0.push("lost");
                }
            });
        app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
        app.add_systems(
            PostUpdate,
            (move |mut focus: ResMut<InputFocus>, mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    focus.set(b, FocusCause::Navigated);
                }
            })
            .in_set(MenuFocusSystem),
        );
        app.update();
        assert_eq!(focused(&app), None);
        assert!(!ringed(&app, b));
        assert_eq!(app.world().resource::<Seen>().0, ["gained", "lost"]);
    }

    /// Tab and the arrows pass by what is under a faded node, not just the
    /// node itself.
    ///
    /// Wrong answer: holding back only the faded node's own tab index and
    /// arrows. Ruled out by: the fade put on the card around `b`.
    #[test]
    fn what_is_under_a_faded_node_leaves_navigation() {
        let (mut app, Row { a, card, c, .. }) = app();
        fade(&mut app, card, 0.0);
        focus(&mut app, a);
        tab(&mut app);
        assert_eq!(focused(&app), Some(c), "by Tab");
        focus(&mut app, a);
        east(&mut app);
        assert_eq!(focused(&app), Some(c), "by the arrows");
    }

    /// A node with no tab index before a fade has none after.
    ///
    /// Wrong answer: putting a default index back on every node. Ruled
    /// out by: the card, not in the tab order before, not in it after.
    #[test]
    fn a_fade_taken_away_gives_no_node_a_tab_index() {
        let (mut app, Row { card, .. }) = app();
        fade(&mut app, card, 0.0);
        ui_testkit::frames(&mut app, 2);
        app.world_mut().entity_mut(card).remove::<FadeOut>();
        app.update();
        assert!(app.world().get::<TabIndex>(card).is_none());
        assert!(app.world().get::<AutoDirectionalNavigation>(card).is_none());
    }
}
