//! Popups: layers a node draws over the whole window, each a UI root of
//! its own, that still belong to the node.
//!
//! A popup (a [`Dropdown`](crate::headless::Dropdown)'s list, say) is out
//! of its owner's tree for everything that follows `ChildOf` in Bevy: it
//! is laid out, clipped and stacked as a root, so no panel or scroll
//! around its owner clips it, and the pointer and keys in it don't go up
//! through its owner and the widgets around it. For what the kit applies
//! to all that lies under a node, it is under its owner, as if it were one
//! of its children: a [`FadeOut`](crate::anim::FadeOut) over a node fades
//! the popups of what is under it, and makes them inert, as it does what
//! is under it in the tree. And a popup goes with its owner.

use bevy::{ecs::system::SystemParam, prelude::*, ui::ComputedUiTargetCamera};

use crate::schedule::UiPhase;

/// A popup of the node it names: a UI root of its own, drawn for that
/// node, its owner, by its owner's UI camera, and under it for what lies
/// under a node (see the [module](self)). It is despawned with its owner. Given a parent too, it
/// is no root: Bevy lays it out, draws it and sends its input in that
/// parent, and it is under that parent for the kit as well, its owner
/// only despawning it.
///
/// A popup's camera is its owner's, as a child's is its parent's: a root
/// popup's `UiTargetCamera` is the kit's, kept to the camera worked out
/// for its owner, and one the game puts on it is overwritten. To draw a
/// popup with another camera, draw its owner with it. Bevy reads a
/// `UiTargetCamera` only on a root, so a popup given a parent is drawn by
/// that parent's camera, and the kit leaves its `UiTargetCamera` alone.
///
/// Bevy's visibility doesn't reach a popup that is a root from its owner:
/// what spawns one closes or hides it while its owner is hidden, as a
/// [`Dropdown`](crate::headless::Dropdown) closes.
///
/// A node can't be its own popup's owner, nor be under it: a `PopupOf`
/// naming what is under the popup is taken off as it is put on, with a
/// warning, as Bevy takes off a relationship naming the entity itself. A
/// `ChildOf` that moves an owner under its own popup makes a loop, the
/// game's error, as a loop of `ChildOf` is in Bevy; the kit's walks end on
/// one, but what they cover in it is then left undefined.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = Popups)]
pub struct PopupOf(#[entities] pub Entity);

/// What the kit does with popups wherever they are walked: added by the
/// fades and by the headless widgets. Added more than once, it sets up
/// once.
pub(crate) struct PopupPlugin;

impl Plugin for PopupPlugin {
    fn build(&self, app: &mut App) {
        // While a plugin builds it isn't counted as added yet, so this
        // finds only an earlier one.
        if app.is_plugin_added::<PopupPlugin>() {
            return;
        }
        crate::schedule::add_phases(app);
        app.add_observer(refuse_loop)
            .add_systems(PostUpdate, follow_owners_cameras.in_set(UiPhase::Structure));
    }

    fn is_unique(&self) -> bool {
        false
    }
}

/// Takes off a `PopupOf` that names what is under the popup. An observer,
/// not a hook: it runs after the relationship is linked, so taking it off
/// unlinks it.
fn refuse_loop(insert: On<Insert<PopupOf>>, tree: UiTree, mut commands: Commands) {
    let entity = insert.entity;
    // A popup with a parent is under that parent, and one naming itself
    // Bevy refuses.
    let Ok(&PopupOf(owner)) = tree.owners.get(entity) else {
        return;
    };
    if owner == entity || tree.parents.contains(entity) {
        return;
    }
    if tree.up(owner).any(|e| e == entity) {
        warn!(
            "PopupOf({owner}) on {entity} names a node under it, which would put it under itself; \
             the PopupOf has been removed"
        );
        commands.entity(entity).remove::<PopupOf>();
    }
}

/// Has each popup that is a root drawn by its owner's UI camera, as a
/// child is drawn by its parent's: its `UiTargetCamera` follows the
/// camera worked out for the owner. Before the UI's own cameras are worked
/// out, from the owner's of the frame before, so one opened in `Update`
/// is drawn by it from its first frame.
fn follow_owners_cameras(
    popups: Query<(Entity, &PopupOf, Option<&UiTargetCamera>), Without<ChildOf>>,
    owners: Query<&ComputedUiTargetCamera>,
    mut commands: Commands,
) {
    for (popup, &PopupOf(owner), drawn_by) in &popups {
        let camera = owners.get(owner).ok().and_then(ComputedUiTargetCamera::get);
        if drawn_by.map(|c| c.0) != camera {
            match camera {
                Some(camera) => commands.entity(popup).insert(UiTargetCamera(camera)),
                None => commands.entity(popup).remove::<UiTargetCamera>(),
            };
        }
    }
}

/// `start`, then each entity `above` the last, until there is none, or
/// the walk is found going round a loop (by Brent's method: a mark moved
/// on at each power of two steps, and met again only on a loop), which
/// costs a comparison a step.
fn walk_up(
    start: Entity,
    above: impl Fn(Entity) -> Option<Entity>,
) -> impl Iterator<Item = Entity> {
    let (mut mark, mut steps, mut lap) = (start, 0u32, 1u32);
    std::iter::successors(Some(start), move |&e| {
        let next = above(e).filter(|&next| next != mark)?;
        steps += 1;
        if steps == lap {
            (mark, steps, lap) = (next, 0, lap.saturating_mul(2));
        }
        Some(next)
    })
}

/// The popups of a node (see [`PopupOf`]), despawned with it.
#[derive(Component, Debug, Default, PartialEq, Eq)]
#[relationship_target(relationship = PopupOf, linked_spawn)]
pub struct Popups(Vec<Entity>);

impl<'a> IntoIterator for &'a Popups {
    type Item = &'a Entity;
    type IntoIter = std::slice::Iter<'a, Entity>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// The UI as the kit sees what lies under a node: its children, and its
/// popups, and theirs. It is Bevy's hierarchy, which layout, clipping and
/// input follow, but at a popup that is a root: Bevy takes that as a root
/// of its own, and this walk goes on to its owner.
#[derive(SystemParam)]
pub(crate) struct UiTree<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    owners: Query<'w, 's, &'static PopupOf>,
    children: Query<'w, 's, &'static Children>,
    popups: Query<'w, 's, &'static Popups>,
}

/// What a node is directly under, from its `ChildOf` and `PopupOf`: its
/// parent, or the owner of a popup that has none.
fn above(parent: Option<&ChildOf>, owner: Option<&PopupOf>) -> Option<Entity> {
    match parent {
        Some(parent) => Some(parent.parent()),
        None => owner.map(|owner| owner.0),
    }
}

/// What is directly under a node, from its `Children` and `Popups`: its
/// children, and its popups but those with a parent (`parented`), which
/// are under that parent.
fn below<'a>(
    children: Option<&'a Children>,
    popups: Option<&'a Popups>,
    parented: impl Fn(Entity) -> bool + 'a,
) -> impl Iterator<Item = Entity> + 'a {
    let popups = popups.into_iter().flatten().copied();
    children
        .into_iter()
        .flatten()
        .copied()
        .chain(popups.filter(move |&popup| !parented(popup)))
}

