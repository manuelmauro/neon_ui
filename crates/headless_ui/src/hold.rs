//! Holding a component back on a node: something that wants a node to
//! have a component its own way for a while (a [`FadeOut`] over it, a
//! [`Carousel`] that hasn't committed the page it is on, a stepper's key
//! at its end), without taking the component from whoever else writes it.
//!
//! One rule for all: while any holder holds a node, the component is held
//! as the component's own policy says ([`Holdable::HELD`]): off the node,
//! on it (a marker), or at a value, which the policy reads from the
//! world as a holder takes the node over, and which the owner of what
//! it is read from moves every node held to as that changes
//! ([`Held::hold_at`]). A write by anyone else meanwhile is seen and recorded, and the node is
//! held back again; once the last holder lets go, the latest write
//! recorded is put back, or, with none, what the node had before.
//!
//! The held value belongs to the component, not to a holder, so every
//! holder of it on a node holds it alike, and they share one record of it
//! there ([`Held`]): what the node would have without any of them, and
//! the set of them. Any number of holders can hold one component on one
//! node, each knowing nothing of the others, and the record can say
//! whether the node would have it without one of them
//! ([`Held::has_without`]), which a look asks of a scroll's hold.
//!
//! A holder is a component on each node it holds ([`Holder`]), put on by
//! [`hold`] and taken off by [`let_go`]; taken off by anyone, or with the
//! node, it lets go as it goes ([`released`], its `on_remove` hook). What
//! it holds a node for is its own; what counts as under a node is the
//! kit's [`UiTree`](crate::popup::UiTree). A holder put on by others, a
//! public marker, holds as it is put on ([`seized`], its `on_add` hook).
//!
//! How holders share a record and take it on and off a node is the same
//! for whatever is held ([`Record`]); what the record keeps of the node,
//! and how others' writes are seen, is each kind's own. A whole component
//! has its record here, and its writes seen by observers and
//! [`hold_back`]. One field is held besides, the screen readers' hidden
//! flag of a node's `AccessibilityNode`, with a record and a way of seeing
//! writes of its own ([`HiddenFlag`](crate::a11y::HiddenFlag)): another
//! field would need its own too.
//!
//! [`FadeOut`]: crate::anim::FadeOut
//! [`Carousel`]: crate::headless::Carousel

use bevy::{
    ecs::{
        change_detection::Tick,
        component::{ComponentId, Mutable},
        lifecycle::HookContext,
        world::DeferredWorld,
    },
    input_focus::tab_navigation::TabIndex,
    prelude::*,
    ui::auto_directional_navigation::AutoDirectionalNavigation,
    ui_widgets::{SelectedTab, Tab},
};

/// How a node held has a component, and so how a write by anyone else to
/// it is seen.
pub(crate) enum HeldAs<T: Holdable> {
    /// Off the node. A write is the component's insert, seen as it is
    /// made, and taken off again at once: nothing reads it meanwhile. One
    /// taken away from a node that, held, has none can't be seen, so the
    /// one from before comes back.
    Off,
    /// On the node, a marker. A write is an insert, seen as it is made, or
    /// a removal, seen as it is made and put back at the next command
    /// flush. An insert that inserts nothing on a node that has the
    /// marker, as a held node does (`insert_if_new`, or a component that
    /// requires it), makes no `Insert` and is not seen.
    On(T),
    /// At a value, read from the world as the first holder takes a node
    /// over, and kept in the node's record: a constant, or what a
    /// resource says, which its owner moves every node held to as it
    /// changes ([`Held::hold_at`]), as the focus rings follow
    /// [`FocusRing`](crate::focus::FocusRing). A write is a change, seen
    /// by the component's change tick when it is next held back
    /// ([`hold_back`], [`Held::hold_back`]), or a removal, seen as it is
    /// made and put back at the next command flush. A write past change
    /// detection is not seen, as Bevy means it, nor is an insert that
    /// inserts nothing, as for a marker. Made by [`HeldAs::at`].
    At {
        /// What it is held at, read from the world.
        value: fn(&World) -> T,
        /// Whether two of it are the same. A write in place made as the
        /// kit puts it on lands at the kit's own tick, and is told from
        /// the kit's by its value ([`write_as_put_on`]).
        same: fn(&T, &T) -> bool,
    },
}

impl<T: Holdable + PartialEq> HeldAs<T> {
    /// Held at `value`, read from the world ([`HeldAs::At`]).
    pub(crate) const fn at(value: fn(&World) -> T) -> Self {
        HeldAs::At { value, same: T::eq }
    }
}

/// A component holders hold back from others' writes.
pub(crate) trait Holdable: Component<Mutability = Mutable> + Clone {
    /// How a node held has it.
    const HELD: HeldAs<Self>;

    /// Called once the last holder has put one back on `node`.
    fn put_back(_node: &mut EntityWorldMut) {}

    /// Called as the holders of it on `node` change: the first takes the
    /// node over, another joins them, one lets go, the last lets go. No
    /// `Insert` or `Remove` of it marks a holder joining or leaving a
    /// record already there, so a reader of [`Held::has_without`] hears of
    /// it here. Never called on a node despawned ([`Gone`]): its holders
    /// went with it.
    fn holders_changed(_node: &mut EntityWorldMut) {}
}

/// Where a node is in the tab order: out of it, and not to be focused at
/// all. [`TabIndex(-1)`](TabIndex) would leave it out of the order, but
/// Bevy's `AcquireFocus` still focuses a node with any tab index.
impl Holdable for TabIndex {
    const HELD: HeldAs<Self> = HeldAs::Off;

