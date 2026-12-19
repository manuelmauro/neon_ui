//! Animations a widget plays once: a fade out.

mod colours;
mod inert;

use bevy::{
    ecs::{change_detection::Tick, relationship::Relationship, system::SystemChangeTick},
    picking::Pickable,
    prelude::*,
};

use crate::a11y::HiddenFlag;
use crate::hold::{self, Held, HeldAs, Holdable, Keys, Record, hold_back};
use crate::popup::{PopupOf, UiTree};
use crate::schedule::UiPhase;
use colours::{ColourTracks, Painted, PaintedItem};

/// What becomes of a node once it has faded out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum AfterFade {
    /// It stays, transparent.
    #[default]
    Stay,
    /// It is despawned, with everything under it, in the frame the fade
    /// ends and before the UI is laid out, so what lies beside it closes
    /// up in that frame.
    Despawn,
}

/// Fades a node and everything under it to transparent over `seconds`,
/// eased in and out (smoothstep): every colour Bevy's UI draws them in,
/// each by its own alpha. That is
///
/// - [`BackgroundColor`], [`OuterColor`], each side of a [`BorderColor`],
///   the [`Outline`] (a focus ring), each stop of a [`BackgroundGradient`]
///   and of a [`BorderGradient`], each shadow of a [`BoxShadow`], and the
///   tint of an [`ImageNode`] (written without laying the screen out);
/// - [`TextColor`] (of text and its spans), [`TextShadow`],
///   [`TextBackgroundColor`], [`StrikethroughColor`], [`UnderlineColor`],
///   the colours of a [`TextCursorStyle`](bevy::text::TextCursorStyle),
///   and the tint of an [`InlineImage`].
///
/// Not faded is what Bevy draws in colours no component holds: a
/// [`ViewportNode`]'s camera image, which it draws untinted, and a
/// `UiMaterial`'s own uniforms, which only the material knows.
///
/// - It fades the colours they would have without it, so a skin easing to
///   another look meanwhile fades too instead of showing through. Each
///   colour is its own: a write to one shadow, stop or side leaves the
///   others as the fade has them, and what was written is put back when
///   the fade is taken away.
/// - A write to a component that is a colour and nothing else
///   ([`BackgroundColor`], [`OuterColor`], [`TextColor`],
///   [`TextBackgroundColor`], [`StrikethroughColor`], [`UnderlineColor`])
///   is known by its change tick, whatever colour it writes. In any other
///   component a colour is known as written by being other than the fade
///   left it, so one written just as the fade shows it, as a black ring
///   cleared to [`Color::NONE`] once the fade is over, is taken for the
///   fade's, and put back as it was before.
/// - Shadows and gradient stops move when one before them is taken away
///   or put in, and are known by what the fade left them as. That tells
///   them apart while the fade is under way, but not once it is over and
///   has left them all clear: shadows alike but for their alpha, one of
///   them taken away then, come back by place. A shadow or stop written
///   as the fade shows another of its component is taken for that one.
/// - Under the node is what is under it in the tree and the popups of all
///   that, and theirs (see [`PopupOf`]): an open dropdown's list fades and
///   is inert with the screen the dropdown is on, though it is a UI root
///   of its own, drawn over the window. A popup given a parent is under
///   that parent instead.
/// - What is spawned or moved under the node while it fades, or after it
///   has faded and stayed, a popup opened there included, fades with it,
///   and is inert as it comes there; what is moved out from under it is
///   put back, as if the fade were taken away.
/// - A fade inside a fade multiplies: the inner node is as faint as both
///   make it.
/// - The node and everything under it are inert from the moment the fade
///   begins, as HTML's `inert` makes them, so nothing hovers, presses,
///   focuses or reads out a node on its way out, nor one left faded with
///   [`AfterFade::Stay`]:
///   - they take no pointer: the fade holds each at [`Pickable::IGNORE`].
///     A `Pickable` anyone else puts on such a node, writes or takes away
///     meanwhile, even `IGNORE` itself, is recorded, and the node is held
///     off the pointer again in that frame's [`UiPhase::FinalPaint`] (written
///     after the frame's picking, as in `Update`, it is never picked):
///     what was written comes back when the fade is taken away;
///   - they leave the tab order and directional navigation: the fade
///     holds their [`TabIndex`](bevy::input_focus::tab_navigation::TabIndex) and [`AutoDirectionalNavigation`](bevy::ui::auto_directional_navigation::AutoDirectionalNavigation) off
///     them, so they can't be focused at all. One put on such a node
///     meanwhile is recorded and taken off again as it is put there, and
///     the latest comes back when the fade is taken away. One taken off
///     meanwhile can't be seen, as the node has none, so the one from
///     before comes back;
///   - [`InputFocus`](bevy::input_focus::InputFocus) on one, or on a node
///     around it, is let go, so no key reaches them: in `PostUpdate`,
///     after a menu puts focus on what it opens, before Bevy sends the
///     frame's focus events and before the focus rings are drawn; and in
///     `PreUpdate`, before keys are sent to what has focus. Focus put on
///     one before the rings are drawn is let go in that frame (Bevy
///     sends the focus it gained, then lost). A key sent in the same frame as the one
///     that began the fade, as a second Enter, still reaches it. Nothing
///     is focused after, as in HTML when what has focus can no longer
///     take it;
///   - screen readers don't see them: the fade holds each one's
///     `AccessibilityNode` hidden, whenever it is put there, and a node
///     shown by anyone else meanwhile is hidden again before Bevy builds
///     the accessibility tree, and shown when the fade is taken away. A
///     node hidden in place by anyone else meanwhile looks as the fade
///     holds it, so comes back as it was before: to keep one hidden,
///     mark it [`HiddenFromScreenReaders`](crate::a11y::HiddenFromScreenReaders),
///     which holds it hidden as the fade does, as does a
///     [`CarouselPage`](crate::headless::CarouselPage) off the keys; it is
///     shown only once none does.
/// - Inserting it again on a node already fading keeps the time it has
///   faded for, not how far it got: the new `seconds` and `then` apply to
///   that time, so the fade never starts over, but a longer `seconds`
///   lightens the node (a second's fade half way, lengthened to two, is a
///   quarter of the way), a shorter one darkens it, and one lengthened
///   past its end, even after it ended, picks up from there.
/// - Removing it puts the node back, in that frame's [`UiPhase::FinalPaint`]: its
///   colours unfaded, and on the pointer, in the tab order, on the arrows
///   and before screen readers as it was, or as last written while it
///   faded. A write made before then, as one made along with the removal,
///   stands. Focus is let go no more from the removal on, but is not
///   given back.
///
/// Once a fade that stays is over, it writes nothing more unless something
/// else repaints the node or writes what it holds back.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component, Clone)]
pub struct FadeOut {
    /// How long the fade takes. None, less or NaN is over at once;
    /// [`f32::INFINITY`] never gets anywhere, though the node is off the
    /// pointer all the same.
    pub seconds: f32,
    pub then: AfterFade,
}

impl FadeOut {
    pub const fn new(seconds: f32, then: AfterFade) -> FadeOut {
        FadeOut { seconds, then }
    }

    /// How far a fade has gone after `elapsed` seconds, from 0 to 1, before
    /// easing.
    fn progress(&self, elapsed: f32) -> f32 {
        // NaN seconds are taken as none, rather than as no colour at all.
        if self.seconds.is_nan() || self.seconds <= 0.0 {
            1.0
        } else {
            (elapsed / self.seconds).clamp(0.0, 1.0)
        }
    }

