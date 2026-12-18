//! What a fade holds back of a node besides its colours: a component it
//! sets as it wants it on each node under it, and puts back as the node
//! would have it without the fade.
//!
//! One rule for each: while a node is under a fade, the fade holds the
//! component at [`HeldAt::HELD`], or holds it off the node
//! ([`HeldOff`]). A write by anyone else meanwhile is seen and recorded,
//! and the node is held back again; when the fade is taken away, the
//! latest write recorded is put back, or, with none, what the node had
//! before the fade.

use bevy::{
    ecs::{change_detection::Tick, component::Mutable},
    input_focus::tab_navigation::TabIndex,
    picking::Pickable,
    prelude::*,
    ui::auto_directional_navigation::AutoDirectionalNavigation,
};

use super::Faded;

/// A component a fade holds on each node under it, at a value
/// ([`HeldAt`]) or off the node ([`HeldOff`]).
pub(super) trait Held: Component<Mutability = Mutable> + Clone + PartialEq {
    /// Its holder among a node's.
    fn holder(faded: &mut Faded) -> &mut Holder<Self>;
}

/// A component a fade holds at a value. Each has its [`hold_back`]
/// system, in [`FadeSystems`](super::FadeSystems), which sees a write by
/// its change tick or its removal, and holds the node back in that
/// frame.
pub(super) trait HeldAt: Held {
    /// What a node under a fade has.
    const HELD: Self;
}

/// A component a fade holds off the nodes under it. Each has its
/// [`hold_off`] observer, which takes one put on such a node off again
/// as it is put there: nothing reads it meanwhile. One taken away from a
/// node that, under the fade, has none can't be seen, so the one from
/// before comes back.
pub(super) trait HeldOff: Held {}

/// How a node takes the pointer: off it.
impl Held for Pickable {
    fn holder(faded: &mut Faded) -> &mut Holder<Self> {
        &mut faded.pickable
    }
}

impl HeldAt for Pickable {
    const HELD: Self = Pickable::IGNORE;
}

/// Where a node is in the tab order: out of it, and not to be focused
/// at all. [`TabIndex(-1)`](TabIndex) would leave it out of the order,
/// but Bevy's `AcquireFocus` still focuses a node with any tab index.
impl Held for TabIndex {
    fn holder(faded: &mut Faded) -> &mut Holder<Self> {
        &mut faded.tab_index
    }
}

impl HeldOff for TabIndex {}

/// Whether a node is on the arrows: off them. The marker has no value
/// that takes a node off them.
impl Held for AutoDirectionalNavigation {
    fn holder(faded: &mut Faded) -> &mut Holder<Self> {
        &mut faded.directional
    }
}

impl HeldOff for AutoDirectionalNavigation {}

/// One component of a node under a fade: what the node would have
/// without the fade.
///
/// A write by anyone else is known by the component's change tick,
/// whatever it writes, even just what the fade holds it at, and its
/// removal by Bevy's [`RemovedComponents`]. A write past change detection
/// is not seen, as Bevy means it. The fade's own writes go unseen: those
/// it makes in [`hold_back`] are older than its next run, and one it
/// makes by a command, putting the component in, is known by its tick.
#[derive(Debug)]
pub(super) struct Holder<T> {
    /// What the node would have without the fade.
    without: Option<T>,
    /// The tick of the fade's own last write made by a command, until
    /// [`hold_back`] next finds the component written: a write found at
    /// that tick is the fade's own.
    ours: Option<Tick>,
}

impl<T: HeldOff> Holder<T> {
    /// Takes `node` over, as a fade comes to cover it: records what it
    /// has, and takes it off.
    pub(super) fn seize_off(node: &mut EntityWorldMut) -> Self {
        Holder {
            without: node.take::<T>(),
            ours: None,
        }
    }
}

impl<T: HeldAt> Holder<T> {
    /// Takes `node` over, as a fade comes to cover it: records what it
    /// has, and holds it. Called from a command, which then calls
    /// [`pass_our_tick`].
    pub(super) fn seize_at(node: &mut EntityWorldMut) -> Self {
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

impl<T: Held> Holder<T> {
    /// Puts back on `node`, which no fade covers any more, what it would
    /// have without the fade. [`hold_back`] has recorded the writes made
    /// before, this frame's included.
    pub(super) fn put_back(self, node: &mut EntityWorldMut) {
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

/// Records each write by anyone else to a `T` on a node under a fade, and
/// holds the node back again. Visits only the nodes whose `T` was written
/// or taken away since it last ran, so that a frame of a fade no one
/// writes to costs nothing here.
pub(super) fn hold_back<T: HeldAt>(
    mut written: Query<(&mut Faded, &mut T), Changed<T>>,
    mut removed: RemovedComponents<T>,
    mut bare: Query<&mut Faded, Without<T>>,
    mut commands: Commands,
) {
    for (mut faded, mut found) in &mut written {
        let holder = T::holder(&mut faded);
        if holder.ours.take() == Some(found.last_changed()) {
            continue;
        }
        holder.without = Some(found.clone());
        // Written here, it is older than this system's next run.
        found.set_if_neq(T::HELD);
    }
    for entity in removed.read() {
        if let Ok(mut faded) = bare.get_mut(entity) {
            let holder = T::holder(&mut faded);
            holder.without = None;
            holder.ours = None;
            commands.queue(move |world: &mut World| hold_anew::<T>(world, entity));
        }
    }
}

/// Puts the held component back on `entity`, still under a fade, from
/// which someone took it away, and marks the write as the fade's own.
/// Queued by [`hold_back`] for a node with a [`Faded`] and no `T`, and
/// run at the sync point straight after it, before anything else could
/// change either.
fn hold_anew<T: HeldAt>(world: &mut World, entity: Entity) {
    let Ok(mut node) = world.get_entity_mut(entity) else {
        return;
    };
    node.insert(T::HELD);
    let tick = node.get_ref::<T>().map(|found| found.last_changed());
    if let Some(mut faded) = node.get_mut::<Faded>() {
        T::holder(&mut faded).ours = tick;
    }
    pass_our_tick(world);
}

/// Moves the world's change tick on past writes the fade made by a
/// command, so that a write straight after them, before any system runs
/// (which moves it on), doesn't share their tick and isn't taken for the
/// fade's.
pub(super) fn pass_our_tick(world: &mut World) {
    world.increment_change_tick();
}

/// Records a `T` put on a node under a fade, which holds it off, and
/// takes it off again, at once: a command of the observer's runs before
/// anything else does.
pub(super) fn hold_off<T: HeldOff>(
    insert: On<Insert<T>>,
    mut nodes: Query<(&mut Faded, &T)>,
    mut commands: Commands,
) {
    if let Ok((mut faded, found)) = nodes.get_mut(insert.entity) {
        T::holder(&mut faded).without = Some(found.clone());
        commands.entity(insert.entity).try_remove::<T>();
    }
}