    /// A tab of Bevy's [`TabList`](bevy::ui_widgets::TabList) given its
    /// index back has its list work out its roving index and selection
    /// again. The list does that only when something it watches changes,
    /// and a tab index put back is not one of them; until then it leaves
    /// the tabs as it last saw them, which was without this one.
    fn put_back(node: &mut EntityWorldMut) {
        if node.contains::<Tab>()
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

/// Whether a node is on the arrows: off them. The marker has no value
/// that takes a node off them.
impl Holdable for AutoDirectionalNavigation {
    const HELD: HeldAs<Self> = HeldAs::Off;
}

/// A node's keys: its [`TabIndex`], so that Tab passes it by and nothing
/// focuses it, and its [`AutoDirectionalNavigation`], so that the arrows
/// pass it by. Held together, so that a holder can't hold one and forget
/// the other.
pub(crate) type Keys = (TabIndex, AutoDirectionalNavigation);

/// A holder: its component on each node it holds, put on by [`hold`] and
/// taken off by [`let_go`]. Its `on_remove` hook is [`released`], so that
/// it lets go however it goes: `#[component(on_remove =
/// hold::released::<Self>)]`. One put on by others, a public marker, has
/// [`seized`] for its `on_add` hook too, so that it holds as it is put on.
pub(crate) trait Holder: Component {
    /// The components it holds: one, or a tuple of them.
    type Holds: Holds;
}

/// What a holder holds: components, or a field of one.
pub(crate) trait Holds {
    /// Readies them to be held: see [`register`].
    fn register(app: &mut App);
    /// Has `holder` hold them on `node`: [`Gone`] if that left it
    /// despawned.
    fn seize(node: &mut EntityWorldMut, holder: ComponentId) -> Result<(), Gone>;
    /// Has `holder` let go of them on `node`: [`Gone`] if that left it
    /// despawned.
    fn release(node: &mut EntityWorldMut, holder: ComponentId) -> Result<(), Gone>;
}

impl<T: Holdable> Holds for T {
    fn register(app: &mut App) {
        if !first_registration::<T>(app) {
            return;
        }
        match T::HELD {
            HeldAs::Off | HeldAs::On(_) => {
                app.add_observer(written::<T>);
            }
            HeldAs::At { .. } => {}
        }
        match T::HELD {
            HeldAs::On(_) | HeldAs::At { .. } => {
                app.add_observer(taken::<T>);
            }
            HeldAs::Off => {}
        }
    }

    fn seize(node: &mut EntityWorldMut, holder: ComponentId) -> Result<(), Gone> {
        debug_assert!(
            registered::<T>(node.world()),
            "{} is held without its observers: `hold::register` its holder",
            core::any::type_name::<T>()
        );
        seize_record::<Held<T>>(node, holder)
    }

    fn release(node: &mut EntityWorldMut, holder: ComponentId) -> Result<(), Gone> {
        release_record::<Held<T>>(node, holder)
    }
}

/// A node's one record of one thing held there, shared by every holder
/// that holds it there: put on as the first holder takes the node over,
/// and taken off as the last lets go ([`seize_record`],
/// [`release_record`]). What it records of the node, how the node is
/// held and put back, and how others' writes meanwhile are seen are each
/// kind's own: [`Held`] for a whole component, and the hidden flag's
/// record for the one field held ([`HiddenFlag`](crate::a11y::HiddenFlag)).
pub(crate) trait Record: Component<Mutability = Mutable> + Sized {
    /// The holders that hold it.
    fn holders(&mut self) -> &mut Holders;

    /// The record of `node` for its first holder, alone in `holders`:
    /// what it would have without them. It only reads the node.
    fn record(node: &EntityWorldMut, holders: Holders) -> Self;

    /// Holds `node`, whose record is on it already, so that a write the
    /// kit's own sets off (a game's observer of it) is seen as any write
    /// while held is: [`Gone`] if that left the node despawned.
    fn hold(node: &mut EntityWorldMut) -> Result<(), Gone>;

    /// Puts back on `node`, which no holder holds any more, what it would
    /// have without them. The record is off the node already, so that
    /// what is put back isn't seen as a write: [`Gone`] if that left the
    /// node despawned.
    fn put_back(self, node: &mut EntityWorldMut) -> Result<(), Gone>;

    /// Called as the holders of it on `node` change: the first takes the
    /// node over, another joins them, one lets go, the last lets go.
    /// Never called on a node despawned ([`Gone`]).
    fn holders_changed(_node: &mut EntityWorldMut) {}
}

/// A node despawned in the middle of a hold or a let go. Each change the
/// kit makes to a node's components, its record's as much as what it
/// holds, can run others' code: observers of it, observers of any change
/// (with no component), and the commands they queue, or that were queued
/// before and are flushed by it. Any of them may despawn the node. The
/// kit stops there and leaves it alone, its record gone with it: nothing
/// is put back, and no holder is told of.
pub(crate) struct Gone;

/// That `node` is still there after the kit's last change to it
/// ([`Gone`]).
fn there(node: &EntityWorldMut) -> Result<(), Gone> {
    if node.is_despawned() {
        Err(Gone)
    } else {
        Ok(())
    }
}

/// Has `holder` hold what `R` records on `node`: joins the holders there,
/// or, the first, takes the node over: puts the record on, then holds it.
pub(crate) fn seize_record<R: Record>(
    node: &mut EntityWorldMut,
    holder: ComponentId,
) -> Result<(), Gone> {
    if let Some(mut record) = node.get_mut::<R>() {
        if record.holders().add(holder) {
            R::holders_changed(node);
        }
        return Ok(());
    }
    node.insert(R::record(node, Holders(vec![holder])));
    there(node)?;
    R::hold(node)?;
    R::holders_changed(node);
    Ok(())
}

/// Has `holder` let go of what `R` records on `node`: leaves the holders
/// there, and, the last, takes the record off and puts back what the
/// node would have without them.
pub(crate) fn release_record<R: Record>(
    node: &mut EntityWorldMut,
    holder: ComponentId,
) -> Result<(), Gone> {
    let Some(mut record) = node.get_mut::<R>() else {
        return Ok(());
    };
    match record.holders().remove(holder) {
        Remaining::NotAHolder => return Ok(()),
        Remaining::Others => {
            R::holders_changed(node);
            return Ok(());
        }
        Remaining::NoOne => {}
    }
    let record = node.take::<R>();
    there(node)?;
    if let Some(record) = record {
        record.put_back(node)?;
        R::holders_changed(node);
    }
    Ok(())
}

/// What a few holds hold, each in turn.
macro_rules! holds_all {
    ($($held:ident),+) => {
        impl<$($held: Holds),+> Holds for ($($held,)+) {
            fn register(app: &mut App) {
                $($held::register(app);)+
            }

            fn seize(node: &mut EntityWorldMut, holder: ComponentId) -> Result<(), Gone> {
                $($held::seize(node, holder)?;)+
                Ok(())
            }

            fn release(node: &mut EntityWorldMut, holder: ComponentId) -> Result<(), Gone> {
                $($held::release(node, holder)?;)+
                Ok(())
            }
        }
    };
}
holds_all!(A, B);
holds_all!(A, B, C);

/// That what sees others' writes to `T` is added: once, however many
/// holders hold it.
#[derive(Resource)]
struct Observed<T>(std::marker::PhantomData<fn() -> T>);

/// Marks what sees others' writes to `T` added to `app`, and says whether
/// this is the first time: if not, it is there already.
pub(crate) fn first_registration<T: 'static>(app: &mut App) -> bool {
    if registered::<T>(app.world()) {
        return false;
    }
    app.insert_resource(Observed::<T>(Default::default()));
    true
}

/// Whether what sees others' writes to `T` is added to `world`.
pub(crate) fn registered<T: 'static>(world: &World) -> bool {
    world.contains_resource::<Observed<T>>()
}