/// `entity`, then everything it is under, nearest first, read from
/// `world`: [`UiTree::up`] for code that changes the world as it walks.
pub(crate) fn up_in(world: &World, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
    walk_up(entity, move |e| above(world.get(e), world.get(e)))
}

/// What is directly under `entity`, read from `world`: one step of
/// [`UiTree::down`], for code that changes the world as it walks.
pub(crate) fn below_in(world: &World, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
    below(world.get(entity), world.get(entity), move |popup| {
        world.get::<ChildOf>(popup).is_some()
    })
}

impl UiTree<'_, '_> {
    /// What `entity` is directly under: its parent, or the owner of a
    /// popup that has none.
    fn above(&self, entity: Entity) -> Option<Entity> {
        above(self.parents.get(entity).ok(), self.owners.get(entity).ok())
    }

    /// `entity`, then everything it is under, nearest first. On a loop
    /// (see [`PopupOf`]) it ends, some of the loop given twice.
    pub(crate) fn up(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        walk_up(entity, |e| self.above(e))
    }

    /// `entity`, then everything under it: its children; its popups but
    /// those with a parent, which are under that parent; and theirs. A
    /// walk down reaches a loop only from a node on it, as each node is
    /// under one other, so it ends there, back at `entity`.
    pub(crate) fn down(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        let start = entity;
        let mut stack = vec![entity];
        std::iter::from_fn(move || {
            let entity = stack.pop()?;
            let under = below(
                self.children.get(entity).ok(),
                self.popups.get(entity).ok(),
                |popup| self.parents.contains(popup),
            );
            stack.extend(under.filter(|&e| e != start));
            Some(entity)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    /// A node with a child holding a popup, whose part holds a popup of
    /// its own; and a node beside, holding a popup of the root as its
    /// child.
    struct Tree {
        root: Entity,
        child: Entity,
        popup: Entity,
        part: Entity,
        inner: Entity,
        stray: Entity,
        elsewhere: Entity,
    }

    fn tree(world: &mut World) -> Tree {
        let root = world.spawn_empty().id();
        let child = world.spawn(ChildOf(root)).id();
        let popup = world.spawn(PopupOf(child)).id();
        let part = world.spawn(ChildOf(popup)).id();
        let inner = world.spawn(PopupOf(part)).id();
        let elsewhere = world.spawn_empty().id();
        let stray = world.spawn((PopupOf(root), ChildOf(elsewhere))).id();
        Tree {
            root,
            child,
            popup,
            part,
            inner,
            stray,
            elsewhere,
        }
    }

    /// Up from a popup's part goes through the popup to its owner and on,
    /// a popup in a popup included; a popup with a parent goes to that
    /// parent, not to its owner.
    ///
    /// Wrong answer: the hierarchy's own ancestors, which stop at a popup,
    /// or an owner that wins over a parent.
    #[test]
    fn up_goes_from_a_popup_to_its_owner() {
        let mut world = World::new();
        let t = tree(&mut world);
        let up = |world: &mut World, e| {
            world
                .run_system_once(move |tree: UiTree| tree.up(e).collect::<Vec<_>>())
                .unwrap()
        };
        assert_eq!(
            up(&mut world, t.inner),
            [t.inner, t.part, t.popup, t.child, t.root]
        );
        assert_eq!(up(&mut world, t.stray), [t.stray, t.elsewhere]);
    }

    /// Down from a node goes into its children and their popups, and
    /// theirs, each once; a popup parented elsewhere is under its parent,
    /// not under its owner.
    ///
    /// Wrong answer: the hierarchy's descendants, which leave the popups
    /// out, or a walk that takes a parented popup in under its owner too.
    #[test]
    fn down_takes_in_popups_once() {
        let mut world = World::new();
        let t = tree(&mut world);
        let down = |world: &mut World, e| {
            let mut found = world
                .run_system_once(move |tree: UiTree| tree.down(e).collect::<Vec<_>>())
                .unwrap();
            found.sort_unstable();
            found
        };
        let mut under_root = vec![t.root, t.child, t.popup, t.part, t.inner];
        under_root.sort_unstable();
        assert_eq!(down(&mut world, t.root), under_root);
        let mut elsewhere = vec![t.elsewhere, t.stray];
        elsewhere.sort_unstable();
        assert_eq!(down(&mut world, t.elsewhere), elsewhere);
    }

    use crate::anim::{AfterFade, AnimPlugin, FadeOut};
    use bevy::{picking::Pickable, time::TimeUpdateStrategy};
    use std::time::Duration;

    /// A fade a tenth of the way after a frame, and never over.
    const FADE: FadeOut = FadeOut::new(1.0, AfterFade::Stay);

    fn fade_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AnimPlugin)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )));
        app
    }

    fn node(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id()
    }

    fn alpha(app: &App, entity: Entity) -> f32 {
        app.world()
            .get::<BackgroundColor>(entity)
            .unwrap()
            .0
            .alpha()
    }

    /// Whether `entity` is inert: held off the pointer, as a fade does.
    fn inert(app: &App, entity: Entity) -> bool {
        app.world().get::<Pickable>(entity) == Some(&Pickable::IGNORE)
    }

    fn frames(app: &mut App, n: usize) {
        for _ in 0..n {
            app.update();
        }
    }

    /// A popup given a parent is that parent's child, where Bevy lays it
    /// out, draws it and sends its input: a fade over the parent covers it,
    /// whether it was spawned there or moved there, and it stays covered as
    /// its `PopupOf` is taken off.
    ///
    /// Wrong answer: the owner wins, leaving the popup lit and live in the
    /// parent fading around it. Ruled out by the owner, under no fade,
    /// staying lit.
    #[test]
    fn a_popup_with_a_parent_is_under_the_parent() {
        let mut app = fade_app();
        let screen = node(&mut app);
        let owner = node(&mut app);
        let spawned = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                PopupOf(owner),
                ChildOf(screen),
            ))
            .id();
        let moved = node(&mut app);
        app.world_mut().entity_mut(moved).insert(PopupOf(owner));
        app.world_mut().entity_mut(screen).insert(FADE);
        app.world_mut().entity_mut(moved).insert(ChildOf(screen));
        frames(&mut app, 3);
        let faint = alpha(&app, screen);
        assert!(faint < 1.0, "the screen fades: {faint}");
        for popup in [spawned, moved] {
            assert_eq!(alpha(&app, popup), faint);
            assert!(inert(&app, popup));
        }
        assert_eq!(alpha(&app, owner), 1.0);
        assert!(!inert(&app, owner));

        app.world_mut().entity_mut(spawned).remove::<PopupOf>();
        frames(&mut app, 3);
        assert_eq!(alpha(&app, spawned), alpha(&app, screen));
        assert!(inert(&app, spawned));
    }

    /// A popup whose parent is taken away is a root again, under its
    /// owner: one whose owner is under a fade comes under it as it loses
    /// its parent.
    ///
    /// Wrong answer: only an inserted `ChildOf` or `PopupOf` takes in a
    /// newcomer, leaving it lit under its fading owner. Ruled out against
    /// the popup's parent, under no fade.
    #[test]
    fn a_popup_losing_its_parent_comes_under_its_owner() {
        let mut app = fade_app();
        let screen = node(&mut app);
        let owner = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(screen),
            ))
            .id();
        let host = node(&mut app);
        let popup = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                PopupOf(owner),
                ChildOf(host),
            ))
            .id();
        app.world_mut().entity_mut(screen).insert(FADE);
        frames(&mut app, 2);
        assert_eq!(alpha(&app, popup), 1.0, "lit in its parent");
        app.world_mut().entity_mut(popup).remove::<ChildOf>();
        assert!(inert(&app, popup), "inert as it comes under the fade");
        frames(&mut app, 2);
        assert_eq!(alpha(&app, popup), alpha(&app, owner));
        assert!(alpha(&app, owner) < 1.0);
        assert_eq!(alpha(&app, host), 1.0);
    }

    /// A `PopupOf` that would put a node under itself, its owner being
    /// under it, is taken off as it is put on, as Bevy takes off a
    /// relationship to the entity itself; a fade on it then runs. One on a
    /// popup with a parent, which is under that parent and so makes no
    /// loop, is kept.
    ///
    /// Wrong answer: a walk up from the popup that goes round the loop for
    /// ever. Ruled out by the frames finishing, and the popup left a root.
    /// Also ruled out: refusing an owner under the popup whatever its
    /// parent, by the parented popup keeping its owner.
    #[test]
    fn a_popup_of_what_is_under_it_is_refused() {
        let mut app = fade_app();
        let popup = node(&mut app);
        let part = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(popup),
            ))
            .id();
        let host = node(&mut app);
        let parented = app.world_mut().spawn((Node::default(), ChildOf(host))).id();
        let its_part = app
            .world_mut()
            .spawn((Node::default(), ChildOf(parented)))
            .id();
        app.world_mut().entity_mut(popup).insert(PopupOf(part));
        app.world_mut()
            .entity_mut(parented)
            .insert(PopupOf(its_part));
        app.world_mut().entity_mut(popup).insert(FADE);
        frames(&mut app, 3);
        assert_eq!(app.world().get::<PopupOf>(popup), None);
        assert!(app.world().get::<Popups>(part).is_none());
        assert!(inert(&app, part));
        assert_eq!(alpha(&app, part), alpha(&app, popup));
        assert_eq!(
            app.world().get::<PopupOf>(parented),
            Some(&PopupOf(its_part))
        );
    }

    /// A loop that a `ChildOf` closes through a popup, an owner moved
    /// under its own popup, is the game's error, as a loop of `ChildOf`
    /// is in Bevy; the kit's walks still end on it, from a node on the
    /// loop and from one under it.
    ///
    /// Wrong answer: walks that stop only at a root, and so go round the
    /// loop for ever. Ruled out by the frames finishing.
    #[test]
    fn walks_end_on_a_loop_through_a_popup() {
        let mut app = fade_app();
        let owner = node(&mut app);
        let popup = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                PopupOf(owner),
            ))
            .id();
        let part = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(popup),
            ))
            .id();
        let under = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(part),
            ))
            .id();
        app.world_mut().entity_mut(owner).insert(FADE);
        app.world_mut().entity_mut(owner).insert(ChildOf(part));
        frames(&mut app, 3);
        for e in [owner, popup, part, under] {
            assert!(inert(&app, e));
            assert!(alpha(&app, e) < 1.0);
        }
    }

    /// A popup moved to an owner under a fade comes under it as it is
    /// moved, and moved back out it is put back.
    ///
    /// Wrong answer: popups taken in only as they are spawned, or kept
    /// under a fade they have left. Ruled out against the popup's first
    /// owner, under no fade.
    #[test]
    fn a_popup_moved_into_a_fade_and_out_follows_its_owner() {
        let mut app = fade_app();
        let screen = node(&mut app);
        let faded_owner = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(screen),
            ))
            .id();
        let owner = node(&mut app);
        let popup = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                PopupOf(owner),
            ))
            .id();
        app.world_mut().entity_mut(screen).insert(FADE);
        frames(&mut app, 2);
        assert_eq!(alpha(&app, popup), 1.0);
        assert!(!inert(&app, popup));

        app.world_mut()
            .entity_mut(popup)
            .insert(PopupOf(faded_owner));
        assert!(inert(&app, popup), "inert as it is moved");
        frames(&mut app, 2);
        assert_eq!(alpha(&app, popup), alpha(&app, screen));
        assert!(alpha(&app, screen) < 1.0);

        app.world_mut().entity_mut(popup).insert(PopupOf(owner));
        frames(&mut app, 1);
        assert_eq!(alpha(&app, popup), 1.0);
        assert!(!inert(&app, popup));
        assert_eq!(alpha(&app, owner), 1.0);
    }

    /// Fades multiply through popups as through children: a popup of a
    /// node two below a faded screen, under a fade on that node, is as
    /// faint as both make it; a popup of a part of that popup, with a fade
    /// of its own, as all three. Each fade runs as long on a node of its
    /// own beside.
    ///
    /// Wrong answer: a walk that goes from a popup to its owner on the
    /// first step and on by the hierarchy alone, missing a popup in a
    /// popup; or one that takes only the nearest fade.
    #[test]
    fn fades_multiply_through_popups() {
        let mut app = fade_app();
        let fades = [1.0, 2.0, 4.0].map(|s| FadeOut::new(s, AfterFade::Stay));
        let screen = node(&mut app);
        let between = app
            .world_mut()
            .spawn((Node::default(), ChildOf(screen)))
            .id();
        let owner = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                ChildOf(between),
            ))
            .id();
        let popup = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                PopupOf(owner),
            ))
            .id();
        let part = app
            .world_mut()
            .spawn((Node::default(), ChildOf(popup)))
            .id();
        let inner = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                PopupOf(part),
            ))
            .id();
        let alone = [0, 1, 2].map(|_| node(&mut app));
        for (e, fade) in [screen, owner, inner].into_iter().zip(fades) {
            app.world_mut().entity_mut(e).insert(fade);
        }
        for (e, fade) in alone.into_iter().zip(fades) {
            app.world_mut().entity_mut(e).insert(fade);
        }
        frames(&mut app, 4);
        let [a, b, c] = alone.map(|e| alpha(&app, e));
        assert!(a < b && b < c && c < 1.0, "{a} {b} {c}");
        assert!((alpha(&app, popup) - a * b).abs() < 1e-6);
        assert!((alpha(&app, inner) - a * b * c).abs() < 1e-6);
        assert!(inert(&app, part) && inert(&app, inner));
    }
}
