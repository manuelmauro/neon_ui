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

use bevy::{ecs::system::SystemParam, prelude::*};

/// A popup of the node it names: a UI root of its own, drawn for that
/// node, its owner, and under it for what lies under a node (see the
/// [module](self)). It is despawned with its owner. Given a parent too, it
/// is no root: Bevy lays it out, draws it and sends its input in that
/// parent, and it is under that parent for the kit as well, its owner
/// only despawning it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = Popups)]
pub struct PopupOf(#[entities] pub Entity);

/// The popups of a node (see [`PopupOf`]), despawned with it.
#[derive(Component, Debug, Default, PartialEq, Eq)]
#[relationship_target(relationship = PopupOf, linked_spawn)]
pub struct Popups(Vec<Entity>);

impl std::ops::Deref for Popups {
    type Target = [Entity];

    fn deref(&self) -> &[Entity] {
        &self.0
    }
}

impl<'a> IntoIterator for &'a Popups {
    type Item = &'a Entity;
    type IntoIter = std::slice::Iter<'a, Entity>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// The UI as the kit sees what lies under a node: its children, and its
/// popups, and theirs.
#[derive(SystemParam)]
pub(crate) struct UiTree<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    owners: Query<'w, 's, &'static PopupOf>,
    children: Query<'w, 's, &'static Children>,
    popups: Query<'w, 's, &'static Popups>,
}

impl UiTree<'_, '_> {
    /// What `entity` is directly under: its parent, or the owner of a
    /// popup that has none.
    fn above(&self, entity: Entity) -> Option<Entity> {
        match self.parents.get(entity) {
            Ok(parent) => Some(parent.parent()),
            Err(_) => self.owners.get(entity).ok().map(|owner| owner.0),
        }
    }

    /// `entity`, then everything it is under, nearest first.
    pub(crate) fn up(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::successors(Some(entity), |&e| self.above(e))
    }

    /// `entity`, then everything under it: its children; its popups but
    /// those with a parent, which are under that parent; and theirs.
    pub(crate) fn down(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        let mut stack = vec![entity];
        std::iter::from_fn(move || {
            let entity = stack.pop()?;
            stack.extend(self.children.get(entity).into_iter().flatten());
            let popups = self.popups.get(entity).into_iter().flatten();
            stack.extend(popups.filter(|&&popup| !self.parents.contains(popup)));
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
}