/// Readies `H` to hold nodes: adds what sees others' writes to each thing
/// it holds, once for each however many holders hold it. For a component,
/// the observers; one held at a value is held back by [`hold_back`]
/// besides, which its reader schedules before it reads it. The hidden
/// flag schedules its own, its one reader being Bevy's accessibility tree
/// ([`HiddenFlag`](crate::a11y::HiddenFlag)).
pub(crate) fn register<H: Holder>(app: &mut App) {
    H::Holds::register(app);
}

/// Has `holder` hold `node`, unless one of its kind holds it already,
/// which leaves it as it is: holds what it holds, then puts it on. A node
/// despawned, before (by what its caller did to it) or as it is held, is
/// left alone ([`Gone`]).
pub(crate) fn hold_with<H: Holder>(node: &mut EntityWorldMut, holder: H) {
    if there(node).is_err() || node.contains::<H>() {
        return;
    }
    let id = node.world_scope(World::register_component::<H>);
    if H::Holds::seize(node, id).is_ok() {
        node.insert(holder);
    }
}

/// Has `H` hold `node`, unless it holds it already.
pub(crate) fn hold<H: Holder + Default>(node: &mut EntityWorldMut) {
    hold_with(node, H::default());
}

/// Has `H` let go of `node`, if it holds it: takes the holder off, which
/// puts back what it held ([`released`]).
pub(crate) fn let_go<H: Holder>(node: &mut EntityWorldMut) {
    node.remove::<H>();
}

/// Has `H` hold a node if `on`, and let go of it if not: a command for
/// the node, which may be gone by the time it runs.
pub(crate) fn holding<H: Holder + Default>(on: bool) -> impl FnOnce(EntityWorldMut) {
    move |mut node| {
        if on {
            hold::<H>(&mut node);
        } else {
            let_go::<H>(&mut node);
        }
    }
}

/// A holder's `on_add` hook, for one put on by others (a public marker),
/// not by [`hold`]: it holds what it holds as it is put on, at the next
/// command flush (one the insert itself makes, from a command or from
/// the world), unless it has been taken off again by then. A node
/// despawned as it is held is left alone ([`Gone`]).
pub(crate) fn seized<H: Holder>(mut world: DeferredWorld, context: HookContext) {
    let HookContext {
        entity,
        component_id: holder,
        ..
    } = context;
    world.commands().queue(move |world: &mut World| {
        if let Ok(mut node) = world.get_entity_mut(entity)
            && node.contains::<H>()
        {
            let _gone = H::Holds::seize(&mut node, holder);
        }
    });
}

/// A holder's `on_remove` hook: it lets go of what it holds as it is
/// taken off, by [`let_go`] or by anyone, at the next command flush (one
/// the removal itself makes, from a command or from the world), so that
/// no holder is counted that has gone. A node despawned, before or as it
/// is let go of, is left alone ([`Gone`]).
pub(crate) fn released<H: Holder>(mut world: DeferredWorld, context: HookContext) {
    let HookContext {
        entity,
        component_id: holder,
        ..
    } = context;
    world.commands().queue(move |world: &mut World| {
        if let Ok(mut node) = world.get_entity_mut(entity) {
            let _gone = H::Holds::release(&mut node, holder);
        }
    });
}

/// A component held on a node: the node's one record of it, shared by
/// every holder that holds it there. Put on as the first holder takes the
/// node over, and taken off as the last lets go.
#[derive(Component, Debug)]
pub(crate) struct Held<T: Holdable> {
    /// What the node would have if no holder held it: the latest write by
    /// anyone else, or, with none, what it had before.
    without: Option<T>,
    /// What the node is held at, or on; none for a component held off.
    at: Option<T>,
    /// The tick of the kit's own last write to the component: made from
    /// a command, as it takes the node over or holds it anew, or by a
    /// system that holds it back ([`Held::hold_back`],
    /// [`Held::hold_at`]) or writes over it as the kit's own
    /// ([`Held::write_over`]). A write found at that tick is the kit's
    /// own.
    ours: Option<Tick>,
    /// The holders that hold it.
    holders: Holders,
}

impl<T: Holdable> Held<T> {
    /// Whether the node would have the component if `holder` let go of
    /// it: by another holder, or by what it would have without any.
    pub(crate) fn has_without(&self, holder: ComponentId) -> bool {
        self.without.is_some() || self.holders.any_but(holder)
    }

    /// Records a write by anyone else to `found`, the node's `T`, made
    /// since the system that gives it last ran, and holds the node back
    /// at what it is held at: the kit's own write.
    pub(crate) fn hold_back(&mut self, found: &mut Mut<T>)
    where
        T: PartialEq,
    {
        if self.see(found) {
            self.hold(found);
        }
    }

    /// Holds the node, whose `T` is `found`, at `at` from now on: for the
    /// owner of what the held value is read from, as that changes. A
    /// write by anyone else is recorded first.
    pub(crate) fn hold_at(&mut self, at: T, found: &mut Mut<T>)
    where
        T: PartialEq,
    {
        self.see(found);
        self.at = Some(at);
        self.hold(found);
    }

    /// Records a write by anyone else to `found` made since the system
    /// that gives it last ran, and says whether there was one.
    fn see(&mut self, found: &Mut<T>) -> bool {
        let written = found.is_changed() && self.ours != Some(found.last_changed());
        if written {
            self.without = Some(T::clone(found));
        }
        written
    }

    /// Writes what the node is held at over `found`, where it differs,
    /// and marks the write as the kit's own.
    fn hold(&mut self, found: &mut Mut<T>)
    where
        T: PartialEq,
    {
        if let Some(at) = &self.at
            && found.set_if_neq(at.clone())
        {
            self.ours = Some(found.last_changed());
        }
    }

