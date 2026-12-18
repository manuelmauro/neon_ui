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
/// [module](self)). It is despawned with its owner. Should it be given a
/// parent too, it is still under its owner, not under that parent.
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
    /// What `entity` is directly under: the owner of a popup, the parent
    /// of anything else.
    fn above(&self, entity: Entity) -> Option<Entity> {
        match self.owners.get(entity) {
            Ok(owner) => Some(owner.0),
            Err(_) => self.parents.get(entity).ok().map(ChildOf::parent),
        }
    }

    /// `entity`, then everything it is under, nearest first.
    pub(crate) fn up(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::successors(Some(entity), |&e| self.above(e))
    }

    /// `entity`, then everything under it: its children but its popups
    /// among them, which are under their owner; its popups; and theirs.
    pub(crate) fn down(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        let mut stack = vec![entity];
        std::iter::from_fn(move || {
            let entity = stack.pop()?;
            let children = self.children.get(entity).into_iter().flatten();
            stack.extend(children.filter(|&&child| !self.owners.contains(child)));
            stack.extend(self.popups.get(entity).into_iter().flatten());
            Some(entity)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    /// A node with a child holding a popup, whose part holds a popup of
    /// its own; a popup given a parent elsewhere; and a node beside.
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
    /// a popup in a popup included; a popup with a parent goes to its
    /// owner, not to that parent.
    ///
    /// Wrong answer: the hierarchy's own ancestors, which stop at a popup,
    /// or take a parented popup to its parent.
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
        assert_eq!(up(&mut world, t.stray), [t.stray, t.root]);
    }

    /// Down from a node goes into its children and their popups, and
    /// theirs, each once; a popup parented elsewhere is under its owner,
    /// not under its parent.
    ///
    /// Wrong answer: the hierarchy's descendants, which leave the popups
    /// out, or a walk that takes a parented popup in twice.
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
        let mut under_root = vec![t.root, t.child, t.popup, t.part, t.inner, t.stray];
        under_root.sort_unstable();
        assert_eq!(down(&mut world, t.root), under_root);
        assert_eq!(down(&mut world, t.elsewhere), [t.elsewhere]);
    }
}
