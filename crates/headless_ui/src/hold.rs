//! Holding a component back on a node: something that wants a node to
//! have a component its own way for a while (a [`FadeOut`] over it, a
//! [`Carousel`] that hasn't committed the page it is on), without taking
//! the component from whoever else writes it.
//!
//! One rule for each: while a holder holds a node, it holds the
//! component at [`HeldAt::HELD`], or off the node ([`HeldOff`]). A write
//! by anyone else meanwhile is seen and recorded, and the node is held
//! back again; when the holder lets go, the latest write recorded is put
//! back, or, with none, what the node had before. Each holder keeps its
//! own record ([`Holds`]), so two can hold a component off one node: what
//! one puts back as it lets go is a write the other records, and the
//! node has the component again only once neither holds it.
//!
//! [`FadeOut`]: crate::anim::FadeOut
//! [`Carousel`]: crate::headless::Carousel

use bevy::{
    ecs::{change_detection::Tick, component::Mutable},
    input_focus::tab_navigation::TabIndex,
    picking::Pickable,
    prelude::*,
    ui::auto_directional_navigation::AutoDirectionalNavigation,
};

/// A component on each node held, which keeps a [`Holder`] of `T`.
pub(crate) trait Holds<T>: Component<Mutability = Mutable> {
    /// Its holder of `T`.
    fn holder(&mut self) -> &mut Holder<T>;
}

/// A component held at a value. Each holder has its [`hold_back`]
/// system, which sees a write by its change tick or its removal, and
/// holds the node back in that frame.
pub(crate) trait HeldAt: Component<Mutability = Mutable> + Clone + PartialEq {
    /// What a node held has.
    const HELD: Self;
}

/// A component held off the nodes held. Each holder has its [`hold_off`]
/// observer, which takes one put on such a node off again as it is put
/// there: nothing reads it meanwhile. One taken away from a node that,
/// held, has none can't be seen, so the one from before comes back.
pub(crate) trait HeldOff: Component + Clone + PartialEq {}

/// How a node takes the pointer: off it.
impl HeldAt for Pickable {
    const HELD: Self = Pickable::IGNORE;
}

/// Where a node is in the tab order: out of it, and not to be focused
/// at all. [`TabIndex(-1)`](TabIndex) would leave it out of the order,
/// but Bevy's `AcquireFocus` still focuses a node with any tab index.
impl HeldOff for TabIndex {}

/// Whether a node is on the arrows: off them. The marker has no value
/// that takes a node off them.
impl HeldOff for AutoDirectionalNavigation {}

/// One component of a node held: what the node would have if it weren't.
///
/// A write by anyone else is known by the component's change tick,
/// whatever it writes, even just what the holder holds it at, and its
/// removal by Bevy's [`RemovedComponents`]. A write past change detection
/// is not seen, as Bevy means it. The holder's own writes go unseen:
/// those it makes in [`hold_back`] are older than its next run, and one
/// it makes by a command, putting the component in, is known by its tick.
#[derive(Debug)]
pub(crate) struct Holder<T> {
    /// What the node would have if it weren't held.
    without: Option<T>,
    /// The tick of the holder's own last write made by a command, until
    /// [`hold_back`] next finds the component written: a write found at
    /// that tick is the holder's own.
    ours: Option<Tick>,
}

impl<T: HeldOff> Holder<T> {
    /// Takes `node` over: records what it has, and takes it off.
    pub(crate) fn seize_off(node: &mut EntityWorldMut) -> Self {
        Holder {
            without: node.take::<T>(),
            ours: None,
        }
    }
}

impl<T: HeldAt> Holder<T> {
    /// Takes `node` over: records what it has, and holds it. Called from
    /// a command, which then calls [`pass_our_tick`].
    pub(crate) fn seize_at(node: &mut EntityWorldMut) -> Self {
        let without = node.get::<T>().cloned();
        let ours = match node.get_mut::<T>() {
            Some(mut found) => (*found != T::HELD).then(|| {
                *found = T::HELD;
                found.last_changed()
            }),
            None => {
                node.insert(T::HELD);
                node.get_ref::<T>().map(|found| found.last_changed())
            }
        };
        Holder { without, ours }
    }
}

impl<T: Component + Clone + PartialEq> Holder<T> {
    /// Puts back on `node`, which this holder no longer holds, what it
    /// would have if it weren't held. [`hold_back`] or [`hold_off`] has
    /// recorded the writes made before.
    pub(crate) fn put_back(self, node: &mut EntityWorldMut) {
        match self.without {
            Some(without) => {
                if node.get::<T>() != Some(&without) {
                    node.insert(without);
                }
            }
            None => {
                node.remove::<T>();
            }
        }
    }
}

/// Records each write by anyone else to a `T` on a node an `H` holds,
/// and holds the node back again. Visits only the nodes whose `T` was
/// written or taken away since it last ran, so that a frame no one
/// writes to costs nothing here.
pub(crate) fn hold_back<H: Holds<T>, T: HeldAt>(
    mut written: Query<(&mut H, &mut T), Changed<T>>,
    mut removed: RemovedComponents<T>,
    mut bare: Query<&mut H, Without<T>>,
    mut commands: Commands,
) {
    for (mut held, mut found) in &mut written {
        let holder = held.holder();
        if holder.ours.take() == Some(found.last_changed()) {
            continue;
        }
        holder.without = Some(found.clone());
        // Written here, it is older than this system's next run.
        found.set_if_neq(T::HELD);
    }
    for entity in removed.read() {
        if let Ok(mut held) = bare.get_mut(entity) {
            let holder = held.holder();
            holder.without = None;
            holder.ours = None;
            commands.queue(move |world: &mut World| hold_anew::<H, T>(world, entity));
        }
    }
}

/// Puts the held component back on `entity`, still held, from which
/// someone took it away, and marks the write as the holder's own. Queued
/// by [`hold_back`] for a node with an `H` and no `T`, and run at the
/// sync point straight after it, before anything else could change
/// either.
fn hold_anew<H: Holds<T>, T: HeldAt>(world: &mut World, entity: Entity) {
    let Ok(mut node) = world.get_entity_mut(entity) else {
        return;
    };
    node.insert(T::HELD);
    let tick = node.get_ref::<T>().map(|found| found.last_changed());
    if let Some(mut held) = node.get_mut::<H>() {
        held.holder().ours = tick;
    }
    pass_our_tick(world);
}

/// Moves the world's change tick on past writes a holder made by a
/// command, so that a write straight after them, before any system runs
/// (which moves it on), doesn't share their tick and isn't taken for the
/// holder's.
pub(crate) fn pass_our_tick(world: &mut World) {
    world.increment_change_tick();
}

/// Records a `T` put on a node an `H` holds, which holds it off, and
/// takes it off again, at once: a command of the observer's runs before
/// anything else does.
pub(crate) fn hold_off<H: Holds<T>, T: HeldOff>(
    insert: On<Insert<T>>,
    mut nodes: Query<(&mut H, &T)>,
    mut commands: Commands,
) {
    if let Ok((mut held, found)) = nodes.get_mut(insert.entity) {
        held.holder().without = Some(found.clone());
        commands.entity(insert.entity).try_remove::<T>();
    }
}