    /// Has `write` write over what `node` is held at, as the kit's own
    /// write: for a system of the kit that writes the held component as
    /// it reads it, as a fade dims a ring's colour. `part` is the node's
    /// `T` in `node`. The node is held back first ([`Held::hold_back`]),
    /// so that a write by anyone else since the system last ran is
    /// recorded, not written over; and the system's own write after is
    /// marked as the kit's, so that no hold takes it for anyone else's.
    /// `write` is given the latest write recorded, if any, which was
    /// recorded as found and may hold the system's own earlier writes
    /// over the held value, so that it can see them through.
    pub(crate) fn write_over<N>(
        &mut self,
        node: &mut N,
        part: impl Fn(&mut N) -> Option<Mut<'_, T>>,
        write: impl FnOnce(&mut N, Option<&mut T>),
    ) where
        T: PartialEq,
    {
        if let Some(mut found) = part(node) {
            self.hold_back(&mut found);
        }
        write(node, self.without.as_mut());
        if let Some(found) = part(node) {
            self.ours = Some(found.last_changed());
        }
    }
}

impl<T: Holdable> Record for Held<T> {
    fn holders(&mut self) -> &mut Holders {
        &mut self.holders
    }

    fn record(node: &EntityWorldMut, holders: Holders) -> Self {
        Held {
            without: node.get::<T>().cloned(),
            at: held_value::<T>(node.world()),
            ours: None,
            holders,
        }
    }

    fn hold(node: &mut EntityWorldMut) -> Result<(), Gone> {
        hold_node::<T>(node)
    }

    /// A component held at a value that was changed since the kit's last
    /// write is somebody else's latest write, made after the last look at
    /// the node (by [`hold_back`] in a frame its holder lets go, before
    /// the let go is applied at a command flush): it stays.
    fn put_back(self, node: &mut EntityWorldMut) -> Result<(), Gone> {
        if let HeldAs::At { .. } = T::HELD
            && node
                .get_ref::<T>()
                .is_some_and(|found| self.ours != Some(found.last_changed()))
        {
            T::put_back(node);
            return Ok(());
        }
        match self.without {
            Some(without) => {
                node.insert(without);
                there(node)?;
                T::put_back(node);
                Ok(())
            }
            None => {
                node.remove::<T>();
                there(node)
            }
        }
    }

    fn holders_changed(node: &mut EntityWorldMut) {
        T::holders_changed(node);
    }
}

/// What a holder letting go leaves of a record's holders.
enum Remaining {
    /// It held nothing there: they are as they were.
    NotAHolder,
    /// Others still hold it.
    Others,
    /// It was the last: none holds it any more.
    NoOne,
}

/// The holders that hold one thing on one node, in its record: each one's
/// component id, once.
#[derive(Debug)]
pub(crate) struct Holders(Vec<ComponentId>);

impl Holders {
    /// Counts `holder` in, unless it is already, and says whether it was
    /// counted anew.
    fn add(&mut self, holder: ComponentId) -> bool {
        let new = !self.0.contains(&holder);
        if new {
            self.0.push(holder);
        }
        new
    }

    /// Counts `holder` out, and says what that leaves.
    fn remove(&mut self, holder: ComponentId) -> Remaining {
        let before = self.0.len();
        self.0.retain(|&h| h != holder);
        if self.0.len() == before {
            Remaining::NotAHolder
        } else if self.0.is_empty() {
            Remaining::NoOne
        } else {
            Remaining::Others
        }
    }

    /// Whether any holder but `holder` holds it.
    fn any_but(&self, holder: ComponentId) -> bool {
        self.0.iter().any(|&h| h != holder)
    }
}

/// The value a node taken over is held at, or on, as `world` has it now;
/// none for one held off.
fn held_value<T: Holdable>(world: &World) -> Option<T> {
    match T::HELD {
        HeldAs::Off => None,
        HeldAs::On(held) => Some(held),
        HeldAs::At { value, .. } => Some(value(world)),
    }
}

/// Holds `node`, whose record of `T` is on it: takes `T` off, or writes
/// what it is held at, marked as the kit's own in the record by its
/// tick, which then moves the world's change tick on, so that a write
/// straight after it, before any system runs, isn't taken for the kit's.
///
/// A `T` put on runs others' code as it goes on, at the kit's own tick:
/// Bevy runs an observer at the tick the world is at, which the insert
/// was made at, and a hook is not a system. A write of theirs in place
/// can't be told from the kit's by its tick, so it is told by its value
/// ([`write_as_put_on`]).
fn hold_node<T: Holdable>(node: &mut EntityWorldMut) -> Result<(), Gone> {
    let tick = node.world().read_change_tick();
    let Some(mut record) = node.get_mut::<Held<T>>() else {
        return Ok(());
    };
    let Some(held) = record.at.clone() else {
        node.remove::<T>();
        return there(node);
    };
    record.ours = Some(tick);
    match node.get_mut::<T>() {
        Some(mut found) => *found = held,
        None => {
            node.insert(held.clone());
            there(node)?;
            write_as_put_on(node, held);
        }
    }
    node.world_scope(World::increment_change_tick);
    Ok(())
}

/// Records a write to the `T` just put on `node`, held at `held`, made as
/// it went on: what the node has, if not what it is held at, and if the
/// node is still held. Holds it back at once, as the kit's own write.
/// One that writes what it is held at can't be told from the kit's, as a
/// write past change detection can't.
fn write_as_put_on<T: Holdable>(node: &mut EntityWorldMut, held: T) {
    let HeldAs::At { same, .. } = T::HELD else {
        return;
    };
    let Some(found) = node.get::<T>().filter(|found| !same(found, &held)).cloned() else {
        return;
    };
    let tick = node.world().read_change_tick();
    let Some(mut record) = node.get_mut::<Held<T>>() else {
        return;
    };
    record.without = Some(found);
    record.ours = Some(tick);
    if let Some(mut found) = node.get_mut::<T>() {
        *found = held;
    }
}

/// Records a `T` put on a held node: one held off is taken off again at
/// once, by a command of the observer's, which runs before anything else
/// does. A marker the kit puts back is its own, not a write.
fn written<T: Holdable>(
    insert: On<Insert<T>>,
    mut nodes: Query<(&mut Held<T>, Ref<T>)>,
    mut commands: Commands,
) {
    let Ok((mut held, found)) = nodes.get_mut(insert.entity) else {
        return;
    };
    if held.ours == Some(found.last_changed()) {
        return;
    }
    held.without = Some(T::clone(&found));
    if let HeldAs::Off = T::HELD {
        commands.entity(insert.entity).try_remove::<T>();
    }
}

