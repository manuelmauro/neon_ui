//! Holding a whole component back on a node: something that wants a node
//! to have a component its own way for a while (a [`FadeOut`] over it, a
//! [`Carousel`] that hasn't committed the page it is on), without taking
//! the component from whoever else writes it.
//!
//! One rule for each: while a holder holds a node, it holds the
//! component at a value ([`HeldAt`]), off the node ([`HeldOff`]), or, a
//! marker, on it ([`HeldOn`]). A write by anyone else meanwhile is seen
//! and recorded, and the node is held back again; when the holder lets
//! go, the latest write recorded is put back, or, with none, what the
//! node had before.
//!
//! - A component held at a value has one holder, named by its policy
//!   ([`HeldAt::By`]): two would each take the other's held value for a
//!   write.
//! - The components held off are the keys ([`Keys`]: the tab index and
//!   the arrows), and any number of holders can hold them off one node,
//!   each keeping its own record ([`HoldsKeys`]): what one puts back as it
//!   lets go is a write the others record, and the node has its keys
//!   again only once none holds them.
//! - A marker held on (`InteractionDisabled`, a lock) has any number of
//!   holders too, but one record on the node that all of them share
//!   ([`Kept`]): what the node would have without any of them, and how
//!   many hold it. The node is let go of once none does; and whether it
//!   would have the marker without one of them, which a look asks of the
//!   scroll's hold, is known.
//!
//! A holder takes a node over with [`hold`] and lets go of it with
//! [`let_go`]. What it holds a node for (a fade around it, a page out of
//! the carousel's commit, a stepper's key at its end) is its own; what
//! counts as under a node is the kit's [`UiTree`](crate::popup::UiTree).
//! Fields of a component (the screen readers' hidden flag) are held by
//! rules of their own, outside this module.
//!
//! [`FadeOut`]: crate::anim::FadeOut
//! [`Carousel`]: crate::headless::Carousel

use std::marker::PhantomData;

use bevy::{
    ecs::{change_detection::Tick, component::Mutable},
    input_focus::tab_navigation::TabIndex,
    prelude::*,
    ui::{InteractionDisabled, auto_directional_navigation::AutoDirectionalNavigation},
    ui_widgets::{SelectedTab, Tab},
};

/// A holder: its component on each node it holds, made as it takes the
/// node over and given up as it lets go. Taken over and let go of only by
/// [`hold`] and [`let_go`].
pub(crate) trait Holding: Component<Mutability = Mutable> + Sized {
    /// Takes `node` over: records what it has and holds it back.
    fn seize(node: &mut EntityWorldMut) -> Self;

    /// Puts back on `node`, which no longer has this holder, what it
    /// would have if it weren't held.
    fn put_back(self, node: &mut EntityWorldMut);
}

/// Has `H` hold `node`, unless it holds it already, which keeps the
/// record it has.
pub(crate) fn hold<H: Holding>(node: &mut EntityWorldMut) {
    if !node.contains::<H>() {
        let held = H::seize(node);
        node.insert(held);
    }
}

/// Has `H` let go of `node`, if it holds it: takes the holder off first,
/// so that its own observers don't take what it puts back for a write
/// and hold it off again.
pub(crate) fn let_go<H: Holding>(node: &mut EntityWorldMut) {
    if let Some(held) = node.take::<H>() {
        held.put_back(node);
    }
}

/// Has `H` hold a node if `on`, and let go of it if not: a command for
/// the node, which may be gone by the time it runs.
pub(crate) fn holding<H: Holding>(on: bool) -> impl FnOnce(EntityWorldMut) {
    move |mut node| {
        if on {
            hold::<H>(&mut node);
        } else {
            let_go::<H>(&mut node);
        }
    }
}

/// A component held at a value, by one holder. That holder's
/// [`hold_back`] system sees a write by its change tick or its removal,
/// and holds the node back in that frame.
pub(crate) trait HeldAt: Component<Mutability = Mutable> + Clone + PartialEq {
    /// What a node held has.
    const HELD: Self;