    /// How much of a node's alpha is left after `elapsed` seconds.
    fn left(&self, elapsed: f32) -> f32 {
        let t = self.progress(elapsed);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

/// How long a fading node has been fading. Kept apart from [`FadeOut`] so
/// that inserting the fade again doesn't start it over.
#[derive(Component, Clone, Copy, Debug, Default)]
struct Fading {
    elapsed: f32,
}

/// A node under a fade: the fade holds back how it takes the pointer
/// ([`Pickable`], at [`Pickable::IGNORE`]), its [`Keys`], off it, its
/// hidden flag ([`HiddenFlag`]), set, and each colour it draws
/// ([`ColourTracks`]), dimmed, by the rule of [`crate::hold`].
#[derive(Debug, Default)]
pub(crate) struct Faded;

hold::holder!(Faded, (Pickable, Keys, HiddenFlag, ColourTracks), kit);

/// A node's record of its colours, held by a fade.
type Dimmed = Record<ColourTracks>;

/// How a node takes the pointer: off it, held by a fade.
impl Holdable for Pickable {
    const HELD: HeldAs<Self> = HeldAs::at(|_| Pickable::IGNORE);
}

/// The animations alone, for a test that wants no more of the kit. Part of
/// [`HeadlessUiPlugin`](crate::HeadlessUiPlugin), and safe to add with it, before
/// or after: added more than once, it sets the fades up once.
pub struct AnimPlugin;

impl Plugin for AnimPlugin {
    fn build(&self, app: &mut App) {
        // While a plugin builds it isn't counted as added yet, so this
        // finds only an earlier one.
        if app.is_plugin_added::<AnimPlugin>() {
            return;
        }
        crate::schedule::add_phases(app);
        // Watching what a fade holds watches the mark's hidden flag too, so
        // this plugin is enough for the mark.
        hold::watch::<Faded>(app);
        app.add_plugins(crate::popup::PopupPlugin)
            .register_type::<FadeOut>()
            .add_observer(start_fade)
            .add_observer(stop_fade)
            .add_observer(adopt_newcomer::<ChildOf>)
            .add_observer(adopt_newcomer::<PopupOf>)
            .add_observer(adopt_orphaned_popup)
            // Before the next key, for focus put on or moved under a fade
            // after the rings were drawn; and once a menu has put focus on
            // what it opens, for a fade begun or focus put there earlier.
            .add_systems(
                PreUpdate,
                inert::let_go_of_faded_focus.in_set(UiPhase::Ready),
            )
            .add_systems(Update, tick_fades.in_set(UiPhase::Behaviour))
            .add_systems(
                PostUpdate,
                inert::let_go_of_faded_focus
                    .in_set(UiPhase::FocusRings)
                    .in_set(crate::focus::LetGoOfFocus),
            )
            // A `Pickable` written by someone else is held back before
            // `fade` takes a node no fade covers any more off the fade's
            // books, so a write made along with the removal stands.
            .add_systems(
                Last,
                (hold_back::<Pickable>, fade)
                    .chain()
                    .in_set(UiPhase::FinalPaint),
            );
    }

    fn is_unique(&self) -> bool {
        false
    }
}

/// Marks `entity` and everything under it as fading, and holds back what
/// a fade holds: they are inert from then on. A node already
/// under another fade keeps what it had.
fn mark_faded(
    entity: Entity,
    tree: &UiTree,
    unfaded: &Query<(), Without<Faded>>,
    commands: &mut Commands,
) {
    for entity in tree.down(entity) {
        if unfaded.contains(entity) {
            commands.queue(move |world: &mut World| {
                // Taken over already by a fade begun with this one, it
                // keeps what it had.
                if let Ok(mut node) = world.get_entity_mut(entity) {
                    hold::hold::<Faded>(&mut node);
                }
            });
        }
    }
}

fn start_fade(
    add: On<Add<FadeOut>>,
    tree: UiTree,
    unfaded: Query<(), Without<Faded>>,
    mut commands: Commands,
) {
    commands.entity(add.entity).try_insert(Fading::default());
    mark_faded(add.entity, &tree, &unfaded, &mut commands);
}

fn stop_fade(remove: On<Remove<FadeOut>>, mut commands: Commands) {
    commands.entity(remove.entity).try_remove::<Fading>();
}

/// Marks what is put under a fading node as fading too, as it is put
/// there, whether spawned there or moved there from elsewhere, as a child
/// (`R` is [`ChildOf`]) or a popup ([`PopupOf`]), so it is inert before
/// anything reads it. What is moved out from under a fade is put back by
/// [`fade`], which finds no fade around it.
fn adopt_newcomer<R: Relationship>(
    insert: On<Insert<R>>,
    tree: UiTree,
    fades: Query<(), With<FadeOut>>,
    unfaded: Query<(), Without<Faded>>,
    mut commands: Commands,
) {
    let entity = insert.entity;
    if unfaded.contains(entity) && tree.up(entity).skip(1).any(|e| fades.contains(e)) {
        mark_faded(entity, &tree, &unfaded, &mut commands);
    }
}

/// Marks a popup that loses its parent as fading if a fade is around its
/// owner, which it is under from then on (see [`PopupOf`]), so it is inert
/// before anything reads it, as [`adopt_newcomer`] does what is put under
/// a fade.
fn adopt_orphaned_popup(
    remove: On<Remove<ChildOf>>,
    owners: Query<&PopupOf>,
    tree: UiTree,
    fades: Query<(), With<FadeOut>>,
    unfaded: Query<(), Without<Faded>>,
    mut commands: Commands,
) {
    let entity = remove.entity;
    if unfaded.contains(entity)
        && let Ok(&PopupOf(owner)) = owners.get(entity)
        && tree.up(owner).any(|e| fades.contains(e))
    {
        mark_faded(entity, &tree, &unfaded, &mut commands);
    }
}

/// Moves the fades' clocks on, and despawns the nodes whose fade is over
/// and asked for it. In `Update`, before the UI is laid out, so what lies
/// beside such a node closes up in the frame its fade ends, which is the
/// frame it would have been drawn clear.
fn tick_fades(
    time: Res<Time>,
    mut roots: Query<(Entity, &FadeOut, &mut Fading)>,
    mut commands: Commands,
) {
    for (root, fade, mut fading) in &mut roots {
        // A fade that is over leaves its clock alone.
        if fade.progress(fading.elapsed) < 1.0 {
            fading.elapsed += time.delta_secs();
        }
        if fade.progress(fading.elapsed) >= 1.0 && fade.then == AfterFade::Despawn {
            commands.entity(root).try_despawn();
        }
    }
}

/// Dims every node under a fade by as much as its fades have gone, and
/// puts back the nodes no fade covers any more.
///
/// A ring's outline held at the ring (see [`crate::focus`]) is dimmed as
/// it shows. The fade holds it back itself before it paints it, so that
/// a game's write made since the fade last ran, wherever it ran, is
/// recorded and not dimmed, and marks the dimming as the kit's own write,
/// so that no hold takes it for the game's outline
/// ([`Held::write_over`]). A write recorded with the ring's colour as the
/// fade left it, one field written, has the ring's own colour.
///
/// Ringed nodes are gone over apart, so that every other node, nearly
/// all of them, is painted as it was before rings were held (`fading/*`
/// in the benches).
fn fade(
    roots: Query<(&FadeOut, &Fading)>,
    mut nodes: Query<(Entity, &mut Dimmed, Painted), Without<Held<Outline>>>,
    mut rings: Query<(Entity, &mut Dimmed, Painted, &mut Held<Outline>)>,
    tree: UiTree,
    ticks: SystemChangeTick,
    mut commands: Commands,
) {
    let now = ticks.this_run();
    // Every fade around the node, its own included, takes its share.
    let left = |entity| {
        tree.up(entity)
            .filter_map(|e| roots.get(e).ok())
            .map(|(fade, fading): (&FadeOut, &Fading)| fade.left(fading.elapsed))
            .reduce(|a, b| a * b)
    };
    // No one reads a record's change.
    for (entity, mut record, mut painted) in &mut nodes {
        if let Some(colours) = record.bypass_change_detection().held_mut() {
            paint(
                entity,
                left(entity),
                colours,
                &mut painted,
                now,
                &mut commands,
            );
        }
    }
    for (entity, mut record, mut painted, mut ring) in &mut rings {
        let Some(colours) = record.bypass_change_detection().held_mut() else {
            continue;
        };
        let left = left(entity);
        // No one reads a record's change: only the outline's is marked.
        ring.bypass_change_detection().write_over(
            &mut painted,
            PaintedItem::outline,
            |painted, written| {
                // A ring's write recorded as the fade left the ring, seen
                // through before the fade paints the ring again.
                if let Some(written) = written {
                    colours.see_through(written);
                }
                paint(entity, left, colours, painted, now, &mut commands);
            },
        );
    }
}

/// Dims a node under a fade by `left` of its colours, at the tick `now`,
/// or, with no fade over it any more, lets go of it, which puts back what
/// the fade held back.
#[inline(always)]
fn paint(
    entity: Entity,
    left: Option<f32>,
    colours: &mut ColourTracks,
    painted: &mut PaintedItem,
    now: Tick,
    commands: &mut Commands,
) {
    match left {
        Some(left) => colours.fade(left, painted, now),
        None => {
            commands.queue(move |world: &mut World| {
                if let Ok(mut node) = world.get_entity_mut(entity) {
                    hold::let_go::<Faded>(&mut node);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redraw::ImageRedraw;
    use bevy::{
        ecs::component::Mutable,
        text::{StrikethroughColor, TextCursorStyle, UnderlineColor},
        time::TimeUpdateStrategy,
        ui::widget::ImageNodeSize,
    };
    use std::time::Duration;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AnimPlugin)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )));
        app
    }

    /// A fade takes the node and what is under it to transparent, then
    /// despawns them if asked.
    #[test]
    fn a_fade_clears_a_tree_and_then_takes_it_away() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        let text = app
            .world_mut()
            .spawn((Text::new("x"), TextColor(Color::WHITE), ChildOf(root)))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.45, AfterFade::Despawn));
        app.update();
        app.update();
        let alpha = app.world().get::<TextColor>(text).unwrap().0.alpha();
        assert!(alpha > 0.0 && alpha < 1.0, "halfway: {alpha}");
        for _ in 0..6 {
            app.update();
        }
        assert!(app.world().get_entity(root).is_err(), "gone once faded");
    }

    /// A fade that stays leaves the node in place, clear.
    #[test]
    fn a_fade_can_leave_the_node_clear() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let background = app.world().get::<BackgroundColor>(root).unwrap();
        assert_eq!(background.0.alpha(), 0.0);
    }

    fn alpha(app: &App, entity: Entity) -> f32 {
        app.world()
            .get::<BackgroundColor>(entity)
            .unwrap()
            .0
            .alpha()
    }

    /// Inserting a fade again on a node already fading keeps the fade
    /// running instead of snapping the node back to opaque.
    #[test]
    fn a_fade_inserted_again_keeps_running() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..8 {
            app.update();
        }
        let before = alpha(&app, root);
        assert!(before < 0.5, "well on its way: {before}");
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.update();
        let after = alpha(&app, root);
        assert!(after <= before, "kept fading: {before} then {after}");
    }

    /// A fade of no time clears the node at once, and despawns it at once
    /// if asked.
    #[test]
    fn a_fade_of_no_time_is_over_at_once() {
        let mut app = app();
        let stays = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        let goes = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .entity_mut(stays)
            .insert(FadeOut::new(0.0, AfterFade::Stay));
        app.world_mut()
            .entity_mut(goes)
            .insert(FadeOut::new(0.0, AfterFade::Despawn));
        app.update();
        assert_eq!(alpha(&app, stays), 0.0);
        assert!(app.world().get_entity(goes).is_err());
    }

    /// What is spawned under a fading node fades with it.
    #[test]
    fn what_comes_under_a_fade_fades_too() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        app.update();
        app.update();
        let late = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(root),
            ))
            .id();
        app.update();
        let at_once = alpha(&app, late);
        assert!(at_once < 1.0, "faded as it arrives: {at_once}");
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(alpha(&app, late), 0.0);
        assert_eq!(app.world().get::<Pickable>(late), Some(&Pickable::IGNORE));
    }

    /// A fade inside a fade: the inner node is as faint as both make it, and
    /// clear once either is over.
    #[test]
    fn fades_inside_fades_add_up() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        let inner = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(root),
            ))
            .id();
        app.world_mut()
            .entity_mut(inner)
            .insert(FadeOut::new(10.0, AfterFade::Stay));
        app.update();
        app.update();
        let alone = alpha(&app, inner);
        assert!(alone < 1.0 && alone > 0.9, "slowly: {alone}");
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.update();
        app.update();
        let both = alpha(&app, inner);
        assert!(both < alpha(&app, root), "fainter than either: {both}");
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(alpha(&app, root), 0.0);
        assert_eq!(alpha(&app, inner), 0.0);
    }

    /// Once a fade that stays is over, it writes nothing more.
    #[test]
    fn a_finished_fade_leaves_the_node_alone() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let changed = |app: &App| {
            app.world()
                .entity(root)
                .get_ref::<BackgroundColor>()
                .unwrap()
                .last_changed()
        };
        let then = changed(&app);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(changed(&app), then);
    }

    /// Taking the fade away puts the node back as it was, and on the
    /// pointer again.
    #[test]
    fn taking_a_fade_away_brings_the_node_back() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(alpha(&app, root), 1.0);
        assert_eq!(app.world().get::<Pickable>(root), None);
    }

    /// Taking the fade away puts back how the node took the pointer when
    /// the fade found it, not just the default.
    #[test]
    fn taking_a_fade_away_puts_back_how_the_node_took_the_pointer() {
        let mut app = app();
        let see_through = Pickable {
            should_block_lower: false,
            is_hoverable: true,
        };
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE), see_through))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        app.update();
        assert_eq!(app.world().get::<Pickable>(root), Some(&Pickable::IGNORE));
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(app.world().get::<Pickable>(root), Some(&see_through));
    }

    /// Lets through what is under it, but hovers.
    const SEE_THROUGH: Pickable = Pickable {
        should_block_lower: false,
        is_hoverable: true,
    };

    /// A white node, `pickable` or not, 0.1 s into a fade of 1 s.
    fn fading(app: &mut App, pickable: Option<Pickable>) -> Entity {
        let mut node = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)));
        if let Some(pickable) = pickable {
            node.insert(pickable);
        }
        let node = node.id();
        app.update();
        app.world_mut()
            .entity_mut(node)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.update();
        app.update();
        node
    }

    fn pickable(app: &App, node: Entity) -> Option<Pickable> {
        app.world().get::<Pickable>(node).copied()
    }

    /// Takes the fade away from `node` and runs the frame.
    fn unfade(app: &mut App, node: Entity) {
        app.world_mut().entity_mut(node).remove::<FadeOut>();
        app.update();
    }

    /// Someone else's `Pickable` put on a node under a fade is held back:
    /// the node is off the pointer again by the end of that frame, and the
    /// write is what comes back once the fade is taken away.
    ///
    /// Wrong answers: a fade that takes the node off the pointer only as
    /// it begins, ruled out by the first check; one that puts back what
    /// the node had before the fade (nothing), by the second.
    #[test]
    fn a_pickable_written_under_a_fade_is_held_back_then_put_back() {
        let mut app = app();
        let node = fading(&mut app, None);
        app.world_mut().entity_mut(node).insert(SEE_THROUGH);
        app.update();
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE), "held back");
        unfade(&mut app, node);
        assert_eq!(
            pickable(&app, node),
            Some(SEE_THROUGH),
            "the write put back"
        );
    }

    /// A `Pickable` someone else takes away under a fade: the node stays
    /// off the pointer, and has none once the fade is taken away.
    ///
    /// Wrong answers: a fade that doesn't look again once it has begun,
    /// leaving the node on the pointer (Bevy's default) while it fades;
    /// one that puts back the `Pickable` from before the fade.
    #[test]
    fn a_pickable_taken_away_under_a_fade_stays_away() {
        let mut app = app();
        let node = fading(&mut app, Some(SEE_THROUGH));
        app.world_mut().entity_mut(node).remove::<Pickable>();
        app.update();
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE), "held back");
        unfade(&mut app, node);
        assert_eq!(pickable(&app, node), None);
    }

    /// A [`Pickable::IGNORE`] someone else writes under a fade is theirs,
    /// though it is just what the fade holds the node at: it is what
    /// comes back.
    ///
    /// Wrong answer: a write known by its value alone, so one equal to
    /// the fade's is taken for the fade's and the node comes back on the
    /// pointer.
    #[test]
    fn an_ignore_written_under_a_fade_is_the_writers() {
        let mut app = app();
        let node = fading(&mut app, None);
        app.world_mut().entity_mut(node).insert(Pickable::IGNORE);
        app.update();
        unfade(&mut app, node);
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE));
    }

    /// A `Pickable` written as the fade is taken away, in the same frame,
    /// is what the node keeps.
    ///
    /// Wrong answer: the fade putting back what it last saw, over the
    /// write, since it puts the node back only in `Last`.
    #[test]
    fn a_pickable_written_as_the_fade_goes_is_kept() {
        let mut app = app();
        let node = fading(&mut app, Some(SEE_THROUGH));
        app.world_mut()
            .entity_mut(node)
            .remove::<FadeOut>()
            .insert(Pickable::IGNORE);
        app.update();
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE));
    }

    /// A `Pickable` written just after the fade takes the node off the
    /// pointer, with nothing run between, is the writer's.
    ///
    /// Wrong answer: the fade's own write known by its change tick alone,
    /// which a write straight after it shares.
    #[test]
    fn a_pickable_written_just_after_the_fade_begins_is_the_writers() {
        let mut app = app();
        let node = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(node)
            .insert(FadeOut::new(1.0, AfterFade::Stay))
            .insert(Pickable::IGNORE);
        app.update();
        unfade(&mut app, node);
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE));
    }

    /// A node and one under it, both brought under a fade in one frame,
    /// moved out again: each is put back as it was before the fade.
    ///
    /// Wrong answer: the node under the other taken over twice, once with
    /// each, the second time finding it off the pointer as the first left
    /// it and keeping that.
    #[test]
    fn a_tree_brought_under_a_fade_and_out_comes_back_as_it_was() {
        let mut app = app();
        let root = fading(&mut app, None);
        let elsewhere = app.world_mut().spawn(Node::default()).id();
        let inner = app.world_mut().spawn(Node::default()).id();
        let outer = app
            .world_mut()
            .spawn((Node::default(), SEE_THROUGH, ChildOf(root)))
            .add_child(inner)
            .id();
        app.update();
        assert_eq!(pickable(&app, inner), Some(Pickable::IGNORE));
        app.world_mut().entity_mut(outer).insert(ChildOf(elsewhere));
        app.update();
        assert_eq!(pickable(&app, inner), None);
        assert_eq!(pickable(&app, outer), Some(SEE_THROUGH));
    }

    /// A finished fade inserted again with longer to go picks up from
    /// where it ended, not from how long ago that was: the node comes back
    /// most of the way and fades from there.
    #[test]
    fn a_finished_fade_lengthened_picks_up_where_it_ended() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(alpha(&app, root), 0.0);
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(2.0, AfterFade::Stay));
        app.update();
        let alpha = alpha(&app, root);
        assert!(alpha > 0.85, "picked up near the start: {alpha}");
    }

    /// A node moved under a fading node fades with it and leaves the
    /// pointer; moved out again, it comes back.
    #[test]
    fn a_node_moved_under_a_fade_fades_and_moved_out_comes_back() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        let other = app.world_mut().spawn(Node::default()).id();
        let moved = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(other),
            ))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..3 {
            app.update();
        }
        app.world_mut().entity_mut(moved).insert(ChildOf(root));
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(alpha(&app, moved), 0.0);
        assert_eq!(app.world().get::<Pickable>(moved), Some(&Pickable::IGNORE));
        app.world_mut().entity_mut(moved).insert(ChildOf(other));
        app.update();
        app.update();
        assert_eq!(alpha(&app, moved), 1.0);
        assert_eq!(app.world().get::<Pickable>(moved), None);
    }

    /// A white node 0.3 s into a fade of 1 s: a test app's first frame
    /// moves the clock on by nothing, each after by 0.1 s. The frame `app`
    /// runs next takes it to 0.4 s, where its alpha is 0.648.
    fn fading_white_node(app: &mut App) -> Entity {
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        root
    }

    /// What is spawned under a fading node late in a frame, in
    /// `PostUpdate`, after `Update`, is as faint as the node in that very
    /// frame, and takes no pointer.
    ///
    /// Wrong answer: adopting newcomers at a point in the frame before the
    /// last system that spawns them, which draws them unfaded for a frame.
    /// Ruled out by: the newcomer's alpha checked in the frame it arrives,
    /// against the fading node's, not merely below one.
    #[test]
    fn what_comes_under_a_fade_late_in_a_frame_fades_in_that_frame() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        app.add_systems(
            PostUpdate,
            move |mut commands: Commands, mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    commands.spawn((
                        Node::default(),
                        BackgroundColor(Color::WHITE),
                        ChildOf(root),
                        Late,
                    ));
                }
            },
        );
        app.update();
        let late = single::<Late>(&mut app);
        let faint = alpha(&app, root);
        assert!(faint > 0.0 && faint < 1.0, "fading: {faint}");
        assert_eq!(alpha(&app, late), faint, "as faint as its fade");
        assert_eq!(app.world().get::<Pickable>(late), Some(&Pickable::IGNORE));
    }

    /// A node moved under a fading node late in a frame, in `PostUpdate`,
    /// is as faint as the node in that frame, and takes no pointer.
    ///
    /// Wrong answer: looking for nodes moved under a fade before the last
    /// system that moves them. Ruled out by: the move made after `Update`.
    #[test]
    fn a_node_moved_under_a_fade_late_in_a_frame_fades_in_that_frame() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        let moved = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.add_systems(
            PostUpdate,
            move |mut commands: Commands, mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    commands.entity(moved).insert(ChildOf(root));
                }
            },
        );
        app.update();
        let faint = alpha(&app, root);
        assert!(faint < 1.0, "fading: {faint}");
        assert_eq!(alpha(&app, moved), faint);
        assert_eq!(app.world().get::<Pickable>(moved), Some(&Pickable::IGNORE));
    }

    /// A colour written under a fade late in a frame, as a kit's look or a
    /// glow may write one after `Update`, is drawn as faint as the fade
    /// makes it, in that frame.
    ///
    /// Wrong answer: fading before the last system that colours a node,
    /// which leaves that colour drawn at full strength. Ruled out by: the
    /// colour written in `PostUpdate`, every frame, and checked each time.
    #[test]
    fn a_colour_written_under_a_fade_late_in_a_frame_is_faded() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        let child = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(root),
            ))
            .id();
        app.update();
        app.add_systems(
            PostUpdate,
            move |mut colours: Query<&mut BackgroundColor>| {
                colours.get_mut(child).unwrap().0 = Color::WHITE;
            },
        );
        for _ in 0..2 {
            app.update();
            let faint = alpha(&app, root);
            assert!(faint < 1.0, "still fading: {faint}");
            assert_eq!(alpha(&app, child), faint);
        }
    }

    /// What lies beside a node despawned by its fade closes up in the frame
    /// the fade ends, as if the node had been despawned in `Update`.
    ///
    /// Wrong answer: despawning where the fade dims, in `Last`, after the
    /// UI is laid out, which leaves the gap for a frame more. Ruled out by:
    /// the node below it checked in that very frame, at the top.
    #[test]
    fn what_a_faded_node_leaves_closes_up_in_the_frame_it_ends() {
        let mut app = ui_testkit::layout_app(400, 800, AnimPlugin);
        let column = Node {
            flex_direction: FlexDirection::Column,
            ..default()
        };
        let tall = Node {
            height: Val::Px(100.0),
            ..default()
        };
        let column = app.world_mut().spawn(column).id();
        let going = app
            .world_mut()
            .spawn((tall.clone(), BackgroundColor(Color::WHITE), ChildOf(column)))
            .id();
        let below = app.world_mut().spawn((tall, ChildOf(column))).id();
        ui_testkit::frames(&mut app, 2);
        assert_eq!(ui_testkit::rect(&app, below).min.y, 100.0);
        app.world_mut()
            .entity_mut(going)
            .insert(FadeOut::new(0.0, AfterFade::Despawn));
        app.update();
        assert!(app.world().get_entity(going).is_err(), "gone");
        assert_eq!(ui_testkit::rect(&app, below).min.y, 0.0, "closed up");
    }

    #[derive(Component)]
    struct Late;

    fn single<C: Component>(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<C>>()
            .single(app.world())
            .unwrap()
    }

    /// A fade of no number of seconds is over at once, like one of none,
    /// rather than painting the node with no colour at all.
    #[test]
    fn a_fade_of_nan_seconds_is_over_at_once() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(f32::NAN, AfterFade::Stay));
        app.update();
        assert_eq!(alpha(&app, root), 0.0);
    }

    /// A fade of endless seconds never gets anywhere: the node stays as it
    /// was, though off the pointer.
    #[test]
    fn a_fade_of_endless_seconds_never_fades() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(f32::INFINITY, AfterFade::Despawn));
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(alpha(&app, root), 1.0);
        assert!(app.world().get_entity(root).is_ok());
    }

    /// Colours to fade, unalike in hue and alpha, so that a colour put
    /// back in another's place, or faded by another's share, shows.
    const RED: Color = Color::srgba(0.9, 0.1, 0.2, 0.8);
    const GREEN: Color = Color::srgba(0.1, 0.7, 0.3, 0.6);
    const BLUE: Color = Color::srgba(0.2, 0.3, 0.9, 0.9);
    const GOLD: Color = Color::srgba(0.9, 0.8, 0.1, 0.7);
    const RED_AGAIN: Color = Color::srgba(1.0, 0.0, 0.0, 0.5);

    /// `colour` as far faded as a node whose white background a fade has
    /// taken to `left`.
    fn faded(colour: Color, left: f32) -> Color {
        colour.with_alpha(colour.alpha() * left)
    }

    /// Spawns `paint` on a node with a white background, under a fade of
    /// 1 s that stays, and checks the colours `colours` reads from it:
    /// 0.4 s in, each is as faint as the background, its own alpha times
    /// the background's; once the fade is over, nothing writes them more;
    /// taken away, each is put back exactly.
    fn fades_and_comes_back<T: Component<Mutability = Mutable> + Clone>(
        paint: T,
        colours: impl Fn(&T) -> Vec<Color>,
    ) {
        let mut app = app();
        let originals = colours(&paint);
        assert!(originals.len() > 1 || originals[0] != Color::WHITE);
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE), paint))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        let now = colours(app.world().get::<T>(root).unwrap());
        let expected: Vec<Color> = originals.iter().map(|&c| faded(c, left)).collect();
        assert_eq!(now, expected, "as faint as the background");
        for _ in 0..10 {
            app.update();
        }
        let changed = |app: &App| {
            app.world()
                .entity(root)
                .get_ref::<T>()
                .unwrap()
                .last_changed()
        };
        let then = changed(&app);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(changed(&app), then, "a finished fade writes nothing");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_ne!(changed(&app), then, "put back, as a change");
        let back = colours(app.world().get::<T>(root).unwrap());
        assert_eq!(back, originals, "put back");
    }

    /// A focus ring fades with its node, and comes back with it.
    ///
    /// Wrong answer: outlines left out of what a fade dims, which leaves a
    /// focused button's ring at full strength in a faded dialog, for good
    /// with `AfterFade::Stay`. Ruled out by: the ring's alpha checked
    /// against the background's share, not merely below one.
    #[test]
    fn an_outline_fades_and_comes_back() {
        fades_and_comes_back(Outline::new(Val::Px(2.0), Val::ZERO, RED), |o| {
            vec![o.color]
        });
    }

    /// The colour a node draws around its rounded corners fades.
    ///
    /// Wrong answer: `OuterColor` left out, so a tab's corner fill stays
    /// at full strength beside a faded tab.
    #[test]
    fn an_outer_colour_fades_and_comes_back() {
        fades_and_comes_back(OuterColor(RED), |o| vec![o.0]);
    }

    /// Each side of a border fades by the fade's share of its own alpha.
    ///
    /// Wrong answer: the sides faded by the share of one of them, or put
    /// back all in one side's colour. Ruled out by: four sides unalike.
    #[test]
    fn a_borders_sides_fade_and_come_back() {
        let border = BorderColor {
            top: RED,
            right: GREEN,
            bottom: BLUE,
            left: GOLD,
        };
        fades_and_comes_back(border, |b| vec![b.top, b.right, b.bottom, b.left]);
    }

    /// A border drawn as a gradient fades, every stop of every gradient.
    ///
    /// Wrong answer: `BorderGradient` left out, or only its first
    /// gradient faded. Ruled out by: two gradients, one of them conic,
    /// whose stops are another type.
    #[test]
    fn a_border_gradient_fades_and_comes_back() {
        let gradient = BorderGradient(vec![
            LinearGradient::to_bottom(vec![RED.into(), GREEN.into()]).into(),
            ConicGradient::new(UiPosition::CENTER, vec![BLUE.into(), GOLD.into()]).into(),
        ]);
        fades_and_comes_back(gradient, |g| gradient_colours(&g.0));
    }

    /// A fill drawn as a gradient fades, every stop of every gradient.
    ///
    /// Wrong answer: only linear gradients faded. Ruled out by: a radial
    /// one beside it.
    #[test]
    fn a_background_gradient_fades_and_comes_back() {
        let gradient = BackgroundGradient(vec![
            LinearGradient::to_bottom(vec![RED.into(), GREEN.into()]).into(),
            RadialGradient::new(
                UiPosition::CENTER,
                RadialGradientShape::ClosestSide,
                vec![BLUE.into(), GOLD.into()],
            )
            .into(),
        ]);
        fades_and_comes_back(gradient, |g| gradient_colours(&g.0));
    }

    /// Every shadow of a node fades by the fade's share of its own alpha.
    #[test]
    fn shadows_fade_and_come_back() {
        let shadow = |color| ShadowStyle { color, ..default() };
        fades_and_comes_back(BoxShadow(vec![shadow(RED), shadow(GREEN)]), |s| {
            s.0.iter().map(|s| s.color).collect()
        });
    }

    /// A text's shadow fades with it.
    ///
    /// Wrong answer: `TextShadow` left out, so faded text leaves its
    /// shadow behind.
    #[test]
    fn a_text_shadow_fades_and_comes_back() {
        let shadow = TextShadow {
            color: RED,
            ..default()
        };
        fades_and_comes_back(shadow, |s| vec![s.color]);
    }

    /// The colour behind a text's glyphs fades.
    ///
    /// Wrong answer: `TextBackgroundColor` left out, so a highlighted word
    /// stays highlighted after its text has gone.
    #[test]
    fn a_text_background_fades_and_comes_back() {
        fades_and_comes_back(TextBackgroundColor(RED), |c| vec![c.0]);
    }

    /// A text whose glyphs are clear, on a background of its own, is
    /// marked to be drawn again each frame the fade dims the background,
    /// and when it is put back; once the fade is over, it is left alone.
    ///
    /// Wrong answer: the background dimmed alone. Bevy 0.20 draws a text
    /// again for a change to its `TextColor`, but for a change to its
    /// `TextBackgroundColor` only on a span (`extract_uinode_changes` in
    /// bevy_ui_render), and a clear `TextColor` the fade leaves as it is.
    /// Ruled out by: the text's `TextColor` checked marked in each such
    /// frame, and unmarked once the fade is over.
    #[test]
    fn a_clear_texts_background_fades_as_bevy_draws_it() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((
                Text::new("x"),
                TextColor(GOLD.with_alpha(0.0)),
                TextBackgroundColor(RED),
            ))
            .id();
        app.update();
        let marked = |app: &mut App| {
            let changed = app
                .world()
                .entity(root)
                .get_ref::<TextColor>()
                .unwrap()
                .last_changed();
            let tick = app.world_mut().change_tick();
            app.update();
            let now = app.world().entity(root).get_ref::<TextColor>().unwrap();
            assert_eq!(now.0, GOLD.with_alpha(0.0), "the glyphs as they were");
            now.last_changed() != changed
                && now
                    .last_changed()
                    .is_newer_than(tick, app.world().read_change_tick())
        };
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        // 0.1 s, then 0.2 s in, where it is over.
        for frame in 0..2 {
            assert!(marked(&mut app), "drawn again as it fades, frame {frame}");
        }
        for _ in 0..3 {
            assert!(!marked(&mut app), "left alone once the fade is over");
        }
        let background = app.world().get::<TextBackgroundColor>(root).unwrap().0;
        assert_eq!(background, RED.with_alpha(0.0));
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        assert!(marked(&mut app), "drawn again as it is put back");
        let background = app.world().get::<TextBackgroundColor>(root).unwrap().0;
        assert_eq!(background, RED);
    }

    /// A strikethrough in a colour of its own fades.
    ///
    /// Wrong answer: only `TextColor` faded, which the line is drawn in
    /// only when it has no colour of its own.
    #[test]
    fn a_strikethrough_colour_fades_and_comes_back() {
        fades_and_comes_back(StrikethroughColor(RED), |c| vec![c.0]);
    }

    /// An underline in a colour of its own fades.
    ///
    /// Wrong answer: as for a strikethrough, the underline left drawn at
    /// full strength under faded text.
    #[test]
    fn an_underline_colour_fades_and_comes_back() {
        fades_and_comes_back(UnderlineColor(RED), |c| vec![c.0]);
    }

    /// An editable text's cursor and selection fade, all four colours.
    ///
    /// Wrong answer: the cursor alone faded, or the selected text's colour
    /// skipped because it is optional. Ruled out by: four colours
    /// unalike, the optional one set.
    #[test]
    fn a_text_cursor_fades_and_comes_back() {
        let style = TextCursorStyle {
            color: RED,
            selection_color: GREEN,
            unfocused_selection_color: BLUE,
            selected_text_color: Some(GOLD),
            ..default()
        };
        fades_and_comes_back(style, |s| {
            vec![
                s.color,
                s.selection_color,
                s.unfocused_selection_color,
                s.selected_text_color.unwrap(),
            ]
        });
    }

    /// An image set in a line of text fades.
    ///
    /// Wrong answer: `InlineImage` left out, only `ImageNode` tinted.
    #[test]
    fn an_inline_image_fades_and_comes_back() {
        let image = InlineImage {
            color: RED,
            ..default()
        };
        fades_and_comes_back(image, |i| vec![i.color]);
    }

    /// An image's tint fades, and comes back, without marking the image
    /// as changed, which would lay the screen out: the mark is on its
    /// `ImageNodeSize`, as `ImageRedraw` writes it.
    ///
    /// Wrong answers: the tint dimmed again each frame from what it shows,
    /// or put back other than as it was; and the tint written as a change
    /// to the `ImageNode`. Ruled out by: a red tint, not the white an
    /// image has by default, checked exactly 0.4 s in and once put back;
    /// the image's own change tick checked never to move.
    #[test]
    fn an_image_tint_fades_and_comes_back() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ImageNode {
                    color: RED,
                    ..default()
                },
            ))
            .id();
        app.update();
        let ticks = |app: &App| {
            let image = app.world().entity(root);
            [
                image.get_ref::<ImageNode>().unwrap().last_changed(),
                image.get_ref::<ImageNodeSize>().unwrap().last_changed(),
            ]
        };
        let [image, _] = ticks(&app);
        let tint = |app: &App| app.world().get::<ImageNode>(root).unwrap().color;
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        assert_eq!(tint(&app), faded(RED, left), "as faint as the background");
        let [_, size] = ticks(&app);
        app.update();
        assert_ne!(ticks(&app)[1], size, "drawn again as it fades");
        for _ in 0..10 {
            app.update();
        }
        let then = ticks(&app);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(ticks(&app), then, "a finished fade writes nothing");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(tint(&app), RED, "put back");
        let [now, size] = ticks(&app);
        assert_ne!(size, then[1], "put back, as a change to be drawn");
        assert_eq!(now, image, "never laid out");
    }

    fn gradient_colours(gradients: &[Gradient]) -> Vec<Color> {
        let mut colours = Vec::new();
        for gradient in gradients {
            match gradient {
                Gradient::Linear(g) => colours.extend(g.stops.iter().map(|s| s.color)),
                Gradient::Radial(g) => colours.extend(g.stops.iter().map(|s| s.color)),
                Gradient::Conic(g) => colours.extend(g.stops.iter().map(|s| s.color)),
            }
        }
        colours
    }

    /// Spawns `paint` under a fade of 1 s that stays, beside a white
    /// background, with a system writing `write` to it in `Update` every
    /// frame. 0.4 s in, checks `colours` against `expected`, as each of
    /// them would be without the fade, faded by the background's share;
    /// then takes the fade away and checks they are `expected` exactly.
    fn written_in_part<T: Component<Mutability = Mutable> + Clone>(
        paint: T,
        write: fn(&mut T),
        colours: fn(&T) -> Vec<Color>,
        expected: Vec<Color>,
    ) {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE), paint))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.add_systems(Update, move |mut painted: Query<&mut T>| {
            for mut paint in &mut painted {
                write(&mut paint);
            }
        });
        for _ in 0..5 {
            app.update();
        }
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        let now = colours(app.world().get::<T>(root).unwrap());
        let faint: Vec<Color> = expected.iter().map(|&c| faded(c, left)).collect();
        assert_eq!(now, faint, "each faded once, as far as the fade has gone");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        let back = colours(app.world().get::<T>(root).unwrap());
        assert_eq!(back, expected, "each put back");
    }

    /// One shadow of two written every frame under a fade: the other is
    /// dimmed once, not again each frame, and comes back exactly.
    ///
    /// Wrong answer: a node's shadows tracked as one, so that a write to
    /// one takes the others, as the fade dimmed them, for colours written
    /// anew, and dims them again: the second shadow at 0.6 × 0.648 × …
    /// and never put back. Ruled out by: the second shadow checked
    /// exactly, faded and put back.
    #[test]
    fn a_write_to_one_shadow_leaves_the_others_dimmed_once() {
        let shadow = |color| ShadowStyle { color, ..default() };
        written_in_part(
            BoxShadow(vec![shadow(RED), shadow(GREEN)]),
            |s| s.0[0].color = BLUE,
            |s| s.0.iter().map(|s| s.color).collect(),
            vec![BLUE, GREEN],
        );
    }

    /// One stop of a gradient written every frame under a fade: the rest
    /// are dimmed once, and come back exactly.
    ///
    /// Wrong answer: a gradient's stops tracked as one, as for shadows.
    #[test]
    fn a_write_to_one_gradient_stop_leaves_the_others_dimmed_once() {
        written_in_part(
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                RED.into(),
                GREEN.into(),
                GOLD.into(),
            ])),
            |g| {
                if let Gradient::Linear(g) = &mut g.0[0] {
                    g.stops[1].color = BLUE;
                }
            },
            |g| gradient_colours(&g.0),
            vec![RED, BLUE, GOLD],
        );
    }

    /// One side of a border written every frame under a fade: the others
    /// are dimmed once, and come back exactly.
    ///
    /// Wrong answer: a border's sides tracked as one, as for shadows.
    #[test]
    fn a_write_to_one_border_side_leaves_the_others_dimmed_once() {
        written_in_part(
            BorderColor {
                top: RED,
                right: GREEN,
                bottom: BLUE,
                left: GOLD,
            },
            |b| b.left = RED_AGAIN,
            |b| vec![b.top, b.right, b.bottom, b.left],
            vec![RED, GREEN, BLUE, RED_AGAIN],
        );
    }

    /// The first of two shadows taken away under a fade, the one left
    /// dimmed as the fade dimmed it: it stays dimmed once, and comes back
    /// exactly.
    ///
    /// Wrong answer: a colour known by its place alone, so that the second
    /// shadow, moved to the first's place, is taken for a colour written
    /// anew and dimmed again. Ruled out by: the shadow left checked
    /// exactly, faded and put back.
    #[test]
    fn a_shadow_taken_away_under_a_fade_leaves_the_rest_dimmed_once() {
        let mut app = app();
        let shadow = |color| ShadowStyle { color, ..default() };
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                BoxShadow(vec![shadow(RED), shadow(GREEN)]),
            ))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..3 {
            app.update();
        }
        app.world_mut()
            .get_mut::<BoxShadow>(root)
            .unwrap()
            .0
            .remove(0);
        for _ in 0..2 {
            app.update();
        }
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        let colours = |app: &App| -> Vec<Color> {
            let shadows = &app.world().get::<BoxShadow>(root).unwrap().0;
            shadows.iter().map(|s| s.color).collect()
        };
        assert_eq!(colours(&app), vec![faded(GREEN, left)]);
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(colours(&app), vec![GREEN]);
    }

    /// A focus ring lit on a node under a fade, late in a frame, is as
    /// faint as the node in that frame, and goes once the fade is taken
    /// away, as it came: as lit.
    ///
    /// Wrong answer: only the colours a node had when the fade found it
    /// faded, or a colour the fade has not seen before taken for clear.
    /// Ruled out by: the ring inserted after the fade began.
    #[test]
    fn a_focus_ring_lit_under_a_fade_is_as_faint_as_its_node() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        app.add_systems(
            PostUpdate,
            move |mut commands: Commands, mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    let ring = Outline::new(Val::Px(2.0), Val::ZERO, RED);
                    commands.entity(root).insert(ring);
                }
            },
        );
        app.update();
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        let ring = |app: &App| app.world().get::<Outline>(root).unwrap().color;
        assert_eq!(ring(&app), faded(RED, left));
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(ring(&app), RED);
    }

    /// A component taken from a node under a fade, its colours before
    /// others: the others stay dimmed once, and come back exactly.
    ///
    /// Wrong answers: colours known by their place among all of a node's,
    /// so that the shadows, a place earlier once the ring has gone, are
    /// taken for colours written anew and dimmed again; and a colour found
    /// in a place of another component's taken for the colour there, as
    /// the first shadow for the ring, which is as red. Ruled out by: the
    /// shadows checked exactly, faded and put back.
    #[test]
    fn a_component_taken_away_under_a_fade_leaves_the_rest_dimmed_once() {
        let mut app = app();
        let shadow = |color| ShadowStyle { color, ..default() };
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                Outline::new(Val::Px(2.0), Val::ZERO, RED),
                BoxShadow(vec![shadow(RED), shadow(GREEN)]),
            ))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..3 {
            app.update();
        }
        app.world_mut().entity_mut(root).remove::<Outline>();
        for _ in 0..2 {
            app.update();
        }
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        let colours = |app: &App| -> Vec<Color> {
            let shadows = &app.world().get::<BoxShadow>(root).unwrap().0;
            shadows.iter().map(|s| s.color).collect()
        };
        assert_eq!(colours(&app), vec![faded(RED, left), faded(GREEN, left)]);
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(colours(&app), vec![RED, GREEN]);
    }

    /// Colours alike but for their alpha, faded all the way and left so,
    /// come back each as it was once the fade is taken away; so do they
    /// after a component before them has gone.
    ///
    /// Wrong answers: a colour known by what the fade left it as alone,
    /// when a fade that is over leaves all of them clear and alike, so
    /// that one comes back in another's alpha; and components numbered
    /// among those the node has, so that the sides, a component earlier
    /// once the one before them has gone, are found nowhere and taken for
    /// written clear. Ruled out by: four sides of one red, at four alphas
    /// (one of them clear), and a corner fill of that red, drawn before
    /// them, taken away.
    #[test]
    fn colours_alike_but_for_alpha_come_back_each_as_it_was() {
        let red = |alpha| Color::srgba(1.0, 0.0, 0.0, alpha);
        let border = BorderColor {
            top: red(0.0),
            right: red(0.8),
            bottom: red(0.5),
            left: red(0.3),
        };
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), OuterColor(red(0.9)), border))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let sides = |app: &App| {
            let b = app.world().get::<BorderColor>(root).unwrap();
            [b.top, b.right, b.bottom, b.left]
        };
        assert_eq!(sides(&app), [red(0.0); 4], "faded all the way");
        app.world_mut().entity_mut(root).remove::<OuterColor>();
        for _ in 0..2 {
            app.update();
        }
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(sides(&app), [red(0.0), red(0.8), red(0.5), red(0.3)]);
    }

    /// A colour written as the fade shows another component's is the
    /// writer's: it is faded from, and put back as written.
    ///
    /// Wrong answer: a written colour looked for among all of a node's,
    /// which takes a shadow copied from the ring as shown for the ring's
    /// own colour, and puts it back in the ring's. Ruled out by: the
    /// shadow, whose colours are looked for when they move, checked faded
    /// from the copy, and put back as the copy.
    #[test]
    fn a_colour_copied_from_another_as_shown_is_the_writers() {
        let mut app = app();
        let shadow = |color| ShadowStyle { color, ..default() };
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                Outline::new(Val::Px(2.0), Val::ZERO, RED),
                BoxShadow(vec![shadow(GREEN)]),
            ))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        let shown = app.world().get::<Outline>(root).unwrap().color;
        assert!(shown != RED, "the ring fading: {shown:?}");
        app.world_mut().get_mut::<BoxShadow>(root).unwrap().0[0].color = shown;
        app.update();
        let copy = |app: &App| app.world().get::<BoxShadow>(root).unwrap().0[0].color;
        let ring = app.world().get::<Outline>(root).unwrap().color;
        let left = ring.alpha() / RED.alpha();
        assert_eq!(copy(&app), faded(shown, left), "faded from the copy");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(copy(&app), shown, "put back as copied");
    }

    /// A side of a border written as the fade shows another side is the
    /// writer's: it is faded from, and put back as written.
    ///
    /// Wrong answer: a written colour looked for among its component's
    /// others, which takes a side copied from another as shown for that
    /// side's own colour moved, though a border's sides never move. Ruled
    /// out by: the copy checked faded from, and put back.
    #[test]
    fn a_side_copied_from_another_as_shown_is_the_writers() {
        let border = BorderColor {
            top: RED,
            right: GREEN,
            bottom: BLUE,
            left: GOLD,
        };
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE), border))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        let shown = app.world().get::<BorderColor>(root).unwrap().top;
        assert!(shown != RED, "the border fading: {shown:?}");
        app.world_mut().get_mut::<BorderColor>(root).unwrap().right = shown;
        app.update();
        let right = |app: &App| app.world().get::<BorderColor>(root).unwrap().right;
        assert_eq!(
            right(&app),
            faded(shown, alpha(&app, root)),
            "faded from the copy"
        );
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(right(&app), shown, "put back as copied");
    }

    /// A side of a border cleared once a fade that stays is over, beside a
    /// side of black, stays clear once the fade is taken away: the fade
    /// shows black as `Color::NONE`.
    ///
    /// Wrong answer: the cleared side taken for the black side's colour,
    /// which the fade shows just so, moved, and put back black. Ruled out
    /// by: the sides checked each, put back.
    #[test]
    fn a_side_cleared_beside_one_the_fade_shows_so_stays_clear() {
        let border = BorderColor {
            top: Color::BLACK,
            right: GOLD,
            bottom: GREEN,
            left: BLUE,
        };
        let mut app = app();
        let root = app.world_mut().spawn((Node::default(), border)).id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let sides = |app: &App| {
            let b = app.world().get::<BorderColor>(root).unwrap();
            [b.top, b.right, b.bottom, b.left]
        };
        assert_eq!(sides(&app)[0], Color::NONE, "black, faded all the way");
        app.world_mut().get_mut::<BorderColor>(root).unwrap().right = Color::NONE;
        app.update();
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(sides(&app), [Color::BLACK, Color::NONE, GREEN, BLUE]);
    }

    /// Spawns `paint` beside a white background under a fade of 1 s that
    /// stays, applies `take` to it 0.2 s in, and checks `colours` 0.4 s in
    /// against `expected`, faded by the background's share, then put back.
    fn taken_away_in_part<T: Component<Mutability = Mutable>>(
        paint: T,
        take: fn(&mut T),
        colours: fn(&T) -> Vec<Color>,
        expected: Vec<Color>,
    ) {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE), paint))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..3 {
            app.update();
        }
        take(&mut app.world_mut().get_mut::<T>(root).unwrap());
        for _ in 0..2 {
            app.update();
        }
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        let now = colours(app.world().get::<T>(root).unwrap());
        let faint: Vec<Color> = expected.iter().map(|&c| faded(c, left)).collect();
        assert_eq!(now, faint, "each dimmed once");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(colours(app.world().get::<T>(root).unwrap()), expected);
    }

    /// The first stop of a gradient taken away under a fade, of a fill or
    /// of a border: the stops left, moved a place, stay dimmed once, and
    /// come back exactly.
    ///
    /// Wrong answer: stops known by their place alone, as a border's sides
    /// are, so that each moved stop is taken for one written anew and
    /// dimmed again. Ruled out by: both kinds of gradient, their stops
    /// checked exactly, faded and put back.
    #[test]
    fn a_stop_taken_away_under_a_fade_leaves_the_rest_dimmed_once() {
        let stops = || LinearGradient::to_bottom(vec![RED.into(), GREEN.into(), GOLD.into()]);
        fn take(gradients: &mut [Gradient]) {
            if let Gradient::Linear(g) = &mut gradients[0] {
                g.stops.remove(0);
            }
        }
        taken_away_in_part(
            BackgroundGradient::from(stops()),
            |g| take(&mut g.0),
            |g| gradient_colours(&g.0),
            vec![GREEN, GOLD],
        );
        taken_away_in_part(
            BorderGradient::from(stops()),
            |g| take(&mut g.0),
            |g| gradient_colours(&g.0),
            vec![GREEN, GOLD],
        );
    }

    /// One side of a border written every frame under a fade that is over,
    /// the others alike but for their alpha: they come back each as it
    /// was once the fade is taken away.
    ///
    /// Wrong answer: on finding one colour written, the rest of its
    /// component known by what the fade left them as alone, all of them
    /// clear and alike once the fade is over, so that one comes back in
    /// another's alpha. Ruled out by: three sides of one red at three
    /// alphas, beside the one written.
    #[test]
    fn a_write_to_one_of_colours_alike_but_for_alpha_leaves_the_others_as_they_were() {
        let red = |alpha| Color::srgba(1.0, 0.0, 0.0, alpha);
        let border = BorderColor {
            top: GOLD,
            right: red(0.8),
            bottom: red(0.5),
            left: red(0.3),
        };
        let mut app = app();
        let root = app.world_mut().spawn((Node::default(), border)).id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        app.add_systems(Update, |mut borders: Query<&mut BorderColor>| {
            for mut border in &mut borders {
                border.top = GOLD;
            }
        });
        for _ in 0..5 {
            app.update();
        }
        let sides = |app: &App| {
            let b = app.world().get::<BorderColor>(root).unwrap();
            [b.top, b.right, b.bottom, b.left]
        };
        assert_eq!(
            sides(&app),
            [faded(GOLD, 0.0), red(0.0), red(0.0), red(0.0)]
        );
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(sides(&app), [GOLD, red(0.8), red(0.5), red(0.3)]);
    }

    /// Spawns `paint` under a fade of 0.2 s that stays, lets the fade end,
    /// then writes `set` to it with the colour in `get`'s place, alpha 0:
    /// just as the fade shows it. Once the fade is taken away, the colour
    /// is as written.
    fn written_as_shown<T: Component<Mutability = Mutable>>(
        paint: T,
        set: fn(&mut T, Color),
        get: fn(&T) -> Color,
    ) {
        let mut app = app();
        let colour = get(&paint);
        let root = app.world_mut().spawn((Node::default(), paint)).id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let clear = colour.with_alpha(0.0);
        let shown = |app: &App| get(app.world().get::<T>(root).unwrap());
        assert_eq!(shown(&app), clear, "faded all the way");
        set(&mut app.world_mut().get_mut::<T>(root).unwrap(), clear);
        app.update();
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(shown(&app), clear, "put back as written");
    }

    /// A component that is a colour and nothing else, written once a fade
    /// that stays is over, as the fade shows it, keeps what was written
    /// once the fade is taken away: a fill a kit eases out to clear stays
    /// clear.
    ///
    /// Wrong answer: a colour known as the fade's by its value alone, so
    /// that a write of the clear colour the fade shows is taken for the
    /// fade's, and the colour from before comes back. Ruled out by: each
    /// such component written clear in its own hue, which is exactly what
    /// the fade shows.
    #[test]
    fn a_colour_written_as_the_fade_shows_it_is_the_writers() {
        written_as_shown(BackgroundColor(GOLD), |c, to| c.0 = to, |c| c.0);
        written_as_shown(OuterColor(GOLD), |c, to| c.0 = to, |c| c.0);
        written_as_shown(TextColor(GOLD), |c, to| c.0 = to, |c| c.0);
        written_as_shown(TextBackgroundColor(GOLD), |c, to| c.0 = to, |c| c.0);
        written_as_shown(StrikethroughColor(GOLD), |c, to| c.0 = to, |c| c.0);
        written_as_shown(UnderlineColor(GOLD), |c, to| c.0 = to, |c| c.0);
    }

    /// A write under a fade to what a component holds beside its colour
    /// leaves the colour as the fade has it: dimmed once, and put back as
    /// it was.
    ///
    /// Wrong answer: any write to a component taken for a write to its
    /// colour, so that the colour, as the fade shows it, is taken for
    /// the colour without the fade and dimmed again each frame. Ruled
    /// out by: a ring's width, a text shadow's offset, an inline image's
    /// size and an image's crop written every frame.
    #[test]
    fn a_write_beside_a_colour_leaves_the_colour_as_the_fade_has_it() {
        written_in_part(
            Outline::new(Val::Px(2.0), Val::ZERO, RED),
            |o| o.width = Val::Px(3.0),
            |o| vec![o.color],
            vec![RED],
        );
        written_in_part(
            TextShadow {
                color: RED,
                ..default()
            },
            |s| s.offset = Vec2::new(1.0, 2.0),
            |s| vec![s.color],
            vec![RED],
        );
        written_in_part(
            InlineImage {
                color: RED,
                ..default()
            },
            |i| i.width = Some(12.0),
            |i| vec![i.color],
            vec![RED],
        );
        written_in_part(
            ImageNode {
                color: RED,
                ..default()
            },
            |i| i.rect = Some(Rect::new(0.0, 0.0, 4.0, 4.0)),
            |i| vec![i.color],
            vec![RED],
        );
    }

    /// An image cropped every frame under a fade, as a pattern layer is
    /// when its node changes size, keeps its tint as the fade has it.
    ///
    /// Wrong answer: the mark `ImageRedraw` leaves on the image's
    /// `ImageNodeSize`, which Bevy also leaves when it measures the image
    /// again, taken for a new tint. Ruled out by: the tint checked
    /// exactly, faded and put back.
    #[test]
    fn an_image_redrawn_under_a_fade_keeps_its_tint_as_the_fade_has_it() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ImageNode {
                    color: RED,
                    ..default()
                },
            ))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.add_systems(
            Update,
            |mut images: Query<ImageRedraw>, mut n: Local<f32>| {
                *n += 1.0;
                for mut image in &mut images {
                    image.crop(Some(Rect::new(0.0, 0.0, *n, *n)));
                }
            },
        );
        for _ in 0..5 {
            app.update();
        }
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        let tint = |app: &App| app.world().get::<ImageNode>(root).unwrap().color;
        assert_eq!(tint(&app), faded(RED, left), "dimmed once");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(tint(&app), RED, "put back");
    }

    /// An outline a game system writes in `Last` after the ring's hold
    /// there, and before the fade, is the game's: held back while the ring
    /// shows, dimmed or not, and the part's once the ring and the fade go.
    ///
    /// Wrong answer: a fade that relies on the ring's hold running just
    /// before it, which takes such a write for the colour it fades from,
    /// and its dimming of it for the kit's own write, so the part shows
    /// the game's width while held, and the gold outline once the ring
    /// goes. Ruled out by: the ring's width, held, and the blue outline
    /// after.
    #[test]
    fn an_outline_written_just_before_the_fade_is_held_back_and_kept() {
        use crate::focus::tests::*;
        let (mut app, _, part) = fading_part();
        assert_dimmed_ring(&app, part, "before");
        let blue = Outline::new(px(5), px(2), BLUE);
        app.init_resource::<Write>()
            .add_systems(Last, write_once.after(hold_back::<Outline>).before(fade));
        app.world_mut().resource_mut::<Write>().0 = Some((part, blue));
        app.update();
        assert_dimmed_ring(&app, part, "as written");
        app.update();
        assert_dimmed_ring(&app, part, "after");
        ring_and_fade_go(&mut app, part);
        assert_eq!(outline(&app, part), Some(blue));
    }

    /// When, in a fade over two nodes, a game's observer despawns one.
    #[derive(Clone, Copy, Debug)]
    enum Despawned {
        /// As its keys are taken off.
        KeysTakenOff,
        /// At the first change to it at all: an observer of any insert.
        AnyInsert,
        /// As its keys are put back, once the fade is taken away.
        KeysPutBack,
    }

    /// A node a game despawns from its observer of what the fade does to
    /// it, as the fade takes it over or lets it go, is left gone, and the
    /// fade goes on: the node beside it fades, and comes back as it was
    /// once the fade is taken away, on the keys and the pointer again.
    ///
    /// Wrong answer: a hold or a let go that goes on with the node gone,
    /// which panics the app, or one that stops at it and leaves the rest
    /// of the fade undone. Ruled out by: the frames run, and the node
    /// beside off the pointer and the keys while faded, then back.
    #[test]
    fn a_node_despawned_by_the_game_as_a_fade_holds_it_leaves_the_fade_going() {
        use bevy::input_focus::tab_navigation::TabIndex;
        fn despawn(entity: Entity, node: Entity, commands: &mut Commands) {
            if entity == node {
                commands.entity(node).try_despawn();
            }
        }
        for when in [
            Despawned::KeysTakenOff,
            Despawned::AnyInsert,
            Despawned::KeysPutBack,
        ] {
            let mut app = app();
            let world = app.world_mut();
            let root = world.spawn(Node::default()).id();
            let keys = || (TabIndex(1), BackgroundColor(Color::WHITE), ChildOf(root));
            let gone = world.spawn(keys()).id();
            let kept = world.spawn(keys()).id();
            let observe = |world: &mut World| match when {
                Despawned::KeysTakenOff => {
                    world.add_observer(move |e: On<Remove<TabIndex>>, mut c: Commands| {
                        despawn(e.entity, gone, &mut c);
                    });
                }
                Despawned::AnyInsert => {
                    world.add_observer(move |e: On<Insert<()>>, mut c: Commands| {
                        despawn(e.entity, gone, &mut c);
                    });
                }
                Despawned::KeysPutBack => {
                    world.add_observer(move |e: On<Insert<TabIndex>>, mut c: Commands| {
                        despawn(e.entity, gone, &mut c);
                    });
                }
            };
            if !matches!(when, Despawned::KeysPutBack) {
                observe(world);
            }
            app.update();
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(0.2, AfterFade::Stay));
            app.update();
            if matches!(when, Despawned::KeysPutBack) {
                observe(app.world_mut());
            }
            app.update();
            let node = app.world().entity(kept);
            assert_eq!(node.get::<TabIndex>(), None, "{when:?}: off the keys");
            assert_eq!(node.get::<Pickable>(), Some(&Pickable::IGNORE), "{when:?}");
            assert!(alpha(&app, kept) < 1.0, "{when:?}: fading");
            unfade(&mut app, root);
            assert!(app.world().get_entity(gone).is_err(), "{when:?}: despawned");
            let node = app.world().entity(kept);
            assert_eq!(node.get::<TabIndex>(), Some(&TabIndex(1)), "{when:?}: keys");
            assert_eq!(node.get::<Pickable>(), None, "{when:?}: on the pointer");
            assert_eq!(alpha(&app, kept), 1.0, "{when:?}: back");
        }
    }

    /// Spawns a node under a white root, with every colour of a component
    /// that is a colour and nothing else white, and has the root fade out
    /// for a while: the node is half dimmed. Gives the root and the node.
    fn half_faded(app: &mut App) -> (Entity, Entity) {
        let white = Color::WHITE;
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        let node = app
            .world_mut()
            .spawn((
                (Node::default(), BackgroundColor(white), OuterColor(white)),
                (TextColor(white), TextBackgroundColor(white)),
                (StrikethroughColor(white), UnderlineColor(white)),
                ChildOf(root),
            ))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        let left = alpha(app, node);
        assert!(0.0 < left && left < 1.0, "half dimmed: {left}");
        (root, node)
    }

    /// A copy of a node under a fade is the node as the game set it, to
    /// the fade as to every other holder: one under no fade has its own
    /// colours, and takes the pointer as the game had it; one under the
    /// same fade is dimmed as the node is, and has its colours back with
    /// it; a copy of the faded root fades anew, and has its colours back
    /// once its fade is taken away.
    ///
    /// Wrong answers: the copy's colours, as the clone wrote them, dimmed,
    /// taken for the game's (ruled out by full alpha after, of each); and
    /// a copy under the fade dimmed again from there (ruled out by the
    /// copy's alpha the node's).
    #[test]
    fn a_copy_of_a_faded_node_is_the_node_as_the_game_set_it() {
        let mut app = app();
        let (root, node) = half_faded(&mut app);
        let alone = app
            .world_mut()
            .entity_mut(node)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<ChildOf>();
            });
        let beside = app.world_mut().entity_mut(node).clone_and_spawn();
        let root_copy = app.world_mut().entity_mut(root).clone_and_spawn();
        app.update();
        assert_eq!(alpha(&app, alone), 1.0, "alone: its own colour");
        assert_eq!(
            app.world().get::<Pickable>(alone),
            None,
            "alone: the game's"
        );
        assert!(!app.world().entity(alone).contains::<Faded>());
        assert_eq!(
            alpha(&app, beside),
            alpha(&app, node),
            "beside: as the node"
        );
        for fading in [root, root_copy] {
            app.world_mut().entity_mut(fading).remove::<FadeOut>();
        }
        app.update();
        for (entity, at) in [
            (node, "node"),
            (beside, "beside"),
            (root_copy, "root's copy"),
        ] {
            assert_eq!(alpha(&app, entity), 1.0, "{at}: back");
        }
    }

    /// Each colour of a faded node that is a colour and nothing else, the
    /// game wrote since the fade last painted it, even just as the fade
    /// left it, is the copy's as it is the node's: what both have once
    /// the fade is taken away.
    ///
    /// Wrong answer: the copy's colour, as the clone wrote it just as the
    /// fade left the node's, taken for the fade's, so that the copy has
    /// the node's white back (ruled out by each of the copy's colours the
    /// node's: its background, outer colour, text, text background,
    /// strikethrough and underline).
    #[test]
    fn a_colour_written_just_before_a_faded_node_is_copied_is_the_copys() {
        let mut app = app();
        let (root, node) = half_faded(&mut app);
        let colours = |app: &App, entity: Entity| {
            let node = app.world().entity(entity);
            [
                node.get::<BackgroundColor>().unwrap().0,
                node.get::<OuterColor>().unwrap().0,
                node.get::<TextColor>().unwrap().0,
                node.get::<TextBackgroundColor>().unwrap().0,
                node.get::<StrikethroughColor>().unwrap().0,
                node.get::<UnderlineColor>().unwrap().0,
            ]
        };
        let written = colours(&app, node);
        let mut entity = app.world_mut().entity_mut(node);
        entity.get_mut::<BackgroundColor>().unwrap().0 = written[0];
        entity.get_mut::<OuterColor>().unwrap().0 = written[1];
        entity.get_mut::<TextColor>().unwrap().0 = written[2];
        entity.get_mut::<TextBackgroundColor>().unwrap().0 = written[3];
        entity.get_mut::<StrikethroughColor>().unwrap().0 = written[4];
        entity.get_mut::<UnderlineColor>().unwrap().0 = written[5];
        let copy = app
            .world_mut()
            .entity_mut(node)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<ChildOf>();
            });
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(colours(&app, node), written, "the node's writes");
        assert_eq!(colours(&app, copy), written, "the copy's, as the node's");
    }

    /// A node under one fade, and another under a slower one, red, each
    /// half dimmed, as far as its own fade left it: gives the roots and
    /// the nodes, and the other's red.
    fn two_fades(app: &mut App) -> ((Entity, Entity), (Entity, Entity), Color) {
        let (root, node) = half_faded(app);
        let red = Color::srgb(1.0, 0.0, 0.0);
        let other_root = app.world_mut().spawn(Node::default()).id();
        let other = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(red),
                OuterColor(red),
                ChildOf(other_root),
            ))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(other_root)
            .insert(FadeOut::new(4.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        let (left, other_left) = (alpha(app, node), alpha(app, other));
        assert!(left < other_left && other_left < 1.0, "{left} {other_left}");
        ((root, node), (other_root, other), red)
    }

    /// A faded node copied over a node under another fade by a clone that
    /// leaves a colour out (a deny of the background) leaves the other
    /// that colour, its own, which it has, red, once its fade is taken
    /// away; and the colours the clone copied are the node's, white, and
    /// dimmed meanwhile as the other's fade dims its own.
    ///
    /// Wrong answers: the colour the clone left out, as the other's fade
    /// left it, dimmed, taken for the copy's own (ruled out by a red of
    /// full alpha after); the copied node's own put over it (ruled out by
    /// red, not white); and the colours the clone copied dimmed as the
    /// copied node's fade had them, so that the other's fade dims them
    /// from there, or takes them for the game's (ruled out by the copy's
    /// text as dimmed as its background, and white of full alpha after).
    #[test]
    fn a_colour_the_clone_left_out_is_the_faded_nodes_own() {
        let mut app = app();
        let ((root, node), (other_root, other), red) = two_fades(&mut app);
        bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut())
            .deny::<(ChildOf, BackgroundColor)>()
            .clone_entity(node, other);
        app.world_mut().flush();
        app.update();
        let text = app.world().get::<TextColor>(other).unwrap().0.alpha();
        assert_eq!(text, alpha(&app, other), "dimmed as its own");
        for fading in [root, other_root] {
            app.world_mut().entity_mut(fading).remove::<FadeOut>();
        }
        app.update();
        let entity = app.world().entity(other);
        assert_eq!(entity.get::<BackgroundColor>().unwrap().0, red, "its own");
        assert_eq!(entity.get::<OuterColor>().unwrap().0, Color::WHITE);
        assert_eq!(entity.get::<TextColor>().unwrap().0, Color::WHITE);
    }

    /// A faded node copied with Bevy's `InsertMode::Keep` over another
    /// node leaves it the colours it has, its red, and gives it those it
    /// lacks as the game set them on the node, white, once every fade is
    /// taken away, whether a fade of its own holds it or none does; under
    /// one, dimmed meanwhile as that dims its own.
    ///
    /// Wrong answers: the colours the clone wrote, as the copied node's
    /// fade left them, dimmed, taken for the game's, as a write made under
    /// a fade is (ruled out by white of full alpha after); its own taken
    /// over by the node's (ruled out by red after); and the colours it
    /// lacked dimmed as the copied node's fade had them, not as its own
    /// (ruled out by its text as dimmed as its background).
    #[test]
    fn a_keep_clone_over_a_faded_node_gives_it_the_colours_it_lacks() {
        for faded in [false, true] {
            let mut app = app();
            let ((root, node), (other_root, other), red) = two_fades(&mut app);
            if !faded {
                app.world_mut().entity_mut(other_root).remove::<FadeOut>();
                app.update();
            }
            bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut())
                .deny::<ChildOf>()
                .insert_mode(bevy::ecs::bundle::InsertMode::Keep)
                .clone_entity(node, other);
            app.world_mut().flush();
            app.update();
            let text = app.world().get::<TextColor>(other).unwrap().0.alpha();
            assert_eq!(text, alpha(&app, other), "faded {faded}: dimmed as its own");
            for fading in [root, other_root] {
                app.world_mut().entity_mut(fading).remove::<FadeOut>();
            }
            app.update();
            let entity = app.world().entity(other);
            let at = format!("faded {faded}");
            assert_eq!(entity.get::<BackgroundColor>().unwrap().0, red, "{at}");
            assert_eq!(entity.get::<OuterColor>().unwrap().0, red, "{at}");
            assert_eq!(entity.get::<TextColor>().unwrap().0, Color::WHITE, "{at}");
            let underline = entity.get::<UnderlineColor>().unwrap().0;
            assert_eq!(underline, Color::WHITE, "{at}");
        }
    }

    /// A faded node copied with `InsertMode::Keep` over a node under
    /// another fade that has every colour it has, by a clone that copies
    /// the stand-in of one of them all the same (as one that has not yet
    /// caught up with a colour just put on the other would), leaves the
    /// other its own: red of full alpha once every fade is taken away.
    ///
    /// Wrong answer: the stand-in's coming taken for the colour's, so that
    /// the other's fade drops its own record of the colour, which it kept
    /// and the clone never wrote, and takes it as dimmed for its own
    /// (ruled out by red of full alpha after).
    #[test]
    fn a_keep_clone_takes_only_the_colours_it_wrote() {
        let mut app = app();
        let ((root, node), (other_root, other), red) = two_fades(&mut app);
        app.world_mut().entity_mut(other).insert((
            TextColor(red),
            TextBackgroundColor(red),
            StrikethroughColor(red),
            UnderlineColor(red),
        ));
        app.update();
        app.world_mut()
            .entity_mut(other)
            .remove::<hold::Stand<ColourTracks, BackgroundColor>>();
        bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut())
            .deny::<ChildOf>()
            .insert_mode(bevy::ecs::bundle::InsertMode::Keep)
            .clone_entity(node, other);
        app.world_mut().flush();
        app.update();
        for fading in [root, other_root] {
            app.world_mut().entity_mut(fading).remove::<FadeOut>();
        }
        app.update();
        let entity = app.world().entity(other);
        assert_eq!(entity.get::<BackgroundColor>().unwrap().0, red, "its own");
        assert_eq!(entity.get::<TextColor>().unwrap().0, red, "its own text");
    }

    /// A node under one fade copied over a node under another dims each
    /// colour the clone wrote as far as the other's fade has its own, as
    /// it lands, before any frame: each side of a border, and an image's
    /// tint, at the other's alpha.
    ///
    /// Wrong answers: a colour matched to the track of another component
    /// or another side, or not matched, and left as the copied node's
    /// fade had it (ruled out by every side, and the tint, at the other's
    /// alpha).
    #[test]
    fn a_copy_dims_each_colour_it_wrote_as_the_fade_it_lands_under() {
        let mut app = app();
        let ((_, node), (_, other), _) = two_fades(&mut app);
        let border = BorderColor {
            top: RED,
            right: GREEN,
            bottom: BLUE,
            left: GOLD,
        };
        let image = ImageNode {
            color: RED,
            ..default()
        };
        app.world_mut().entity_mut(node).insert((border, image));
        app.update();
        let other_left = alpha(&app, other);
        bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut())
            .deny::<ChildOf>()
            .clone_entity(node, other);
        let entity = app.world().entity(other);
        let border = entity.get::<BorderColor>().unwrap();
        let tint = entity.get::<ImageNode>().unwrap().color;
        for (at, colour, base) in [
            ("top", border.top, RED),
            ("right", border.right, GREEN),
            ("bottom", border.bottom, BLUE),
            ("left", border.left, GOLD),
            ("tint", tint, RED),
        ] {
            let want = base.alpha() * other_left;
            assert!(
                (colour.alpha() - want).abs() < 1e-5,
                "{at}: {} for {want}",
                colour.alpha()
            );
        }
    }

    /// A faded node whose record a move took, its colours denied alone
    /// (`without_required_by_components`), which leaves them and takes
    /// their stand-ins, is held again by its fade, the stand-ins back: so a clone
    /// of it with `InsertMode::Keep` onto a faded node with no background
    /// gives that one the node's white, of full alpha once the fades go.
    ///
    /// Wrong answer: the stand-in left off the node held again, so that
    /// the background the clone writes, dimmed, is taken for the other's
    /// own (ruled out by full alpha after).
    #[test]
    fn a_faded_node_whose_record_a_move_took_is_copied_as_the_game_had_it() {
        let mut app = app();
        let ((root, node), (other_root, other), _) = two_fades(&mut app);
        let away = app.world_mut().spawn_empty().id();
        bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut())
            .without_required_by_components(|builder| {
                builder.deny::<(
                    BackgroundColor,
                    BorderColor,
                    OuterColor,
                    TextColor,
                    TextBackgroundColor,
                    StrikethroughColor,
                    UnderlineColor,
                )>();
            })
            .deny::<ChildOf>()
            .move_components(true)
            .clone_entity(node, away);
        app.world_mut().flush();
        app.update();
        app.world_mut()
            .entity_mut(other)
            .remove::<BackgroundColor>();
        app.update();
        bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut())
            .deny::<ChildOf>()
            .insert_mode(bevy::ecs::bundle::InsertMode::Keep)
            .clone_entity(node, other);
        app.world_mut().flush();
        app.update();
        for fading in [root, other_root] {
            app.world_mut().entity_mut(fading).remove::<FadeOut>();
        }
        app.update();
        assert_eq!(alpha(&app, other), 1.0, "the node's white");
    }

    /// A faded node that the game takes its background off loses the
    /// background's stand-in with it, so a node under another fade copied
    /// over it with `InsertMode::Keep`, its other colours left out, gives
    /// it the copied node's white, of full alpha once the fades go.
    ///
    /// Wrong answer: the stand-in left behind, which Keep then keeps as
    /// the node's own, so that the clone tells the kit nothing and the
    /// background it writes, dimmed, is taken for the node's (ruled out by
    /// full alpha after).
    #[test]
    fn a_faded_node_that_loses_a_colour_loses_its_stand_in() {
        let mut app = app();
        let ((root, node), (other_root, other), _) = two_fades(&mut app);
        app.world_mut()
            .entity_mut(other)
            .remove::<BackgroundColor>();
        app.update();
        bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut())
            .deny::<(
                ChildOf,
                OuterColor,
                TextColor,
                TextBackgroundColor,
                StrikethroughColor,
                UnderlineColor,
            )>()
            .insert_mode(bevy::ecs::bundle::InsertMode::Keep)
            .clone_entity(node, other);
        app.world_mut().flush();
        app.update();
        for fading in [root, other_root] {
            app.world_mut().entity_mut(fading).remove::<FadeOut>();
        }
        app.update();
        assert_eq!(alpha(&app, other), 1.0, "the node's white");
    }
}