/// Records a `T` taken off a held node, and holds the node anew at the
/// next command flush.
fn taken<T: Holdable>(
    remove: On<Remove<T>>,
    mut held: Query<&mut Held<T>>,
    mut commands: Commands,
) {
    let entity = remove.entity;
    if let Ok(mut held) = held.get_mut(entity) {
        held.without = None;
        commands.queue(move |world: &mut World| hold_anew::<T>(world, entity));
    }
}

/// Puts the held `T` back on `entity`, still held, from which someone
/// took it, and marks the write as the kit's own. Gone, let go of, or
/// given `T` again since, it is left as it is.
fn hold_anew<T: Holdable>(world: &mut World, entity: Entity) {
    if let Ok(mut node) = world.get_entity_mut(entity)
        && !node.contains::<T>()
    {
        let _gone = hold_node::<T>(&mut node);
    }
}

/// Records each write by anyone else to a `T` held at a value, and holds
/// the node back again ([`Held::hold_back`]), before a reader of `T`
/// reads it. Writes only to the nodes whose `T` was written since it last
/// ran, so that a frame no one writes to costs nothing here but a look at
/// each held node's change tick, as Bevy's `Changed` does.
///
/// Its own writes are marked as the kit's, so that it can run in more
/// than one place in a frame, before each reader of `T`: one instance
/// doesn't take another's write for anyone else's.
pub(crate) fn hold_back<T: Holdable + PartialEq>(mut nodes: Query<(&mut Held<T>, &mut T)>) {
    for (mut record, mut found) in &mut nodes {
        // No one reads a record's change: only the component's is marked.
        record.bypass_change_detection().hold_back(&mut found);
    }
}

/// A holder for a test, of `$holds`, knowing nothing of any other.
#[cfg(test)]
macro_rules! test_holder {
    ($name:ident, $holds:ty) => {
        #[derive(Component, Debug, Default)]
        #[component(on_remove = $crate::hold::released::<Self>)]
        struct $name;

        impl $crate::hold::Holder for $name {
            type Holds = $holds;
        }
    };
}
#[cfg(test)]
pub(crate) use test_holder;