    /// The one holder, which keeps an [`At`] of it.
    type By: Component<Mutability = Mutable>;

    /// The holder's record of it.
    fn record(by: &mut Self::By) -> &mut At<Self>;
}

/// A component held off the nodes held: one of the [`Keys`]. Each holder
/// has its [`hold_off`] observer, which takes one put on such a node off
/// again as it is put there: nothing reads it meanwhile. One taken away
/// from a node that, held, has none can't be seen, so the one from before
/// comes back. A key that a component put on such a node requires (Bevy's
/// `Tab` requires a `TabIndex`) comes with it as anyone's write does, and
/// so is recorded as the latest.
pub(crate) trait HeldOff: Component + Clone + PartialEq {
    /// Its record among the keys.
    fn record(keys: &mut Keys) -> &mut Off<Self>;
}

/// Where a node is in the tab order: out of it, and not to be focused
/// at all. [`TabIndex(-1)`](TabIndex) would leave it out of the order,
/// but Bevy's `AcquireFocus` still focuses a node with any tab index.
impl HeldOff for TabIndex {
    fn record(keys: &mut Keys) -> &mut Off<Self> {
        &mut keys.tab_index
    }
}

/// Whether a node is on the arrows: off them. The marker has no value
/// that takes a node off them.
impl HeldOff for AutoDirectionalNavigation {
    fn record(keys: &mut Keys) -> &mut Off<Self> {
        &mut keys.directional
    }
}

/// A marker held on the nodes held, by any number of holders sharing one
/// record of it on each node ([`Kept`]). A write by anyone else is an
/// insert or a removal, seen as it is made by the observers [`keep_on`]
/// adds; one taken away from a held node is put back at the next command
/// flush.
pub(crate) trait HeldOn: Component + Default {}

/// Whether a control takes input: it doesn't, held locked.
impl HeldOn for InteractionDisabled {}

/// A component of a node held at a value: what the node would have if it
/// weren't held.
///
/// A write by anyone else is known by the component's change tick,
/// whatever it writes, even just what the holder holds it at, and its
/// removal by Bevy's [`RemovedComponents`]. A write past change detection
/// is not seen, as Bevy means it. The holder's own writes go unseen:
/// those it makes in [`hold_back`] are older than its next run, and one
/// it makes by a command, putting the component in, is known by its tick.
#[derive(Debug)]
pub(crate) struct At<T> {
    /// What the node would have if it weren't held.
    without: Option<T>,
    /// The tick of the holder's own last write made by a command, until
    /// [`hold_back`] next finds the component written: a write found at
    /// that tick is the holder's own.
    ours: Option<Tick>,
}

impl<T: HeldAt> At<T> {
    /// Takes `node` over: records what it has, and holds it. Moves the
    /// world's change tick on past the write, so that a write straight
    /// after it, before any system runs, isn't taken for the holder's.
    pub(crate) fn seize(node: &mut EntityWorldMut) -> Self {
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
        node.world_scope(World::increment_change_tick);
        At { without, ours }
    }

    /// Puts back on `node` what it would have if it weren't held: called
    /// from [`Holding::put_back`].
    pub(crate) fn put_back(self, node: &mut EntityWorldMut) {
        put_back(self.without, node);
    }
}

/// A component of a node held off it: what the node would have if it
/// weren't held. A write by anyone else is an insert, seen by
/// [`hold_off`].
#[derive(Debug)]
pub(crate) struct Off<T> {
    /// What the node would have if it weren't held.
    without: Option<T>,
}

impl<T: HeldOff> Off<T> {
    fn seize(node: &mut EntityWorldMut) -> Self {
        Off {
            without: node.take::<T>(),
        }
    }

    fn put_back(self, node: &mut EntityWorldMut) {
        put_back(self.without, node);
    }
}