/// Every order of three, for a test of three holders.
#[cfg(test)]
pub(crate) const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ui::InteractionDisabled;

    // Holders, each knowing nothing of the others: three of the keys,
    // three of a lock, and two of a shade.
    use test_holder as holder;
    holder!(A, Keys);
    holder!(B, Keys);
    holder!(C, Keys);
    holder!(L0, InteractionDisabled);
    holder!(L1, InteractionDisabled);
    holder!(L2, InteractionDisabled);
    holder!(S0, Shade);
    holder!(S1, Shade);

    /// A component held at a value: 0.
    #[derive(Component, Clone, Copy, Debug, PartialEq)]
    struct Shade(u8);

    impl Holdable for Shade {
        const HELD: HeldAs<Self> = HeldAs::at(|_| Shade(0));

        /// Holds `Holdable::holders_changed` to its word: never called on
        /// a node gone.
        fn holders_changed(node: &mut EntityWorldMut) {
            assert!(!node.is_despawned(), "holders changed on a node gone");
        }
    }

    fn app() -> App {
        let mut app = App::new();
        register::<A>(&mut app);
        register::<B>(&mut app);
        register::<C>(&mut app);
        register::<L0>(&mut app);
        register::<L1>(&mut app);
        register::<L2>(&mut app);
        register::<S0>(&mut app);
        register::<S1>(&mut app);
        app.add_systems(Update, hold_back::<Shade>);
        app
    }

    /// Has holder `which` of the three in `holders` hold `node`, or let
    /// go of it.
    fn holding<H0, H1, H2>(app: &mut App, node: Entity, which: usize, on: bool)
    where
        H0: Holder + Default,
        H1: Holder + Default,
        H2: Holder + Default,
    {
        let node = app.world_mut().entity_mut(node);
        match which {
            0 => super::holding::<H0>(on)(node),
            1 => super::holding::<H1>(on)(node),
            _ => super::holding::<H2>(on)(node),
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

    /// Three holders hold the keys off a node in any order, the game's
    /// write while all hold it is recorded, and the node has that write,
    /// and its arrows, back only once all three have let go, in any
    /// order; a node beside it, held by the first to let go alone, has
    /// its own back as that one lets go.
    ///
    /// Wrong answers: one holder's let go putting back what another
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
                    holding::<A, B, C>(&mut app, node, which, true);
                }
                holding::<A, B, C>(&mut app, beside, release[0], true);
                assert_eq!(keys(&app, node), (None, false));
                app.world_mut().entity_mut(node).insert(TabIndex(7));
                app.world_mut().flush();
                assert_eq!(keys(&app, node), (None, false), "the write held off");
                for (n, which) in release.into_iter().enumerate() {
                    holding::<A, B, C>(&mut app, node, which, false);
                    holding::<A, B, C>(&mut app, beside, which, false);
                    let expected = if n == 2 {
                        (Some(TabIndex(7)), true)
                    } else {
                        (None, false)
                    };
                    assert_eq!(keys(&app, node), expected, "{seize:?} {release:?} {n}");
                    assert_eq!(keys(&app, beside), (Some(TabIndex(4)), true), "beside");
                }
                assert!(!app.world().entity(node).contains::<Held<TabIndex>>());
            }
        }
    }

    /// The component id of lock holder `which`.
    fn locker(app: &mut App, which: usize) -> ComponentId {
        let world = app.world_mut();
        match which {
            0 => world.register_component::<L0>(),
            1 => world.register_component::<L1>(),
            _ => world.register_component::<L2>(),
        }
    }

    /// Three holders hold a lock on a node in any order, each write the
    /// game makes while they hold it is recorded, and the node has the
    /// latest back only once all three have let go, in any order; with one
    /// holder left, the node would be locked without it only by the
    /// game's lock, and with more, by the others.
    ///
    /// Wrong answers: the first to let go unlocking the node (ruled out by
    /// the lock after each let go but the last), a lock put back as the
    /// node had it as the first holder came (ruled out by the game's lock
    /// made while held: locked after), the lock held anew after the game
    /// took it off taken for the game's (ruled out by the node unlocked
    /// after, the game's latest write its unlock), and a holder asking
    /// whether the node is locked without itself told of its own lock
    /// (ruled out by the last holder's answer: only the game's).
    #[test]
    fn holders_of_a_lock_compose_in_any_order() {
        for seize in ORDERS {
            for release in ORDERS {
                for game in [false, true] {
                    let mut app = app();
                    let node = app.world_mut().spawn_empty().id();
                    let beside = app.world_mut().spawn(InteractionDisabled).id();
                    for which in seize {
                        holding::<L0, L1, L2>(&mut app, node, which, true);
                    }
                    holding::<L0, L1, L2>(&mut app, beside, release[0], true);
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
                        let id = locker(&mut app, which);
                        let without = app
                            .world()
                            .get::<Held<InteractionDisabled>>(node)
                            .map(|held| held.has_without(id));
                        assert_eq!(without, Some(n < 2 || game), "{seize:?} {release:?} {n}");
                        holding::<L0, L1, L2>(&mut app, node, which, false);
                        holding::<L0, L1, L2>(&mut app, beside, which, false);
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
                            .contains::<Held<InteractionDisabled>>()
                    );
                }
            }
        }
    }

    fn shade(app: &App, node: Entity) -> Option<Shade> {
        app.world().get::<Shade>(node).copied()
    }

    /// Two holders hold a shade at its value, in either order: the game's
    /// writes meanwhile, in place or by taking it away, are held back as
    /// the frame runs, and the latest is the node's once both have let
    /// go, in either order.
    ///
    /// Wrong answers: one holder taking the other's held value for the
    /// game's write (ruled out by the 5 the game wrote, not the 0 held,
    /// back after), the first to let go putting back the game's write
    /// (ruled out by 0 after one let go), and a shade put back held
    /// anew taken for a write (ruled out by 5 after, written before the
    /// game took it away and gave it back).
    #[test]
    fn holders_of_a_value_compose_in_either_order() {
        for first in [0, 1] {
            for last in [0, 1] {
                let mut app = app();
                let node = app.world_mut().spawn(Shade(3)).id();
                holding::<S0, S1, S1>(&mut app, node, first, true);
                app.update();
                holding::<S0, S1, S1>(&mut app, node, 1 - first, true);
                app.update();
                assert_eq!(shade(&app, node), Some(Shade(0)), "held");
                app.world_mut().get_mut::<Shade>(node).unwrap().0 = 9;
                app.update();
                assert_eq!(shade(&app, node), Some(Shade(0)), "held back");
                app.world_mut().entity_mut(node).remove::<Shade>();
                app.update();
                assert_eq!(shade(&app, node), Some(Shade(0)), "held anew");
                app.world_mut().entity_mut(node).insert(Shade(5));
                app.update();
                holding::<S0, S1, S1>(&mut app, node, 1 - last, false);
                app.update();
                assert_eq!(shade(&app, node), Some(Shade(0)), "one still holds it");
                holding::<S0, S1, S1>(&mut app, node, last, false);
                assert_eq!(shade(&app, node), Some(Shade(5)), "{first} {last}");
            }
        }
    }

    /// A holder taken off by anyone, not by [`let_go`], lets go of what
    /// it holds, of every kind; the other holders hold on.
    ///
    /// Wrong answer: a holder let go of only by `let_go`. Ruled out by the
    /// keys, the lock and the shade the node has back as the last holder
    /// is taken off by hand, and not before.
    #[test]
    fn a_holder_taken_off_by_anyone_lets_go() {
        let mut app = app();
        let node = app.world_mut().spawn((TabIndex(1), Shade(2))).id();
        for which in [0, 1] {
            holding::<A, B, B>(&mut app, node, which, true);
            holding::<L0, L1, L1>(&mut app, node, which, true);
            holding::<S0, S1, S1>(&mut app, node, which, true);
        }
        app.world_mut().entity_mut(node).remove::<(A, L0, S0)>();
        app.world_mut().flush();
        let held = |app: &App| {
            let node = app.world().entity(node);
            (
                node.get::<TabIndex>().copied(),
                node.contains::<InteractionDisabled>(),
                node.get::<Shade>().copied(),
            )
        };
        assert_eq!(held(&app), (None, true, Some(Shade(0))), "one holds on");
        app.world_mut()
            .commands()
            .entity(node)
            .remove::<(B, L1, S1)>();
        app.world_mut().flush();
        assert_eq!(held(&app), (Some(TabIndex(1)), false, Some(Shade(2))));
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
        holding::<A, B, C>(&mut app, node, 0, true);
        app.world_mut()
            .entity_mut(node)
            .insert(AutoDirectionalNavigation::default());
        app.world_mut().flush();
        holding::<A, B, C>(&mut app, node, 0, true);
        assert_eq!(keys(&app, node), (None, false));
        holding::<A, B, C>(&mut app, node, 0, false);
        assert_eq!(keys(&app, node), (Some(TabIndex(1)), true));
    }

    /// Which kind of hold a test holds by: the keys, off; a lock, on; a
    /// shade, at a value.
    #[derive(Clone, Copy, Debug)]
    enum Kind {
        Off,
        On,
        At,
    }

    const KINDS: [Kind; 3] = [Kind::Off, Kind::On, Kind::At];

    /// Has the holder of `kind` hold `node`, or let go of it.
    fn holding_by(app: &mut App, kind: Kind, node: Entity, on: bool) {
        match kind {
            Kind::Off => holding::<A, B, C>(app, node, 0, on),
            Kind::On => holding::<L0, L1, L2>(app, node, 0, on),
            Kind::At => holding::<S0, S1, S1>(app, node, 0, on),
        }
    }

    /// What of `kind` a node has: its tab index, whether it is locked, or
    /// its shade.
    fn has(app: &App, kind: Kind, node: Entity) -> Option<u8> {
        let node = app.world().entity(node);
        match kind {
            Kind::Off => node.get::<TabIndex>().map(|t| t.0 as u8),
            Kind::On => node.contains::<InteractionDisabled>().then_some(1),
            Kind::At => node.get::<Shade>().map(|s| s.0),
        }
    }

    /// Spawns a node with what of `kind` it has, as [`has`] reads it.
    fn spawn_with(app: &mut App, kind: Kind, has: Option<u8>) -> Entity {
        let mut node = app.world_mut().spawn_empty();
        if let Some(n) = has {
            match kind {
                Kind::Off => {
                    node.insert((TabIndex(n.into()), AutoDirectionalNavigation::default()))
                }
                Kind::On => node.insert(InteractionDisabled),
                Kind::At => node.insert(Shade(n)),
            };
        }
        node.id()
    }

    /// Has a game's observer of what the kit writes as it holds or puts
    /// back on `node`, by `kind`, despawn it: the keys taken off or put
    /// back, the lock or the shade put on.
    fn despawn_as_written(app: &mut App, kind: Kind, node: Entity) {
        fn despawn(entity: Entity, node: Entity, commands: &mut Commands) {
            if entity == node {
                commands.entity(node).try_despawn();
            }
        }
        let world = app.world_mut();
        match kind {
            Kind::Off => {
                world.add_observer(move |e: On<Remove<TabIndex>>, mut c: Commands| {
                    despawn(e.entity, node, &mut c);
                });
                world.add_observer(move |e: On<Insert<TabIndex>>, mut c: Commands| {
                    despawn(e.entity, node, &mut c);
                });
            }
            Kind::On => {
                world.add_observer(move |e: On<Insert<InteractionDisabled>>, mut c: Commands| {
                    despawn(e.entity, node, &mut c);
                });
            }
            Kind::At => {
                world.add_observer(move |e: On<Insert<Shade>>, mut c: Commands| {
                    despawn(e.entity, node, &mut c);
                });
            }
        }
        world.flush();
    }

    /// A node a game's observer despawns as the first holder writes what
    /// it holds there, of each kind (the keys taken off, a lock put on, a
    /// shade put on), is left gone; one beside it, held alike, is held,
    /// and has what it had back once let go.
    ///
    /// Wrong answer: a hold that carries on after its write as if the
    /// node were there, putting on its record, telling of its holders and
    /// putting on its holder, which panics. Ruled out by: the node gone,
    /// and the one beside held, then as it was.
    #[test]
    fn a_node_despawned_as_it_is_taken_over_is_left_gone() {
        for kind in KINDS {
            let mut app = app();
            let (had, held) = match kind {
                Kind::Off => (Some(3), None),
                Kind::On => (None, Some(1)),
                Kind::At => (None, Some(0)),
            };
            let node = spawn_with(&mut app, kind, had);
            let beside = spawn_with(&mut app, kind, had);
            despawn_as_written(&mut app, kind, node);
            holding_by(&mut app, kind, node, true);
            holding_by(&mut app, kind, beside, true);
            assert!(app.world().get_entity(node).is_err(), "{kind:?}: gone");
            assert_eq!(has(&app, kind, beside), held, "{kind:?}: beside held");
            holding_by(&mut app, kind, beside, false);
            assert_eq!(has(&app, kind, beside), had, "{kind:?}: beside let go");
        }
    }

    /// A node a game's observer despawns as the last holder puts back
    /// what it had, of each kind (its keys, its lock, its shade), is left
    /// gone; one beside it, let go of alike, has what it had back.
    ///
    /// Wrong answer: a let go that carries on after it puts back as if
    /// the node were there: a key's own put back (a tab's list told) and
    /// the next key's, and its holders told of, which panic. Ruled out
    /// by: the node gone, and the one beside as it was.
    #[test]
    fn a_node_despawned_as_what_was_held_is_put_back_is_left_gone() {
        for kind in KINDS {
            let mut app = app();
            let node = spawn_with(&mut app, kind, Some(3));
            let beside = spawn_with(&mut app, kind, Some(3));
            holding_by(&mut app, kind, node, true);
            holding_by(&mut app, kind, beside, true);
            despawn_as_written(&mut app, kind, node);
            holding_by(&mut app, kind, node, false);
            holding_by(&mut app, kind, beside, false);
            assert!(app.world().get_entity(node).is_err(), "{kind:?}: gone");
            let had = match kind {
                Kind::On => Some(1),
                _ => Some(3),
            };
            assert_eq!(has(&app, kind, beside), had, "{kind:?}: beside let go");
        }
    }

    /// A game's write that the kit's own write sets off, as the first
    /// holder takes a node over, is seen as any write while held is: a
    /// key put back as the keys are taken off is taken off again, and is
    /// the node's after; a lock or a shade taken away as it is put on is
    /// held anew, and the node has none after.
    ///
    /// Wrong answer: a record put on only after the kit's write, so that
    /// a write it sets off finds the node not held. Ruled out by: no key,
    /// a lock and a shade while held, and the game's 5 after, not the 3
    /// the node had.
    #[test]
    fn a_write_the_kits_own_sets_off_is_seen() {
        #[derive(Resource)]
        struct Once;
        for kind in KINDS {
            let mut app = app();
            let had = match kind {
                Kind::Off => Some(3),
                _ => None,
            };
            let node = spawn_with(&mut app, kind, had);
            let world = app.world_mut();
            world.insert_resource(Once);
            // The game writes once, as the kit's own write is made.
            fn once(
                node: Entity,
                entity: Entity,
                once: &Option<Res<Once>>,
                c: &mut Commands,
            ) -> bool {
                let first = entity == node && once.is_some();
                if first {
                    c.remove_resource::<Once>();
                }
                first
            }
            match kind {
                Kind::Off => world.add_observer(
                    move |e: On<Remove<TabIndex>>, o: Option<Res<Once>>, mut c: Commands| {
                        if once(node, e.entity, &o, &mut c) {
                            c.entity(node).insert(TabIndex(5));
                        }
                    },
                ),
                Kind::On => world.add_observer(
                    move |e: On<Insert<InteractionDisabled>>,
                          o: Option<Res<Once>>,
                          mut c: Commands| {
                        if once(node, e.entity, &o, &mut c) {
                            c.entity(node).remove::<InteractionDisabled>();
                        }
                    },
                ),
                Kind::At => world.add_observer(
                    move |e: On<Insert<Shade>>, o: Option<Res<Once>>, mut c: Commands| {
                        if once(node, e.entity, &o, &mut c) {
                            c.entity(node).remove::<Shade>();
                        }
                    },
                ),
            };
            world.flush();
            holding_by(&mut app, kind, node, true);
            let (held, after) = match kind {
                Kind::Off => (None, Some(5)),
                Kind::On => (Some(1), None),
                Kind::At => (Some(0), None),
            };
            assert_eq!(has(&app, kind, node), held, "{kind:?}: held");
            holding_by(&mut app, kind, node, false);
            assert_eq!(has(&app, kind, node), after, "{kind:?}: let go");
        }
    }

    /// Has a game's observer of anything inserted or anything removed,
    /// whatever the component, despawn `node`: Bevy runs one with no
    /// component at every insert and every removal on every node.
    fn despawn_at_any_change(app: &mut App, node: Entity) {
        fn despawn(entity: Entity, node: Entity, commands: &mut Commands) {
            if entity == node {
                commands.entity(node).try_despawn();
            }
        }
        let world = app.world_mut();
        world.add_observer(move |e: On<Insert<()>>, mut c: Commands| {
            despawn(e.entity, node, &mut c);
        });
        world.add_observer(move |e: On<Remove<()>>, mut c: Commands| {
            despawn(e.entity, node, &mut c);
        });
        world.flush();
    }

    /// A node a game's observer of any insert or any removal despawns,
    /// as the first holder takes it over or the last lets go, of each
    /// kind, is left gone; one beside it, held alike, is held, then as
    /// it was.
    ///
    /// Wrong answer: a hold or a let go that takes putting its record on
    /// or taking it off for a change that runs no one's code, and goes on
    /// with the node, which panics. Ruled out by: the node beside, held,
    /// then as it was, with no panic.
    #[test]
    fn a_node_despawned_as_its_record_goes_on_or_off_is_left_gone() {
        for kind in KINDS {
            for at_let_go in [false, true] {
                let mut app = app();
                let node = spawn_with(&mut app, kind, Some(3));
                let beside = spawn_with(&mut app, kind, Some(3));
                if at_let_go {
                    holding_by(&mut app, kind, node, true);
                }
                holding_by(&mut app, kind, beside, true);
                despawn_at_any_change(&mut app, node);
                holding_by(&mut app, kind, node, !at_let_go);
                let held = match kind {
                    Kind::Off => None,
                    Kind::On => Some(1),
                    Kind::At => Some(0),
                };
                assert_eq!(
                    has(&app, kind, beside),
                    held,
                    "{kind:?} {at_let_go}: beside held"
                );
                holding_by(&mut app, kind, beside, false);
                let had = match kind {
                    Kind::On => Some(1),
                    _ => Some(3),
                };
                assert_eq!(
                    has(&app, kind, beside),
                    had,
                    "{kind:?} {at_let_go}: beside let go"
                );
            }
        }
    }

    /// How a game writes a shade as the kit puts one on: from its observer
    /// of the insert, or from a hook of it, by a command or in place.
    #[derive(Clone, Copy, Debug)]
    enum Way {
        ObserverCommand,
        ObserverInPlace,
        HookCommand,
        HookInPlace,
    }

    /// A game's write to a shade, made once, as the kit puts one on a
    /// node that had none, is seen as any write while held is: held back,
    /// and the node's once let go. So is a lock put on again as the kit
    /// puts one on, which the node keeps after.
    ///
    /// Wrong answer: a write at the kit's own tick taken for the kit's,
    /// so that it is not held back, and the node has none after, as it
    /// had before. A write in place, by the game's observer or a hook,
    /// lands at the kit's tick: Bevy gives an observer run the tick the
    /// kit wrote at. Ruled out by: 0 while held and the game's 7 after,
    /// whichever way it was written; a write by a command, which lands
    /// later, is the pair it is told from.
    #[test]
    fn a_write_made_as_the_kit_puts_a_value_on_is_the_games() {
        #[derive(Resource)]
        struct Once;
        fn first(world: &mut DeferredWorld) -> bool {
            let first = world.contains_resource::<Once>();
            if first {
                world.commands().remove_resource::<Once>();
            }
            first
        }
        fn by_command(mut world: DeferredWorld, context: HookContext) {
            if first(&mut world) {
                world.commands().entity(context.entity).insert(Shade(7));
            }
        }
        fn in_place(mut world: DeferredWorld, context: HookContext) {
            if first(&mut world)
                && let Some(mut shade) = world.get_mut::<Shade>(context.entity)
            {
                shade.0 = 7;
            }
        }
        for way in [
            Way::ObserverCommand,
            Way::ObserverInPlace,
            Way::HookCommand,
            Way::HookInPlace,
        ] {
            let mut app = app();
            let world = app.world_mut();
            match way {
                Way::ObserverCommand => {
                    world.add_observer(
                        |e: On<Insert<Shade>>, o: Option<Res<Once>>, mut c: Commands| {
                            if o.is_some() {
                                c.remove_resource::<Once>();
                                c.entity(e.entity).insert(Shade(7));
                            }
                        },
                    );
                }
                Way::ObserverInPlace => {
                    world.add_observer(
                        |e: On<Insert<Shade>>,
                         o: Option<Res<Once>>,
                         mut c: Commands,
                         mut shades: Query<&mut Shade>| {
                            if o.is_some() {
                                c.remove_resource::<Once>();
                                shades.get_mut(e.entity).unwrap().0 = 7;
                            }
                        },
                    );
                }
                Way::HookCommand => {
                    world
                        .register_component_hooks::<Shade>()
                        .on_insert(by_command);
                }
                Way::HookInPlace => {
                    world
                        .register_component_hooks::<Shade>()
                        .on_insert(in_place);
                }
            }
            let node = world.spawn_empty().id();
            world.insert_resource(Once);
            world.flush();
            holding_by(&mut app, Kind::At, node, true);
            app.update();
            assert_eq!(has(&app, Kind::At, node), Some(0), "{way:?}: held back");
            holding_by(&mut app, Kind::At, node, false);
            assert_eq!(
                has(&app, Kind::At, node),
                Some(7),
                "{way:?}: the game's after"
            );
        }
        let mut app = app();
        let world = app.world_mut();
        world.add_observer(
            |e: On<Insert<InteractionDisabled>>, o: Option<Res<Once>>, mut c: Commands| {
                if o.is_some() {
                    c.remove_resource::<Once>();
                    c.entity(e.entity).insert(InteractionDisabled);
                }
            },
        );
        let node = world.spawn_empty().id();
        world.insert_resource(Once);
        world.flush();
        holding_by(&mut app, Kind::On, node, true);
        holding_by(&mut app, Kind::On, node, false);
        assert_eq!(has(&app, Kind::On, node), Some(1), "the game's lock after");
    }
}