/// Puts `without` on `node`, or takes what is there off for none.
fn put_back<T: Component + PartialEq>(without: Option<T>, node: &mut EntityWorldMut) {
    match without {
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

/// A marker held on a node: the node's one record of it, shared by every
/// holder that holds it there. Made as the first holder takes the node
/// over, and taken off as the last lets go.
///
/// The holders' own inserts and removals go unseen, as each is made with
/// the record off the node: the first holder's insert before the record
/// is put on, the last one's removal after it is taken off, and the
/// insert holding the node anew with the record lifted off for it.
#[derive(Component, Debug)]
pub(crate) struct Kept<T: HeldOn> {
    /// Whether the node would have the marker if no holder held it: the
    /// latest write by anyone else, or, with none, what it had before.
    without: bool,
    /// How many holders hold the node.
    holders: u32,
    held: PhantomData<fn() -> T>,
}

impl<T: HeldOn> Kept<T> {
    /// Takes `node` over for one more holder: called from
    /// [`Holding::seize`]. The first records whether the node has the
    /// marker, and puts it on.
    pub(crate) fn seize(node: &mut EntityWorldMut) {
        if let Some(mut kept) = node.get_mut::<Kept<T>>() {
            kept.holders += 1;
            return;
        }
        let without = node.contains::<T>();
        if !without {
            node.insert(T::default());
        }
        node.insert(Kept::<T> {
            without,
            holders: 1,
            held: PhantomData,
        });
    }

    /// Lets go of `node` for one of its holders: called from
    /// [`Holding::put_back`]. The last puts back what the node would
    /// have without them.
    pub(crate) fn put_back(node: &mut EntityWorldMut) {
        let Some(mut kept) = node.get_mut::<Kept<T>>() else {
            return;
        };
        kept.holders = kept.holders.saturating_sub(1);
        if kept.holders > 0 {
            return;
        }
        if node.take::<Kept<T>>().is_some_and(|kept| !kept.without) {
            node.remove::<T>();
        }
    }

    /// Whether the node would have the marker if any one of its holders
    /// let go: by the latest write of anyone else, or by another holder.
    pub(crate) fn without_one(&self) -> bool {
        self.without || self.holders > 1
    }
}

/// Holds `T` on the nodes its holders hold: one pair of observers for
/// all of them, added once however many plugins ask.
pub(crate) fn keep_on<T: HeldOn>(app: &mut App) {
    if !app.is_plugin_added::<KeepOn<T>>() {
        app.add_plugins(KeepOn::<T>(PhantomData));
    }
}

/// The observers that hold `T` on the nodes held.
struct KeepOn<T>(PhantomData<fn() -> T>);

impl<T: HeldOn> Plugin for KeepOn<T> {
    fn build(&self, app: &mut App) {
        app.add_observer(kept_written::<T>)
            .add_observer(kept_taken::<T>);
    }
}

/// Records a `T` put on a held node, or put on it again.
fn kept_written<T: HeldOn>(insert: On<Insert<T>>, mut kept: Query<&mut Kept<T>>) {
    if let Ok(mut kept) = kept.get_mut(insert.entity) {
        kept.without = true;
    }
}

/// Records a `T` taken off a held node, and holds the node anew at the
/// next command flush.
fn kept_taken<T: HeldOn>(
    remove: On<Remove<T>>,
    mut kept: Query<&mut Kept<T>>,
    mut commands: Commands,
) {
    let entity = remove.entity;
    if let Ok(mut kept) = kept.get_mut(entity) {
        kept.without = false;
        commands.queue(move |world: &mut World| keep_anew::<T>(world, entity));
    }
}

/// Puts `T` back on `entity`, still held, from which someone took it,
/// with its record lifted off meanwhile so that the insert isn't taken
/// for a write. Gone, let go of, or given `T` again since, it is left
/// as it is.
fn keep_anew<T: HeldOn>(world: &mut World, entity: Entity) {
    let Ok(mut node) = world.get_entity_mut(entity) else {
        return;
    };
    if node.contains::<T>() {
        return;
    }
    if let Some(kept) = node.take::<Kept<T>>() {
        node.insert(T::default());
        node.insert(kept);
    }
}

/// A node's keys, held off it: its [`TabIndex`], so that Tab passes it by
/// and nothing focuses it, and its [`AutoDirectionalNavigation`], so that
/// the arrows pass it by. One holder's record of them.
#[derive(Debug)]
pub(crate) struct Keys {
    tab_index: Off<TabIndex>,
    directional: Off<AutoDirectionalNavigation>,
}

impl Keys {
    /// Takes `node`'s keys off it, recording them: called from
    /// [`Holding::seize`].
    pub(crate) fn seize(node: &mut EntityWorldMut) -> Self {
        Keys {
            tab_index: Off::seize(node),
            directional: Off::seize(node),
        }
    }

    /// Puts back on `node` the keys it would have if it weren't held:
    /// called from [`Holding::put_back`].
    ///
    /// A tab of Bevy's [`TabList`](bevy::ui_widgets::TabList) given its
    /// index back has its list work out its roving index and selection
    /// again. The list does that only when something it watches changes,
    /// and a tab index put back is not one of them; until then it leaves
    /// the tabs as it last saw them, which was without this one.
    pub(crate) fn put_back(self, node: &mut EntityWorldMut) {
        let had = node.contains::<TabIndex>();
        self.tab_index.put_back(node);
        self.directional.put_back(node);
        if !had
            && node.contains::<TabIndex>()
            && node.contains::<Tab>()
            && let Some(list) = node.get::<ChildOf>().map(ChildOf::parent)
        {
            node.world_scope(|world| {
                if let Some(mut selected) = world.get_mut::<SelectedTab>(list) {
                    selected.set_changed();
                }
            });
        }
    }
}

/// A holder of nodes' [`Keys`]: its component on each node it holds.
pub(crate) trait HoldsKeys: Component<Mutability = Mutable> {
    /// Its record of the node's keys.
    fn keys(&mut self) -> &mut Keys;
}

/// Has `H` hold the keys off the nodes it holds: a key put on one is
/// recorded and taken off again ([`hold_off`]), for each of the keys.
pub(crate) fn keys_off<H: HoldsKeys>(app: &mut App) {
    app.add_observer(hold_off::<H, TabIndex>)
        .add_observer(hold_off::<H, AutoDirectionalNavigation>);
}

/// Records each write by anyone else to a `T` on a node its holder
/// holds, and holds the node back again. Visits only the nodes whose `T`
/// was written or taken away since it last ran, so that a frame no one
/// writes to costs nothing here.
pub(crate) fn hold_back<T: HeldAt>(
    mut written: Query<(&mut T::By, &mut T), Changed<T>>,
    mut removed: RemovedComponents<T>,
    mut bare: Query<&mut T::By, Without<T>>,
    mut commands: Commands,
) {
    for (mut held, mut found) in &mut written {
        let record = T::record(&mut held);
        if record.ours.take() == Some(found.last_changed()) {
            continue;
        }
        record.without = Some(found.clone());
        // Written here, it is older than this system's next run.
        found.set_if_neq(T::HELD);
    }
    for entity in removed.read() {
        if let Ok(mut held) = bare.get_mut(entity) {
            let record = T::record(&mut held);
            record.without = None;
            record.ours = None;
            commands.queue(move |world: &mut World| hold_anew::<T>(world, entity));
        }
    }
}

/// Puts the held component back on `entity`, still held, from which
/// someone took it away, and marks the write as the holder's own. Queued
/// by [`hold_back`] for a node with a holder and no `T`, and run at the
/// sync point straight after it, before anything else could change
/// either.
fn hold_anew<T: HeldAt>(world: &mut World, entity: Entity) {
    let Ok(mut node) = world.get_entity_mut(entity) else {
        return;
    };
    node.insert(T::HELD);
    let tick = node.get_ref::<T>().map(|found| found.last_changed());
    if let Some(mut held) = node.get_mut::<T::By>() {
        T::record(&mut held).ours = tick;
    }
    world.increment_change_tick();
}

/// Records a `T` put on a node an `H` holds, which holds it off, and
/// takes it off again, at once: a command of the observer's runs before
/// anything else does.
fn hold_off<H: HoldsKeys, T: HeldOff>(
    insert: On<Insert<T>>,
    mut nodes: Query<(&mut H, &T)>,
    mut commands: Commands,
) {
    if let Ok((mut held, found)) = nodes.get_mut(insert.entity) {
        T::record(held.keys()).without = Some(found.clone());
        commands.entity(insert.entity).try_remove::<T>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three holders of the keys, each knowing nothing of the others.
    macro_rules! holder {
        ($name:ident) => {
            #[derive(Component, Debug)]
            struct $name(Keys);

            impl Holding for $name {
                fn seize(node: &mut EntityWorldMut) -> Self {
                    $name(Keys::seize(node))
                }

                fn put_back(self, node: &mut EntityWorldMut) {
                    self.0.put_back(node);
                }
            }

            impl HoldsKeys for $name {
                fn keys(&mut self) -> &mut Keys {
                    &mut self.0
                }
            }
        };
    }
    holder!(A);
    holder!(B);
    holder!(C);

    fn app() -> App {
        let mut app = App::new();
        keys_off::<A>(&mut app);
        keys_off::<B>(&mut app);
        keys_off::<C>(&mut app);
        app
    }

    fn holding(app: &mut App, node: Entity, which: usize, on: bool) {
        let mut node = app.world_mut().entity_mut(node);
        match (which, on) {
            (0, true) => hold::<A>(&mut node),
            (1, true) => hold::<B>(&mut node),
            (2, true) => hold::<C>(&mut node),
            (0, false) => let_go::<A>(&mut node),
            (1, false) => let_go::<B>(&mut node),
            (_, false) => let_go::<C>(&mut node),
            _ => unreachable!(),
        }
        app.world_mut().flush();
    }

    fn keys(app: &App, node: Entity) -> (Option<TabIndex>, bool) {
        let node = app.world().entity(node);
        (
            node.get::<TabIndex>().copied(),
            node.contains::<AutoDirectionalNavigation>(),
        )
    }

    /// Every order of three.
    const ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];

    /// Three holders hold the keys off a node in any order, the game's
    /// write while all hold it is recorded, and the node has that write,
    /// and its arrows, back only once all three have let go, in any
    /// order; a node beside it, held by the first to let go alone, has
    /// its own back as that one lets go.
    ///
    /// Wrong answers: one holder's put-back reinstating what another
    /// still holds, and a holder that puts back what it found, not the
    /// latest write. Ruled out by: the keys after each let go, and the
    /// 7 the game wrote, not the 2 the node had.
    #[test]
    fn holders_of_the_keys_compose_in_any_order() {
        for seize in ORDERS {
            for release in ORDERS {
                let mut app = app();
                let world = app.world_mut();
                let node = world
                    .spawn((TabIndex(2), AutoDirectionalNavigation::default()))
                    .id();
                let beside = world
                    .spawn((TabIndex(4), AutoDirectionalNavigation::default()))
                    .id();
                for which in seize {
                    holding(&mut app, node, which, true);
                }
                holding(&mut app, beside, release[0], true);
                assert_eq!(keys(&app, node), (None, false));
                app.world_mut().entity_mut(node).insert(TabIndex(7));
                app.world_mut().flush();
                assert_eq!(keys(&app, node), (None, false), "the write held off");
                for (n, which) in release.into_iter().enumerate() {
                    holding(&mut app, node, which, false);
                    holding(&mut app, beside, which, false);
                    let expected = if n == 2 {
                        (Some(TabIndex(7)), true)
                    } else {
                        (None, false)
                    };
                    assert_eq!(keys(&app, node), expected, "{seize:?} {release:?} {n}");
                    assert_eq!(keys(&app, beside), (Some(TabIndex(4)), true), "beside");
                }
            }
        }
    }

    /// Three holders of a lock, each knowing nothing of the others.
    macro_rules! locker {
        ($name:ident) => {
            #[derive(Component, Debug)]
            struct $name;

            impl Holding for $name {
                fn seize(node: &mut EntityWorldMut) -> Self {
                    Kept::<InteractionDisabled>::seize(node);
                    $name
                }

                fn put_back(self, node: &mut EntityWorldMut) {
                    Kept::<InteractionDisabled>::put_back(node);
                }
            }
        };
    }
    locker!(L0);
    locker!(L1);
    locker!(L2);

    fn locking(app: &mut App, node: Entity, which: usize, on: bool) {
        let node = app.world_mut().entity_mut(node);
        match which {
            0 => super::holding::<L0>(on)(node),
            1 => super::holding::<L1>(on)(node),
            _ => super::holding::<L2>(on)(node),
        }
        app.world_mut().flush();
    }

    fn lock_app() -> App {
        let mut app = App::new();
        keep_on::<InteractionDisabled>(&mut app);
        keep_on::<InteractionDisabled>(&mut app);
        app
    }

    /// Three holders hold a lock on a node in any order, each write the
    /// game makes while they hold it is recorded, and the node has the
    /// latest back only once all three have let go, in any order; with one
    /// holder left, the node would be locked without it only by the
    /// game's lock.
    ///
    /// Wrong answers: the first to let go unlocking the node (ruled out by
    /// the lock after each let go but the last), a lock put back as the
    /// node had it as the first holder came (ruled out by the game's lock
    /// made while held: locked after), a holder's own insert taken for
    /// the game's lock, and the lock held anew after the game took it off
    /// taken for one (ruled out by the node unlocked after, the game's
    /// latest write its unlock).
    #[test]
    fn holders_of_a_lock_compose_in_any_order() {
        for seize in ORDERS {
            for release in ORDERS {
                for game in [false, true] {
                    let mut app = lock_app();
                    let node = app.world_mut().spawn_empty().id();
                    let beside = app.world_mut().spawn(InteractionDisabled).id();
                    for which in seize {
                        locking(&mut app, node, which, true);
                    }
                    locking(&mut app, beside, release[0], true);
                    let world = app.world_mut();
                    world.entity_mut(node).insert(InteractionDisabled);
                    world.flush();
                    world.entity_mut(node).remove::<InteractionDisabled>();
                    world.flush();
                    assert!(world.entity(node).contains::<InteractionDisabled>(), "held");
                    if game {
                        world.entity_mut(node).insert(InteractionDisabled);
                        world.flush();
                    }
                    for (n, which) in release.into_iter().enumerate() {
                        let kept = |app: &App| {
                            app.world()
                                .get::<Kept<InteractionDisabled>>(node)
                                .map(Kept::without_one)
                        };
                        if n == 2 {
                            assert_eq!(kept(&app), Some(game), "{seize:?} {release:?}");
                        } else {
                            assert_eq!(kept(&app), Some(true));
                        }
                        locking(&mut app, node, which, false);
                        locking(&mut app, beside, which, false);
                        let locked = app.world().entity(node).contains::<InteractionDisabled>();
                        assert_eq!(locked, n < 2 || game, "{seize:?} {release:?} {game} {n}");
                        assert!(
                            app.world().entity(beside).contains::<InteractionDisabled>(),
                            "beside: locked before it was held"
                        );
                    }
                    assert!(
                        !app.world()
                            .entity(node)
                            .contains::<Kept<InteractionDisabled>>()
                    );
                }
            }
        }
    }

    /// A key no holder found, put on while held, is the node's once let
    /// go; and a node held twice by one holder keeps its first record.
    ///
    /// Wrong answers: a holder that puts back only what it found (none),
    /// and one that records anew, as it holds a node again, what it holds
    /// off it. Ruled out by: the arrows, put on while held, found after.
    #[test]
    fn a_key_put_on_while_held_is_the_nodes_after() {
        let mut app = app();
        let node = app.world_mut().spawn(TabIndex(1)).id();
        holding(&mut app, node, 0, true);
        app.world_mut()
            .entity_mut(node)
            .insert(AutoDirectionalNavigation::default());
        app.world_mut().flush();
        holding(&mut app, node, 0, true);
        assert_eq!(keys(&app, node), (None, false));
        holding(&mut app, node, 0, false);
        assert_eq!(keys(&app, node), (Some(TabIndex(1)), true));
    }
}
