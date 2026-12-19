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
//! A holder is a component on each node it holds, declared by
//! [`holder!`] ([`Holder`]), put on by [`hold`] and taken off by
//! [`let_go`], or by anyone, with the node or without. Its records come
//! with it, required, and it counts itself in them as it lands and out as
//! it leaves, by its own hooks ([`seized`], [`released`]), which Bevy runs
//! before any observer of its insert and after every observer of its
//! removal: so wherever an observer or a command of a game's or the kit's
//! runs, a record counts exactly the holders on the node, and code that
//! follows what is held (the cursor follows the lock) can go by either.
//! The node is recorded once, as it is held, at the command flush after
//! its first holder lands. A node copied by Bevy's entity cloning is
//! copied as the game set it, as the clone was told to, and held as the
//! holders' rules have the copy ([`Record`], [`holder!`]). What a holder
//! holds a node for is its own;
//! what counts as under a node is the kit's
//! [`UiTree`](crate::popup::UiTree).
//!
//! How holders share a record and take it on and off a node is the same
//! for whatever is held ([`Record`]); what the record keeps of the node,
//! and how others' writes are seen, is each kind's own ([`Kind`]). A whole component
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
        component::{ComponentId, Mutable, RequiredComponentsRegistrator},
        entity::{ComponentCloneCtx, EntityHashMap, EntityHashSet, SourceComponent},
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

    /// Called as the holders of it on `node` change, at the command flush
    /// after: the first takes the node over, another joins them, one lets
    /// go, the last lets go. No `Insert` or `Remove` of it marks a holder
    /// joining or leaving a record already there, so a reader of
    /// [`Held::has_without`] hears of it here. Never called on a node
    /// despawned ([`Gone`]): its holders went with it.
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
/// taken off by [`let_go`], or by anyone. Declared by [`holder!`], which
/// gives it all that makes it hold, in its component: its records,
/// required, so that they land on a node with it, and the hooks that
/// count it in them as it lands ([`seized`]) and out as it leaves
/// ([`released`]). Nothing is left to register before it is put on:
/// [`watch`] adds only what sees others' writes.
pub(crate) trait Holder: Component {
    /// What it holds: one thing, or a tuple of them.
    type Holds: Holds;
}

/// Declares `$holder`, a type with no `Component` of its own, a holder of
/// `$holds` ([`Holder`]): its component, mutable unless `immutable`, with
/// the records of what it holds required, its counting hooks, and how a
/// copy of a node it holds has it, by who puts it on, and nothing else.
/// The one way to make a holder, so that none can forget a record or a
/// hook, or have a hook of its own that would stand in for one.
///
/// A node copied with Bevy's entity cloning is the node as the game set
/// it ([`Record`]), and so are its holders:
///
/// - `kit`: one the kit puts on by a rule of its own, which holds a node
///   while something about it in the kit is so (a page off the keys, a
///   fade over it, the focus on it), is the rule's, and not copied. To
///   the kit's rules a copy is a node spawned as the game set it, which
///   each holds where it finds it so, at its next run, as it would hold a
///   node spawned there. Copied, it would hold the copy where no rule
///   gave it, and most rules would let go of it at their next run, but
///   not all: no rule would let go of a copy of a page off the keys put
///   nowhere.
/// - `game`: one the game puts on is the game's, and copied as any of its
///   components, so that it holds the copy as it holds the node.
macro_rules! holder {
    ($holder:ident, $holds:ty, kit) => {
        $crate::hold::holder!(@impl $holder, $holds, Mutable, Ignore);
    };
    ($holder:ident, $holds:ty, kit, immutable) => {
        $crate::hold::holder!(@impl $holder, $holds, Immutable, Ignore);
    };
    ($holder:ident, $holds:ty, game) => {
        $crate::hold::holder!(@impl $holder, $holds, Mutable, clone::<Self>());
    };
    ($holder:ident, $holds:ty, game, immutable) => {
        $crate::hold::holder!(@impl $holder, $holds, Immutable, clone::<Self>());
    };
    (@impl $holder:ident, $holds:ty, $mutability:ident, $($clone:tt)+) => {
        impl ::bevy::ecs::component::Component for $holder {
            const STORAGE_TYPE: ::bevy::ecs::component::StorageType =
                ::bevy::ecs::component::StorageType::Table;
            type Mutability = ::bevy::ecs::component::$mutability;

            fn register_required_components(
                _holder: ::bevy::ecs::component::ComponentId,
                required: &mut ::bevy::ecs::component::RequiredComponentsRegistrator,
            ) {
                <$holds as $crate::hold::Holds>::require(required);
            }

            fn on_add() -> Option<::bevy::ecs::lifecycle::ComponentHook> {
                Some($crate::hold::seized::<Self>)
            }

            fn on_remove() -> Option<::bevy::ecs::lifecycle::ComponentHook> {
                Some($crate::hold::released::<Self>)
            }

            fn clone_behavior() -> ::bevy::ecs::component::ComponentCloneBehavior {
                ::bevy::ecs::component::ComponentCloneBehavior::$($clone)+
            }
        }

        impl $crate::hold::Holder for $holder {
            type Holds = $holds;
        }
    };
}
pub(crate) use holder;

/// What a holder holds: one thing ([`Thing`]), or a tuple of them.
pub(crate) trait Holds {
    /// Requires the record of each, of a holder's component.
    fn require(required: &mut RequiredComponentsRegistrator);
    /// Adds what sees others' writes to each, once for each however many
    /// holders hold it ([`watch`]).
    fn watch(app: &mut App);
    /// Counts `holder`, an `H`, in on `entity`, which it has just landed
    /// on, in each record: from its `on_add` hook ([`seized`]).
    fn count<H: Holder>(world: &mut DeferredWorld, entity: Entity, holder: ComponentId);
    /// Counts `holder` out on `entity`, which it is just leaving, in each
    /// record: from its `on_remove` hook ([`released`]).
    fn uncount(world: &mut DeferredWorld, entity: Entity, holder: ComponentId);
}

/// One thing held on a node: a whole component ([`Holdable`]), or a field
/// of one ([`HiddenFlag`](crate::a11y::HiddenFlag)), and the kind of
/// record a node has of it.
pub(crate) trait Thing {
    /// What a node's record of it keeps, and how it holds and puts back.
    type Kind: Kind;
}

impl<T: Holdable> Thing for T {
    type Kind = Whole<T>;
}

impl<T: Thing> Holds for T {
    fn require(required: &mut RequiredComponentsRegistrator) {
        required.register_required::<Record<T::Kind>>(Record::default);
    }

    fn watch(app: &mut App) {
        if !app.world().contains_resource::<Orphans<T::Kind>>() {
            app.init_resource::<Orphans<T::Kind>>()
                .init_resource::<Copies<T::Kind>>();
            T::Kind::watch(app);
        }
    }

    fn count<H: Holder>(world: &mut DeferredWorld, entity: Entity, holder: ComponentId) {
        count::<H, T::Kind>(world, entity, holder);
    }

    fn uncount(world: &mut DeferredWorld, entity: Entity, holder: ComponentId) {
        uncount::<T::Kind>(world, entity, holder);
    }
}

/// What a few holds hold, each in turn.
macro_rules! holds_all {
    ($($held:ident),+) => {
        impl<$($held: Holds),+> Holds for ($($held,)+) {
            fn require(required: &mut RequiredComponentsRegistrator) {
                $($held::require(required);)+
            }

            fn watch(app: &mut App) {
                $($held::watch(app);)+
            }

            fn count<H: Holder>(world: &mut DeferredWorld, entity: Entity, holder: ComponentId) {
                $($held::count::<H>(world, entity, holder);)+
            }

            fn uncount(world: &mut DeferredWorld, entity: Entity, holder: ComponentId) {
                $($held::uncount(world, entity, holder);)+
            }
        }
    };
}
holds_all!(A, B);
holds_all!(A, B, C);
holds_all!(A, B, C, D);

/// What a node's record of one thing held keeps of the node, how it holds
/// the node and puts back, and how others' writes meanwhile are seen:
/// each kind's own. How holders share the record, and take it on and off
/// a node, is [`Record`]'s, the same for every kind, and no kind can
/// reach it.
pub(crate) trait Kind: Clone + Send + Sync + 'static {
    /// Adds what sees others' writes to the thing held: once in an app,
    /// however many holders hold it ([`watch`]).
    fn watch(app: &mut App);

    /// What `node` in `world` would have without its holders, as it is
    /// about to be held: what it has. Until then the node is the game's,
    /// and a write to it is its own, not seen as one while held.
    fn record(world: &World, node: Entity) -> Self;

    /// Holds `node`, recorded, whose record is holding already, so that a
    /// write the kit's own sets off (a game's observer of it) is seen as
    /// any write while held is: [`Gone`] if that left the node despawned.
    /// Made once for each record, at the command flush after the first
    /// holder lands.
    fn hold(node: &mut EntityWorldMut) -> Result<(), Gone>;

    /// Puts back on `node`, which no holder holds any more, what it would
    /// have without them. The record is off the node already, so that
    /// what is put back isn't seen as a write: [`Gone`] if that left the
    /// node despawned.
    fn put_back(self, node: &mut EntityWorldMut) -> Result<(), Gone>;

    /// Holds `node` again, whose record is back on it after a while off it
    /// under its holders ([`settle`]), when nothing saw others' writes:
    /// what the node has now is seen as a write while held, as the kind's
    /// observers would have seen the last of them, and the node is held
    /// back. A record not holding has nothing to hold again. [`Gone`] if
    /// that left the node despawned.
    fn hold_again(node: &mut EntityWorldMut) -> Result<(), Gone>;

    /// Sees every write to `node`, held, that the kit hasn't seen yet, as
    /// its next look at the node would, and records it: as Bevy's entity
    /// cloning copies the node, so that what its record keeps is what the
    /// copy is, as the game set it ([`copy_from`]). Only what is told by
    /// a change tick or a value has any to see: an insert or a removal is
    /// seen as it is made.
    fn look(_node: &mut EntityWorldMut) {}

    /// Whether what a record of this kind keeps came with the copy that
    /// landed on `node` at the tick `landed`: whether the clone wrote it
    /// there, as it was told to ([`copy_now`]). What `copy` keeps, the
    /// copied node's, is the copy's if so, and a write made on the copy
    /// as it landed, by a game's observer of the clone, is recorded in
    /// it. It lands at the clone's own tick, and is told by its value
    /// (`HeldAs::At`'s `same`).
    fn came_with(copy: &mut Self, world: &World, node: Entity, landed: Tick) -> bool;

    /// Forgets in `kept`, what the record of `node` in `world` kept,
    /// what Bevy's entity cloning moved off the node with the record
    /// (`move_components`), which is the copy's now: the game's, which
    /// the node no longer has. What the clone left on the node is the
    /// node's still.
    fn moved(_kept: &mut Self, _world: &World, _node: Entity) {}

    /// Called as the holders of it on `node` change: the first takes the
    /// node over, another joins them, one lets go, the last lets go.
    /// Never called on a node despawned ([`Gone`]).
    fn holders_changed(_node: &mut EntityWorldMut) {}
}

/// A node's one record of one thing held there ([`Kind`]), shared by
/// every holder that holds it there: required by each, so that it lands
/// with the first ([`count`]), and taken off once the last has gone
/// ([`let_go_now`]).
///
/// Its holders are counted by the holders' own hooks alone: Bevy runs a
/// component's `on_add` hook before any observer of its insert, or any
/// command, and its `on_remove` hook after every observer of its removal.
/// Only the hooks of other components in the same insert or removal run
/// between the change and the count, and none of the kit's reads a
/// record. So wherever an observer or a command of a game's or the kit's
/// runs, the record counts exactly the holders on the node; but for the
/// `Remove` observers of a removal that takes the record off itself,
/// which find it aside, an empty record holding nothing, and none of the
/// kit's reads it there.
///
/// Taken off by anyone, it is settled by its own `on_discard` hook
/// ([`orphaned`]): a game's removal of a holder with what it requires
/// (`remove_with_requires`) takes it off under the holders it leaves, and
/// a move by Bevy's entity cloning under the holders the kit put on.
/// Until the command flush after, it is kept aside ([`Orphans`]), and
/// counts its holders still: one that lands takes it back. Then it is put back on under those still on the
/// node, which hold the node again ([`Kind::hold_again`]), or, with none,
/// what it says is put back ([`settle`]).
///
/// A node copied by Bevy's entity cloning (`clone_and_spawn`,
/// `EntityCloner`, and the rest) is copied as the game set it. The copy
/// of its record ([`copy_record`]) has no holders: the copy has those
/// the holders' rules give it ([`holder!`]). What it keeps is the
/// node's, read on the node as the clone copies it, every write seen
/// ([`copy_from`]). It lends nothing until the command flush the clone
/// makes, so no observer of the clone takes what the clone wrote for a
/// write while held ([`landed`]). Then ([`copy_now`]) what the copied
/// record kept is the copy's where the clone wrote what it keeps, as it
/// was told to, and the node's own record's, if it had one, or the
/// copy's as it is, where it didn't; and the copy is held by the holders
/// that came with it, and by the node's own, or with none has that put
/// back.
#[derive(Component, Debug)]
#[component(
    on_insert = landed::<K>,
    on_discard = orphaned::<K>,
    clone_behavior = Custom(copy_record::<K>),
)]
pub(crate) struct Record<K: Kind> {
    /// The holders that hold it: the count's own, which no kind reaches.
    holders: Holders,
    /// How far it has come, and what it keeps of the node once it holds
    /// it: the count's own, the kind's what it keeps.
    stage: Stage<K>,
}

/// How far a record has come on its node.
#[derive(Debug)]
enum Stage<K> {
    /// Landed with its first holder, or put back on under holders it never
    /// held for: the node is recorded and held at the command flush after
    /// ([`hold_now`]). Until then the node is the game's.
    Landed,
    /// A copy, written by Bevy's entity cloning, not yet landed: what it
    /// keeps of the copied node is aside ([`Copies`]) until it lands
    /// ([`landed`]).
    Copying,
    /// A copy, landed: the copy is held by it, or let go of, at the
    /// command flush the clone makes ([`copy_now`]).
    Copied(Copy<K>),
    /// Holding the node, keeping what the kind keeps of it.
    Holding(K),
}

/// A copy of a held node's record, landed on a node ([`Stage::Copied`]).
#[derive(Clone, Debug)]
struct Copy<K> {
    /// What the copied node's record kept, every write seen.
    of: K,
    /// What the record of the node it landed on kept, if one held it.
    own: Option<K>,
    /// The tick the clone wrote the copy at.
    landed: Tick,
}

impl<K: Kind> Copy<K> {
    /// What the record keeps of `node`, the copy, as the game set it:
    /// what the copied record kept, where the clone wrote what it keeps
    /// ([`Kind::came_with`]); or else what the node's own record kept, if
    /// one held it. None if neither: the copy is as the clone left it.
    fn kept(self, world: &World, node: Entity) -> Option<K> {
        let Copy {
            mut of,
            own,
            landed,
        } = self;
        if K::came_with(&mut of, world, node, landed) {
            Some(of)
        } else {
            own
        }
    }
}

/// Empty, as it lands with its first holder ([`Holds::require`]), or as
/// it is left on its node once it is kept aside ([`orphaned`]).
impl<K: Kind> Default for Record<K> {
    fn default() -> Self {
        Record {
            holders: Holders::default(),
            stage: Stage::Landed,
        }
    }
}

impl<K: Kind> Record<K> {
    /// What it keeps of the node, once it holds it: none before, while
    /// the node is still the game's, and its writes are not seen as writes
    /// while held.
    pub(crate) fn held(&self) -> Option<&K> {
        match &self.stage {
            Stage::Holding(kind) => Some(kind),
            Stage::Landed | Stage::Copying | Stage::Copied(_) => None,
        }
    }

    /// What it keeps of the node, to write, once it holds it
    /// ([`Record::held`]).
    pub(crate) fn held_mut(&mut self) -> Option<&mut K> {
        match &mut self.stage {
            Stage::Holding(kind) => Some(kind),
            Stage::Landed | Stage::Copying | Stage::Copied(_) => None,
        }
    }

    /// Whether it holds the node.
    fn holding(&self) -> bool {
        matches!(self.stage, Stage::Holding(_))
    }

    /// Whether it is a copy, not yet holding ([`copy_now`]).
    fn copy(&self) -> bool {
        matches!(self.stage, Stage::Copying | Stage::Copied(_))
    }

    /// What it keeps of `node`, its node in `world`, as the game set it:
    /// for a copy not yet holding, what it will keep ([`Copy::kept`]).
    /// None if it doesn't hold the node yet, or never will.
    fn kept(&self, world: &World, node: Entity) -> Option<K> {
        match &self.stage {
            Stage::Holding(kind) => Some(kind.clone()),
            Stage::Copied(copy) => copy.clone().kept(world, node),
            Stage::Landed | Stage::Copying => None,
        }
    }
}

/// How a record is copied with its node by Bevy's entity cloning: one
/// that holds the node, or is a copy itself not yet holding, is copied,
/// with no holders, and what it keeps is read on the node as the clone
/// copies it ([`copy_from`]). One that doesn't hold the node yet is not:
/// the node is the game's, and a holder copied with it brings a new one,
/// which records the copy as it is.
fn copy_record<K: Kind>(source: &SourceComponent, ctx: &mut ComponentCloneCtx) {
    let Some(record) = source.read::<Record<K>>() else {
        return;
    };
    if let Stage::Landed | Stage::Copying = record.stage {
        return;
    }
    ctx.write_target_component(Record::<K> {
        holders: Holders::default(),
        stage: Stage::Copying,
    });
    let (node, copy, moving) = (ctx.source(), ctx.target(), ctx.moving());
    ctx.queue_deferred(move |world: &mut World, _: &mut dyn EntityMapper| {
        copy_from::<K>(world, node, copy, moving);
    });
}

/// Reads what the record of `node`, being copied onto `copy`, keeps, as
/// the game set the node ([`Record::kept`]), and keeps it aside for the
/// copy ([`Copies`]). A node held is looked at first, so that a write
/// the kit hadn't seen there is seen ([`Kind::look`]): what the record
/// keeps is exact here, on the node, where the copy has only what the
/// clone wrote, at one tick. Bevy runs this after reading what it copies
/// and before it writes the copy, or takes anything off the node in a
/// move. A move takes the node's record off it after, so that it is
/// settled at the command flush after, once it is known what the move
/// took ([`take_orphan`]).
fn copy_from<K: Kind>(world: &mut World, node: Entity, copy: Entity, moving: bool) {
    let Ok(mut source) = world.get_entity_mut(node) else {
        return;
    };
    if source.get::<Record<K>>().is_some_and(Record::holding) {
        K::look(&mut source);
    }
    let world = source.into_world_mut();
    let kept = world
        .get::<Record<K>>(node)
        .and_then(|record| record.kept(world, node))
        .unwrap_or_else(|| K::record(world, node));
    world.resource_mut::<Copies<K>>().0.insert(copy, kept);
    if moving {
        world.resource_mut::<Copies<K>>().1.insert(node);
    }
}

/// What the records of `K` being copied keep, by the copy they are
/// copied onto, from when the clone reads them ([`copy_from`]) until the
/// copy lands ([`landed`]); and the nodes a record was moved off, until
/// it is taken back ([`take_orphan`]).
#[derive(Resource)]
struct Copies<K: Kind>(EntityHashMap<K>, EntityHashSet);

impl<K: Kind> Default for Copies<K> {
    fn default() -> Self {
        Copies(EntityHashMap::default(), EntityHashSet::default())
    }
}

/// Takes back the record of `K` kept aside for `entity` ([`Orphans`]),
/// if any. One that Bevy's entity cloning moved off the node
/// ([`copy_from`]) keeps only what the move left on it
/// ([`Kind::moved`]), and a copy not yet holding, moved on, holds the
/// node, if it is held, as it is.
fn take_orphan<K: Kind>(world: &mut DeferredWorld, entity: Entity) -> Option<Record<K>> {
    let mut orphan = world.resource_mut::<Orphans<K>>().0.remove(&entity)?;
    if world.resource_mut::<Copies<K>>().1.remove(&entity) {
        match &mut orphan.stage {
            Stage::Holding(kept) => K::moved(kept, world, entity),
            Stage::Copied(_) => orphan.stage = Stage::Landed,
            Stage::Landed | Stage::Copying => {}
        }
    }
    Some(orphan)
}

/// A record's `on_insert` hook: a copy landing on a node, made by Bevy's
/// entity cloning, takes what it keeps from aside ([`Copies`]), and has
/// the node held by it, or let go of, at the command flush the clone
/// makes ([`copy_now`]). Copied over a record of the node's own, kept
/// aside as it was written over ([`orphaned`]), it takes that record's
/// holders, which are still on the node, and what it kept. A holder's
/// hook, which runs before, counts itself in it already ([`count`]).
fn landed<K: Kind>(mut world: DeferredWorld, context: HookContext) {
    let entity = context.entity;
    let Some(landed) = world
        .entity(entity)
        .get_ref::<Record<K>>()
        .filter(|record| matches!(record.stage, Stage::Copying))
        .map(|record| record.last_changed())
    else {
        return;
    };
    let of = world
        .resource_mut::<Copies<K>>()
        .0
        .remove(&entity)
        .expect("a copy's record lands after what it keeps is read");
    let orphan = take_orphan::<K>(&mut world, entity);
    let own = orphan
        .as_ref()
        .and_then(|orphan| orphan.kept(&world, entity));
    let mut record = world
        .get_mut::<Record<K>>(entity)
        .expect("the record landing");
    if let Some(orphan) = orphan {
        record.holders.ids.extend(orphan.holders.ids);
    }
    record.stage = Stage::Copied(Copy { of, own, landed });
    world.commands().queue(move |world: &mut World| {
        let _gone = copy_now::<K>(world, entity);
    });
}

/// Holds `entity`, a copy landed on it, by its record, keeping what the
/// copy is as the game set it ([`Copy::kept`]), unless it is gone or held
/// already. Held by no holder, it is never held: what it keeps is put
/// back at once, and the record taken off; and with nothing kept (the
/// clone wrote nothing of it, on a node no record held), the copy is as
/// the clone left it.
fn copy_now<K: Kind>(world: &mut World, entity: Entity) -> Result<(), Gone> {
    let Ok(mut node) = world.get_entity_mut(entity) else {
        return Ok(());
    };
    let Some(mut record) = node.get_mut::<Record<K>>() else {
        return Ok(());
    };
    if !matches!(record.stage, Stage::Copied(_)) {
        return Ok(());
    }
    let Stage::Copied(copy) = std::mem::replace(&mut record.stage, Stage::Landed) else {
        return Ok(());
    };
    let held = !record.holders.ids.is_empty();
    let kept = copy.kept(node.world(), entity);
    if !held {
        // Nothing to hold for: an empty record, which nothing settles.
        node.remove::<Record<K>>();
        there(&node)?;
        return match kept {
            Some(kind) => kind.put_back(&mut node),
            None => Ok(()),
        };
    }
    match kept {
        Some(kind) => {
            if let Some(mut record) = node.get_mut::<Record<K>>() {
                record.stage = Stage::Holding(kind);
            }
            K::hold(&mut node)?;
        }
        None => hold_node_now::<K>(&mut node)?,
    }
    K::holders_changed(&mut node);
    Ok(())
}

/// The records of `K` taken off their nodes, each to be settled at the
/// command flush after ([`settle`]); and that what sees others' writes to
/// what a record of `K` keeps is added ([`watch`]), so that a holder of it
/// can hold.
#[derive(Resource)]
struct Orphans<K: Kind>(EntityHashMap<Record<K>>);

impl<K: Kind> Default for Orphans<K> {
    fn default() -> Self {
        Orphans(EntityHashMap::default())
    }
}

/// A record's `on_discard` hook: keeps it aside, as it was, to be settled
/// at the command flush after ([`settle`]), however it was taken off: by
/// its let go, by a game under its holders, or with the node; or written
/// over by a copy ([`landed`], which takes it back). Bevy runs it before
/// every holder's `on_remove` hook of the same removal, which count
/// themselves out of it there. One with no holders that keeps nothing
/// yet has nothing to settle, and no holder to count out of it.
fn orphaned<K: Kind>(mut world: DeferredWorld, context: HookContext) {
    let entity = context.entity;
    let Some(mut record) = world.get_mut::<Record<K>>(entity) else {
        return;
    };
    let record = std::mem::take(&mut *record);
    if record.holders.ids.is_empty() && matches!(record.stage, Stage::Landed) {
        return;
    }
    let Some(mut orphans) = world.get_resource_mut::<Orphans<K>>() else {
        return;
    };
    orphans.0.insert(entity, record);
    world.commands().queue(move |world: &mut World| {
        let _gone = settle::<K>(world, entity);
    });
}

/// Settles the record of `K` taken off `entity`, unless a holder took it
/// back since or the node is gone: put back on under the holders still on
/// the node, which hold it again (or hold it, if it never was), or, with
/// none, what it says is put back. The holders are told of either way. A
/// copy taken off before it held is put back on, and lands there
/// ([`copy_now`]).
fn settle<K: Kind>(world: &mut World, entity: Entity) -> Result<(), Gone> {
    let Some(record) = take_orphan::<K>(&mut world.into(), entity) else {
        return Ok(());
    };
    let Ok(mut node) = world.get_entity_mut(entity) else {
        return Ok(());
    };
    if let Stage::Copied(_) = record.stage {
        node.insert(record);
        there(&node)?;
        return copy_now::<K>(world, entity);
    }
    if record.holders.ids.is_empty() {
        if let Stage::Holding(kind) = record.stage {
            kind.put_back(&mut node)?;
        }
    } else {
        let holding = record.holding();
        node.insert(record);
        there(&node)?;
        if holding {
            K::hold_again(&mut node)?;
        } else {
            hold_node_now::<K>(&mut node)?;
        }
    }
    K::holders_changed(&mut node);
    Ok(())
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

/// Counts `holder`, an `H`, in the record of `K` on `entity`, as it lands
/// there: from its `on_add` hook, which no observer or command runs
/// before. A record not yet holding (just landed with its first holder,
/// or let go of by every holder before it held) has the node recorded and
/// held at the next command flush ([`hold_now`]). In every
/// build, an app that doesn't watch `K` panics, naming the plugin: a hold
/// that can't see others' writes would hide them.
fn count<H: Holder, K: Kind>(world: &mut DeferredWorld, entity: Entity, holder: ComponentId) {
    assert!(
        world.contains_resource::<Orphans<K>>(),
        "{} holds a node in an app that doesn't watch what it holds: \
         it needs `HeadlessUiPlugin`, added before it is put on",
        core::any::type_name::<H>()
    );
    let mut record = world
        .get_mut::<Record<K>>(entity)
        .expect("a record lands with its holder, which requires it");
    if record.copy() {
        // A copy takes back the record it was written over as it lands,
        // and holds, telling its holders, by itself ([`landed`]).
        record.holders.add(holder);
        return;
    }
    let orphan = take_orphan::<K>(world, entity);
    let adopted = orphan.is_some();
    let mut record = world
        .get_mut::<Record<K>>(entity)
        .expect("a record lands with its holder, which requires it");
    if let Some(orphan) = orphan {
        *record = orphan;
    }
    record.holders.add(holder);
    let holding = record.holding();
    let mut commands = world.commands();
    if !holding {
        commands.queue(move |world: &mut World| {
            let _gone = hold_now::<K>(world, entity);
        });
    } else if adopted {
        commands.queue(move |world: &mut World| {
            let _gone = hold_again_now::<K>(world, entity);
        });
    }
    commands.queue(move |world: &mut World| holders_changed::<K>(world, entity));
}

/// Counts `holder` out of the record of `K` on `entity`, as it leaves:
/// from its `on_remove` hook, after which no observer runs before it is
/// gone. The last to go has the record taken off and what it says put
/// back at the next command flush, unless a holder has come again by then
/// ([`let_go_now`]). One whose record is off the node already, kept
/// aside to be settled ([`Orphans`]), is counted out of it there, and the
/// settle tells the holders.
fn uncount<K: Kind>(world: &mut DeferredWorld, entity: Entity, holder: ComponentId) {
    if let Some(mut orphans) = world.get_resource_mut::<Orphans<K>>()
        && let Some(orphan) = orphans.0.get_mut(&entity)
    {
        orphan.holders.remove(holder);
        return;
    }
    let mut record = world
        .get_mut::<Record<K>>(entity)
        .expect("a holder on a node has its record there, or kept aside");
    let last = record.holders.remove(holder);
    let mut commands = world.commands();
    if last {
        commands.queue(move |world: &mut World| let_go_now::<K>(world, entity));
    } else {
        commands.queue(move |world: &mut World| holders_changed::<K>(world, entity));
    }
}

/// Records `entity` and holds it, once, unless it is gone or held
/// already: the one point a node is recorded at, so that whatever a
/// game's observers of its holder landing wrote to it is the node's own.
/// Its holders gone since, it is held all the same, and put back by the
/// let go that follows: so a holder that comes again meanwhile finds it
/// held.
fn hold_now<K: Kind>(world: &mut World, entity: Entity) -> Result<(), Gone> {
    match world.get_entity_mut(entity) {
        Ok(mut node) => hold_node_now::<K>(&mut node),
        Err(_) => Ok(()),
    }
}

/// Records `node` and holds it, once, unless it is held already
/// ([`hold_now`]), or a copy, which holds by itself ([`copy_now`]).
fn hold_node_now<K: Kind>(node: &mut EntityWorldMut) -> Result<(), Gone> {
    if !node
        .get::<Record<K>>()
        .is_some_and(|r| matches!(r.stage, Stage::Landed))
    {
        return Ok(());
    }
    let recorded = K::record(node.world(), node.id());
    let Some(mut record) = node.get_mut::<Record<K>>() else {
        return Ok(());
    };
    record.stage = Stage::Holding(recorded);
    K::hold(node)
}

/// Holds `entity` again, whose record a holder took back from aside
/// ([`Kind::hold_again`]), unless it is gone.
fn hold_again_now<K: Kind>(world: &mut World, entity: Entity) -> Result<(), Gone> {
    match world.get_entity_mut(entity) {
        Ok(mut node) => K::hold_again(&mut node),
        Err(_) => Ok(()),
    }
}

/// Takes the record of `K` off `entity`, whose last holder has gone,
/// unless a holder has come again since: its `on_discard` hook has what
/// it says put back as the removal flushes ([`settle`]).
fn let_go_now<K: Kind>(world: &mut World, entity: Entity) {
    if let Ok(mut node) = world.get_entity_mut(entity)
        && node
            .get::<Record<K>>()
            .is_some_and(|r| r.holders.ids.is_empty())
    {
        node.remove::<Record<K>>();
    }
}

/// Tells `K` its holders on `entity` changed, unless it is gone, or a
/// copy not yet held, which is told as it is ([`copy_now`]).
fn holders_changed<K: Kind>(world: &mut World, entity: Entity) {
    if let Ok(mut node) = world.get_entity_mut(entity)
        && !node.get::<Record<K>>().is_some_and(Record::copy)
    {
        K::holders_changed(&mut node);
    }
}

/// Adds what sees others' writes to each thing `H` holds, once for each
/// however many holders hold it, or however many plugins watch it: for a
/// component, the observers; one held at a value is held back by
/// [`hold_back`] besides, which its reader schedules before it reads it.
/// The hidden flag schedules its own, its one reader being Bevy's
/// accessibility tree ([`HiddenFlag`](crate::a11y::HiddenFlag)). Each
/// plugin that puts `H` on watches it, before or after anything is spawned:
/// a holder in an app that doesn't watch what it holds panics as it lands
/// ([`count`]).
pub(crate) fn watch<H: Holder>(app: &mut App) {
    H::Holds::watch(app);
}

/// Has `holder` hold `node`, unless one of its kind holds it already,
/// which leaves it as it is: puts it on, and its records with it, which
/// count it at once and hold the node at the command flush the insert
/// makes. A node despawned before (by what its caller did to it) is left
/// alone.
pub(crate) fn hold_with<H: Holder>(node: &mut EntityWorldMut, holder: H) {
    if there(node).is_err() || node.contains::<H>() {
        return;
    }
    node.insert(holder);
}

/// Has `H` hold `node`, unless it holds it already.
pub(crate) fn hold<H: Holder + Default>(node: &mut EntityWorldMut) {
    hold_with(node, H::default());
}

/// Has `H` let go of `node`, if it holds it: takes the holder off, which
/// counts it out, and puts back what it held if it was the last
/// ([`released`]).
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

/// A holder's `on_add` hook: counts it in the records of what it holds,
/// which landed with it, however it is put on: by [`hold`], by the game,
/// with a bundle ([`count`]).
pub(crate) fn seized<H: Holder>(mut world: DeferredWorld, context: HookContext) {
    H::Holds::count::<H>(&mut world, context.entity, context.component_id);
}

/// A holder's `on_remove` hook: counts it out of the records of what it
/// holds, however it is taken off: by [`let_go`], by the game, with a
/// bundle, or with the node ([`uncount`]).
pub(crate) fn released<H: Holder>(mut world: DeferredWorld, context: HookContext) {
    H::Holds::uncount(&mut world, context.entity, context.component_id);
}

/// A component held on a node: the node's one record of it, shared by
/// every holder that holds it there ([`Record`]).
pub(crate) type Held<T> = Record<Whole<T>>;

/// What a node's record of a whole component keeps of it.
#[derive(Clone, Debug)]
pub(crate) struct Whole<T> {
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
}

impl<T: Holdable> Held<T> {
    /// Whether the node would have the component if `holders` let go of
    /// it: by another holder, or by what it would have without any. None
    /// while the record doesn't hold the node yet, which then has what
    /// the game gave it.
    pub(crate) fn has_without(&self, holders: &[ComponentId]) -> Option<bool> {
        self.held()
            .map(|held| held.without.is_some() || self.holders.any_but(holders))
    }

    /// Records a write by anyone else to `found`, the node's `T`, made
    /// since the system that gives it last ran, and holds the node back
    /// at what it is held at: the kit's own write. A record not holding
    /// the node yet has nothing to hold back.
    pub(crate) fn hold_back(&mut self, found: &mut Mut<T>)
    where
        T: PartialEq,
    {
        if let Some(held) = self.held_mut() {
            held.hold_back(found);
        }
    }

    /// Holds the node, whose `T` is `found`, at `at` from now on: for the
    /// owner of what the held value is read from, as that changes. A
    /// write by anyone else is recorded first. A record not holding the
    /// node yet reads what it is held at as it holds it.
    pub(crate) fn hold_at(&mut self, at: T, found: &mut Mut<T>)
    where
        T: PartialEq,
    {
        if let Some(held) = self.held_mut() {
            held.see(found);
            held.at = Some(at);
            held.hold(found);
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
    /// over the held value, so that it can see them through. A record not
    /// holding the node yet records nothing: `write` is given none.
    pub(crate) fn write_over<N>(
        &mut self,
        node: &mut N,
        part: impl Fn(&mut N) -> Option<Mut<'_, T>>,
        write: impl FnOnce(&mut N, Option<&mut T>),
    ) where
        T: PartialEq,
    {
        let Some(held) = self.held_mut() else {
            write(node, None);
            return;
        };
        if let Some(mut found) = part(node) {
            held.hold_back(&mut found);
        }
        write(node, held.without.as_mut());
        if let Some(found) = part(node) {
            held.ours = Some(found.last_changed());
        }
    }
}

impl<T: Holdable> Whole<T> {
    /// Records a write by anyone else to `found` made since the system
    /// that gives it last ran, and holds the node back at what it is held
    /// at ([`Held::hold_back`]).
    fn hold_back(&mut self, found: &mut Mut<T>)
    where
        T: PartialEq,
    {
        if self.see(found) {
            self.hold(found);
        }
    }

    /// Records a write by anyone else to `found` made since the system
    /// that gives it last ran, and says whether there was one.
    fn see(&mut self, found: &Mut<T>) -> bool {
        found.is_changed() && self.see_written(found, found.last_changed())
    }

    /// Records `found`, last changed at `changed`, as a write by anyone
    /// else if the kit's own last write to it was not at that tick, and
    /// says whether it was. Every write of the kit's is marked so, and a
    /// write it saw before is recorded again as it was.
    fn see_written(&mut self, found: &T, changed: Tick) -> bool {
        let written = self.ours != Some(changed);
        if written {
            self.without = Some(found.clone());
        }
        written
    }

    /// Records `found`, what the node has where the kit put the value it
    /// is held at, as a write made as it went on, by an observer of it or
    /// a hook, unless it is that value: one that is can't be told from
    /// the kit's. Says whether it recorded one.
    fn see_put_on(&mut self, found: &T) -> bool {
        let HeldAs::At { same, .. } = T::HELD else {
            return false;
        };
        let written = self.at.as_ref().is_some_and(|at| !same(found, at));
        if written {
            self.without = Some(found.clone());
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
}

impl<T: Holdable> Kind for Whole<T> {
    fn watch(app: &mut App) {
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

    fn record(world: &World, node: Entity) -> Self {
        Whole {
            without: world.get::<T>(node).cloned(),
            at: held_value::<T>(world),
            ours: None,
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

    /// One held off that has it again was given it, and has it taken off
    /// again; one held on or at a value that has none had it taken away,
    /// and is given it again. A value written in place is seen by its
    /// change tick, at the next [`hold_back`].
    fn hold_again(node: &mut EntityWorldMut) -> Result<(), Gone> {
        let without = match (T::HELD, node.get::<T>()) {
            (HeldAs::Off, Some(found)) => Some(found.clone()),
            (HeldAs::On(_) | HeldAs::At { .. }, None) => None,
            _ => return Ok(()),
        };
        let Some(mut record) = node.get_mut::<Held<T>>() else {
            return Ok(());
        };
        let Some(held) = record.held_mut() else {
            return Ok(());
        };
        held.without = without;
        hold_node::<T>(node)
    }

    /// One held at a value changed since the kit's last write to it was
    /// written by someone else ([`Whole::see_written`]): its change tick
    /// tells, where [`hold_back`] goes by what it hasn't seen since it last
    /// ran. A write to one held off or on is seen as it is made.
    fn look(node: &mut EntityWorldMut) {
        let HeldAs::At { .. } = T::HELD else {
            return;
        };
        let Some((found, changed)) = node
            .get_ref::<T>()
            .map(|found| (T::clone(&found), found.last_changed()))
        else {
            return;
        };
        if let Some(mut record) = node.get_mut::<Held<T>>()
            && let Some(held) = record.held_mut()
        {
            held.see_written(&found, changed);
        }
    }

    /// One held off is never on the node, so no clone's filter sees it:
    /// it comes with the record. One held on or at a value came if the
    /// clone wrote it; one at a value the clone wrote is the kit's own,
    /// unless a game's observer wrote another as it landed
    /// ([`Whole::see_put_on`]).
    fn came_with(copy: &mut Self, world: &World, node: Entity, landed: Tick) -> bool {
        let found = world
            .entity(node)
            .get_ref::<T>()
            .filter(|found| found.last_changed() == landed);
        match (T::HELD, found) {
            (HeldAs::Off, _) => true,
            (HeldAs::On(_) | HeldAs::At { .. }, None) => false,
            (HeldAs::On(_), Some(_)) => true,
            (HeldAs::At { .. }, Some(found)) => {
                copy.see_put_on(&found);
                copy.ours = Some(landed);
                true
            }
        }
    }

    /// The game's `T` went with the record, held off; held on or at a
    /// value, if the move took `T`.
    fn moved(kept: &mut Self, world: &World, node: Entity) {
        if matches!(T::HELD, HeldAs::Off) || !world.entity(node).contains::<T>() {
            kept.without = None;
        }
    }

    fn holders_changed(node: &mut EntityWorldMut) {
        T::holders_changed(node);
    }
}

/// The holders that hold one thing on one node, in its record: each one's
/// component id, once, as their hooks count them.
#[derive(Debug, Default)]
struct Holders {
    ids: Vec<ComponentId>,
}

impl Holders {
    /// Counts `holder` in: its `on_add` hook runs once each time it lands,
    /// and its `on_remove` hook once as it leaves.
    fn add(&mut self, holder: ComponentId) {
        debug_assert!(!self.ids.contains(&holder), "a holder counted twice");
        self.ids.push(holder);
    }

    /// Counts `holder` out, counted in by its `on_add` hook, and says
    /// whether it was the last.
    fn remove(&mut self, holder: ComponentId) -> bool {
        let at = self.ids.iter().position(|&h| h == holder);
        debug_assert!(at.is_some(), "a holder counted out that never was");
        if let Some(at) = at {
            self.ids.swap_remove(at);
        }
        self.ids.is_empty()
    }

    /// Whether any holder but `holders` holds it.
    fn any_but(&self, holders: &[ComponentId]) -> bool {
        self.ids.iter().any(|h| !holders.contains(h))
    }

    /// Whether `holder` is counted.
    #[cfg(test)]
    fn counts(&self, holder: ComponentId) -> bool {
        self.ids.contains(&holder)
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
    let Some(kind) = record.held_mut() else {
        return Ok(());
    };
    let Some(held) = kind.at.clone() else {
        node.remove::<T>();
        return there(node);
    };
    kind.ours = Some(tick);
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
    let Some(found) = node.get::<T>().cloned() else {
        return;
    };
    let tick = node.world().read_change_tick();
    let Some(mut record) = node.get_mut::<Held<T>>() else {
        return;
    };
    let Some(kind) = record.held_mut() else {
        return;
    };
    if !kind.see_put_on(&found) {
        return;
    }
    kind.ours = Some(tick);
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
    let Ok((mut record, found)) = nodes.get_mut(insert.entity) else {
        return;
    };
    if record
        .held()
        .is_none_or(|held| held.ours == Some(found.last_changed()))
    {
        return;
    }
    if let Some(held) = record.held_mut() {
        held.without = Some(T::clone(&found));
    }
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
    if let Ok(mut record) = held.get_mut(entity)
        && let Some(held) = record.held_mut()
    {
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
        && node.get::<Held<T>>().is_some_and(Record::holding)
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
        #[derive(Debug, Default)]
        struct $name;
        $crate::hold::holder!($name, $holds, kit);
    };
    ($name:ident, $holds:ty, game) => {
        #[derive(Clone, Debug, Default)]
        struct $name;
        $crate::hold::holder!($name, $holds, game);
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
    use bevy::{ecs::entity::EntityCloner, ui::InteractionDisabled};

    // Holders, each knowing nothing of the others: three of the keys,
    // three of a lock, and two of a shade.
    test_holder!(A, Keys);
    test_holder!(B, Keys);
    test_holder!(C, Keys);
    test_holder!(L0, InteractionDisabled);
    test_holder!(L1, InteractionDisabled);
    test_holder!(L2, InteractionDisabled);
    test_holder!(S0, Shade);
    test_holder!(S1, Shade);
    // Holders the game puts on, of each kind: copied with a node.
    test_holder!(CopiedA, Keys, game);
    test_holder!(CopiedL, InteractionDisabled, game);
    test_holder!(CopiedS, Shade, game);

    /// A component held at a value: 0.
    #[derive(Component, Clone, Copy, Debug, PartialEq)]
    struct Shade(u8);

    impl Holdable for Shade {
        const HELD: HeldAs<Self> = HeldAs::at(|_| Shade(0));

        /// Holds `Holdable::holders_changed` to its word: never called on
        /// a node gone, nor on one whose record doesn't hold it yet (a
        /// copy, until it is held by what it was copied with).
        fn holders_changed(node: &mut EntityWorldMut) {
            assert!(!node.is_despawned(), "holders changed on a node gone");
            assert!(
                node.get::<Held<Shade>>().is_none_or(Record::holding),
                "holders changed on a record not holding"
            );
            let entity = node.id();
            node.world_scope(|world| {
                if let Some(mut told) = world.get_resource_mut::<Told>() {
                    *told.0.entry(entity).or_default() += 1;
                }
            });
        }
    }

    /// How many times each node's holders of a shade were told of
    /// ([`Holdable::holders_changed`]), in a test that asks.
    #[derive(Resource, Default)]
    struct Told(EntityHashMap<usize>);

    fn app() -> App {
        let mut app = App::new();
        watch::<A>(&mut app);
        watch::<L0>(&mut app);
        watch::<S0>(&mut app);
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
                            .and_then(|held| held.has_without(&[id]));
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

    /// The component ids of the first holder of `kind`.
    fn first_holder(app: &mut App, kind: Kind) -> ComponentId {
        let world = app.world_mut();
        match kind {
            Kind::Off => world.register_component::<A>(),
            Kind::On => world.register_component::<L0>(),
            Kind::At => world.register_component::<S0>(),
        }
    }

    /// Whether the first holder of `kind` is on `node`, and whether the
    /// node's record of what it holds counts it.
    fn on_and_counted(
        world: &World,
        kind: Kind,
        node: Entity,
        holder: ComponentId,
    ) -> (bool, bool) {
        let node = world.entity(node);
        let counted = match kind {
            Kind::Off => node.get::<Held<TabIndex>>().map(|h| &h.holders),
            Kind::On => node.get::<Held<InteractionDisabled>>().map(|h| &h.holders),
            Kind::At => node.get::<Held<Shade>>().map(|h| &h.holders),
        }
        .is_some_and(|holders| holders.counts(holder));
        (node.contains_id(holder), counted)
    }

    /// What a game's observer saw of a holder on a node and its record:
    /// whether the holder was on, and whether the record counted it.
    #[derive(Resource, Default)]
    struct Seen(Vec<(bool, bool)>);

    /// Has a game's observer of what the kit writes on `node`, as it takes
    /// it over by `kind` and as it puts back, note what it sees of the
    /// holder ([`Seen`]): the keys taken off and put back, the lock or the
    /// shade put on and taken off.
    fn watch_the_kits_writes(app: &mut App, kind: Kind, node: Entity, holder: ComponentId) {
        fn see(
            world: &mut DeferredWorld,
            kind: Kind,
            entity: Entity,
            node: Entity,
            holder: ComponentId,
        ) {
            if entity == node {
                let seen = on_and_counted(world, kind, node, holder);
                world.resource_mut::<Seen>().0.push(seen);
            }
        }
        let world = app.world_mut();
        world.init_resource::<Seen>();
        match kind {
            Kind::Off => {
                world.add_observer(move |e: On<Remove<TabIndex>>, mut w: DeferredWorld| {
                    see(&mut w, kind, e.entity, node, holder);
                });
                world.add_observer(move |e: On<Insert<TabIndex>>, mut w: DeferredWorld| {
                    see(&mut w, kind, e.entity, node, holder);
                });
            }
            Kind::On => {
                world.add_observer(
                    move |e: On<Insert<InteractionDisabled>>, mut w: DeferredWorld| {
                        see(&mut w, kind, e.entity, node, holder);
                    },
                );
                world.add_observer(
                    move |e: On<Remove<InteractionDisabled>>, mut w: DeferredWorld| {
                        see(&mut w, kind, e.entity, node, holder);
                    },
                );
            }
            Kind::At => {
                world.add_observer(move |e: On<Insert<Shade>>, mut w: DeferredWorld| {
                    see(&mut w, kind, e.entity, node, holder);
                });
                world.add_observer(move |e: On<Remove<Shade>>, mut w: DeferredWorld| {
                    see(&mut w, kind, e.entity, node, holder);
                });
            }
        }
        world.flush();
    }

    /// A game's code run by the kit's own write as a holder takes a node
    /// over, of each kind, finds the holder on the node and counted by its
    /// record; run by the put back as it lets go, finds it neither.
    ///
    /// Wrong answers: a record that counts the holder before the holder
    /// is on the node (ruled out by the take-over's write: on and counted
    /// both), and a holder put on before its record counts it (the same);
    /// a let go that takes the holder off before its record counts it out,
    /// or after (ruled out by the put back: neither).
    #[test]
    fn a_holder_is_on_its_node_exactly_while_its_record_counts_it() {
        for kind in KINDS {
            let mut app = app();
            let had = match kind {
                Kind::Off => Some(3),
                _ => None,
            };
            let node = spawn_with(&mut app, kind, had);
            let holder = first_holder(&mut app, kind);
            watch_the_kits_writes(&mut app, kind, node, holder);
            holding_by(&mut app, kind, node, true);
            let seen = std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0);
            assert_eq!(seen.first(), Some(&(true, true)), "{kind:?}: taken over");
            holding_by(&mut app, kind, node, false);
            let seen = std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0);
            assert_eq!(seen.first(), Some(&(false, false)), "{kind:?}: let go");
        }
    }

    /// A holder a game takes off a node from its observer of the kit's
    /// own write, as the holder takes the node over, of each kind, lets
    /// go: the node has what it had, and no record; one beside it, held
    /// alike and left alone, is held.
    ///
    /// Wrong answers: a record that counts the holder before it is on the
    /// node, so that taking it off finds none to take, and the holder put
    /// on after holds for good; and a holder put on first, counted after
    /// the hold, whose let go finds it not counted, which leaves the node
    /// held by a record that counts a holder gone. Ruled out by: what the
    /// node had, and no record, after; the node beside held.
    #[test]
    fn a_holder_taken_off_as_it_takes_a_node_over_lets_go() {
        #[derive(Resource)]
        struct Once;
        for kind in KINDS {
            let mut app = app();
            let had = match kind {
                Kind::Off => Some(3),
                _ => None,
            };
            let node = spawn_with(&mut app, kind, had);
            let beside = spawn_with(&mut app, kind, had);
            let world = app.world_mut();
            world.insert_resource(Once);
            fn take_off<H: Component>(
                entity: Entity,
                node: Entity,
                once: &Option<Res<Once>>,
                c: &mut Commands,
            ) {
                if entity == node && once.is_some() {
                    c.remove_resource::<Once>();
                    c.entity(node).remove::<H>();
                }
            }
            match kind {
                Kind::Off => world.add_observer(
                    move |e: On<Remove<TabIndex>>, o: Option<Res<Once>>, mut c: Commands| {
                        take_off::<A>(e.entity, node, &o, &mut c);
                    },
                ),
                Kind::On => world.add_observer(
                    move |e: On<Insert<InteractionDisabled>>,
                          o: Option<Res<Once>>,
                          mut c: Commands| {
                        take_off::<L0>(e.entity, node, &o, &mut c);
                    },
                ),
                Kind::At => world.add_observer(
                    move |e: On<Insert<Shade>>, o: Option<Res<Once>>, mut c: Commands| {
                        take_off::<S0>(e.entity, node, &o, &mut c);
                    },
                ),
            };
            world.flush();
            holding_by(&mut app, kind, node, true);
            holding_by(&mut app, kind, beside, true);
            app.update();
            let holder = first_holder(&mut app, kind);
            assert_eq!(
                on_and_counted(app.world(), kind, node, holder),
                (false, false),
                "{kind:?}: let go"
            );
            assert_eq!(has(&app, kind, node), had, "{kind:?}: as it was");
            let held = match kind {
                Kind::Off => None,
                Kind::On => Some(1),
                Kind::At => Some(0),
            };
            assert_eq!(has(&app, kind, beside), held, "{kind:?}: beside held");
        }
    }

    /// Has holder `which` (0 or 1) of `kind` hold `node`, or let go of it.
    fn holding_nth(app: &mut App, kind: Kind, which: usize, node: Entity, on: bool) {
        match kind {
            Kind::Off => holding::<A, B, C>(app, node, which, on),
            Kind::On => holding::<L0, L1, L2>(app, node, which, on),
            Kind::At => holding::<S0, S1, S1>(app, node, which, on),
        }
    }

    /// Whether `node` has a record of what `kind` holds.
    fn recorded(app: &App, kind: Kind, node: Entity) -> bool {
        let node = app.world().entity(node);
        match kind {
            Kind::Off => node.contains::<Held<TabIndex>>(),
            Kind::On => node.contains::<Held<InteractionDisabled>>(),
            Kind::At => node.contains::<Held<Shade>>(),
        }
    }

    /// What a node of `kind` has before it is held, and while it is, for a
    /// test that tells the two apart: a tab index of 3 held off; no lock,
    /// held on; a shade of 3 held at 0.
    fn had_and_held(kind: Kind) -> (Option<u8>, Option<u8>) {
        match kind {
            Kind::Off => (Some(3), None),
            Kind::On => (None, Some(1)),
            Kind::At => (Some(3), Some(0)),
        }
    }

    /// A holder a game takes off with the components it requires
    /// (`remove_with_requires`), which takes the record its holders share
    /// with it, lets go: alone, the node has what it had back; with
    /// another holder still on, the node is held until that one lets go
    /// too, of each kind.
    ///
    /// Wrong answer: a record taken off with one holder's requirements,
    /// gone for good, so that the node is held by nothing for good, or let
    /// go of while another holder is still on. Ruled out by: what the node
    /// had, after the last holder, and not before.
    #[test]
    fn a_holder_taken_off_with_its_requirements_lets_go() {
        for kind in KINDS {
            for two in [false, true] {
                let mut app = app();
                let (had, held) = had_and_held(kind);
                let node = spawn_with(&mut app, kind, had);
                holding_nth(&mut app, kind, 0, node, true);
                if two {
                    holding_nth(&mut app, kind, 1, node, true);
                }
                let mut entity = app.world_mut().entity_mut(node);
                match kind {
                    Kind::Off => entity.remove_with_requires::<A>(),
                    Kind::On => entity.remove_with_requires::<L0>(),
                    Kind::At => entity.remove_with_requires::<S0>(),
                };
                app.world_mut().flush();
                app.update();
                if two {
                    assert_eq!(has(&app, kind, node), held, "{kind:?}: one holds on");
                    assert!(recorded(&app, kind, node), "{kind:?}: its record back");
                    holding_nth(&mut app, kind, 1, node, false);
                }
                assert_eq!(has(&app, kind, node), had, "{kind:?} {two}: let go");
                assert!(!recorded(&app, kind, node), "{kind:?} {two}: no record");
            }
        }
    }

    /// A game's write to a held node, made while the record is off it
    /// under its holders (from the game's observer of a holder taken off
    /// with its requirements), is seen as any write while held is: a key
    /// put on is held off, a lock taken away is held on again, and either
    /// is the node's once the last holder lets go; whether the record is
    /// put back on under the holder left, or taken back by one the game
    /// puts on there and then.
    ///
    /// Wrong answer: a record put back on as it was, the node as the
    /// game left it, so that the key or the missing lock shows while
    /// held. Ruled out by: no key and a lock while held, and the game's
    /// 9, and no lock, after.
    #[test]
    fn a_write_while_a_record_is_off_under_its_holders_is_seen() {
        #[derive(Resource)]
        struct Once;
        for kind in [Kind::Off, Kind::On] {
            for adopt in [false, true] {
                let mut app = app();
                let (had, held) = had_and_held(kind);
                let node = spawn_with(&mut app, kind, had);
                holding_nth(&mut app, kind, 0, node, true);
                if !adopt {
                    holding_nth(&mut app, kind, 1, node, true);
                }
                let world = app.world_mut();
                world.insert_resource(Once);
                match kind {
                    Kind::Off => world.add_observer(
                        move |e: On<Remove<A>>, o: Option<Res<Once>>, mut c: Commands| {
                            if e.entity == node && o.is_some() {
                                c.remove_resource::<Once>();
                                c.entity(node).insert(TabIndex(9));
                                if adopt {
                                    c.entity(node).insert(B);
                                }
                            }
                        },
                    ),
                    _ => world.add_observer(
                        move |e: On<Remove<L0>>, o: Option<Res<Once>>, mut c: Commands| {
                            if e.entity == node && o.is_some() {
                                c.remove_resource::<Once>();
                                c.entity(node).remove::<InteractionDisabled>();
                                if adopt {
                                    c.entity(node).insert(L1);
                                }
                            }
                        },
                    ),
                };
                world.flush();
                let mut entity = app.world_mut().entity_mut(node);
                match kind {
                    Kind::Off => entity.remove_with_requires::<A>(),
                    _ => entity.remove_with_requires::<L0>(),
                };
                app.world_mut().flush();
                app.update();
                assert_eq!(has(&app, kind, node), held, "{kind:?} {adopt}: held");
                holding_nth(&mut app, kind, 1, node, false);
                let after = match kind {
                    Kind::Off => Some(9),
                    _ => None,
                };
                assert_eq!(has(&app, kind, node), after, "{kind:?} {adopt}: the game's");
                assert!(!recorded(&app, kind, node), "{kind:?} {adopt}: no record");
            }
        }
    }

    /// A game's write in place, from its observer of a holder landing, of
    /// what the holder holds is the node's own: it is the node's once the
    /// holder lets go, of each kind that has a value to write. One beside
    /// it, held alike and not written, has its own back.
    ///
    /// Wrong answer: a node recorded as its holder lands, before the
    /// game's observer of the landing runs, so that its write is lost.
    /// Ruled out by: the game's 9 after, not the 3 the node had.
    #[test]
    fn a_write_in_place_as_the_holder_lands_is_the_nodes_after() {
        for kind in [Kind::Off, Kind::At] {
            let mut app = app();
            let node = spawn_with(&mut app, kind, Some(3));
            let beside = spawn_with(&mut app, kind, Some(3));
            let world = app.world_mut();
            match kind {
                Kind::Off => {
                    world.add_observer(move |e: On<Insert<A>>, mut tabs: Query<&mut TabIndex>| {
                        if e.entity == node {
                            tabs.get_mut(node).unwrap().0 = 9;
                        }
                    })
                }
                _ => world.add_observer(move |e: On<Insert<S0>>, mut shades: Query<&mut Shade>| {
                    if e.entity == node {
                        shades.get_mut(node).unwrap().0 = 9;
                    }
                }),
            };
            world.flush();
            for entity in [node, beside] {
                holding_nth(&mut app, kind, 0, entity, true);
            }
            app.update();
            assert_eq!(
                has(&app, kind, node),
                had_and_held(kind).1,
                "{kind:?}: held"
            );
            for entity in [node, beside] {
                holding_nth(&mut app, kind, 0, entity, false);
            }
            assert_eq!(has(&app, kind, node), Some(9), "{kind:?}: the game's");
            assert_eq!(has(&app, kind, beside), Some(3), "{kind:?}: beside");
        }
    }

    /// A holder a game puts back on from its observer of the holder being
    /// taken off holds on, of each kind: the node stays held, and has
    /// what it had back once the holder is taken off again.
    ///
    /// Wrong answer: a holder put back that finds the record it left and
    /// records the node anew, held, so that what it had is lost. Ruled
    /// out by: what the node had, after.
    #[test]
    fn a_holder_put_back_as_it_is_taken_off_holds_on() {
        #[derive(Resource)]
        struct Once;
        for kind in KINDS {
            let mut app = app();
            let (had, held) = had_and_held(kind);
            let node = spawn_with(&mut app, kind, had);
            fn put_back<H: Component + Default>(
                entity: Entity,
                node: Entity,
                once: &Option<Res<Once>>,
                c: &mut Commands,
            ) {
                if entity == node && once.is_some() {
                    c.remove_resource::<Once>();
                    c.entity(node).insert(H::default());
                }
            }
            let world = app.world_mut();
            match kind {
                Kind::Off => world.add_observer(
                    move |e: On<Remove<A>>, o: Option<Res<Once>>, mut c: Commands| {
                        put_back::<A>(e.entity, node, &o, &mut c);
                    },
                ),
                Kind::On => world.add_observer(
                    move |e: On<Remove<L0>>, o: Option<Res<Once>>, mut c: Commands| {
                        put_back::<L0>(e.entity, node, &o, &mut c);
                    },
                ),
                Kind::At => world.add_observer(
                    move |e: On<Remove<S0>>, o: Option<Res<Once>>, mut c: Commands| {
                        put_back::<S0>(e.entity, node, &o, &mut c);
                    },
                ),
            };
            world.flush();
            holding_nth(&mut app, kind, 0, node, true);
            app.world_mut().insert_resource(Once);
            holding_nth(&mut app, kind, 0, node, false);
            app.update();
            assert_eq!(has(&app, kind, node), held, "{kind:?}: held on");
            holding_nth(&mut app, kind, 0, node, false);
            assert_eq!(has(&app, kind, node), had, "{kind:?}: let go");
            assert!(!recorded(&app, kind, node), "{kind:?}: no record");
        }
    }

    /// Has the holder of `kind` the game puts on, copied with a node,
    /// hold `node`, or let go of it.
    fn holding_copied(app: &mut App, kind: Kind, node: Entity, on: bool) {
        match kind {
            Kind::Off => holding::<CopiedA, CopiedA, CopiedA>(app, node, 0, on),
            Kind::On => holding::<CopiedL, CopiedL, CopiedL>(app, node, 0, on),
            Kind::At => holding::<CopiedS, CopiedS, CopiedS>(app, node, 0, on),
        }
    }

    /// Whether `node` has the first holder of `kind` the kit puts on, or
    /// the one of it the game puts on.
    fn holders_on(app: &App, kind: Kind, node: Entity) -> (bool, bool) {
        let node = app.world().entity(node);
        match kind {
            Kind::Off => (node.contains::<A>(), node.contains::<CopiedA>()),
            Kind::On => (node.contains::<L0>(), node.contains::<CopiedL>()),
            Kind::At => (node.contains::<S0>(), node.contains::<CopiedS>()),
        }
    }

    /// A node held by a holder the kit puts on, copied with Bevy's entity
    /// cloning, has a copy that is the node as the game set it, of each
    /// kind, with no holder and no record: the copy's tab index 3, no
    /// lock, its shade 3. The node itself is held on.
    ///
    /// Wrong answers: a copy of what the node shows while it is held (no
    /// keys, a lock, a shade of 0), left with no holder to give it back,
    /// so the copy is held for good; and a copy held by the kit's holder,
    /// copied with it, which no rule of the kit's would let go of. Ruled
    /// out by: the copy as the game had it, at once, and no holder or
    /// record on it.
    #[test]
    fn a_copy_of_a_node_the_kit_holds_is_the_node_as_the_game_set_it() {
        for kind in KINDS {
            let mut app = app();
            let (had, held) = had_and_held(kind);
            let node = spawn_with(&mut app, kind, had);
            holding_by(&mut app, kind, node, true);
            app.update();
            let copy = app.world_mut().entity_mut(node).clone_and_spawn();
            app.world_mut().flush();
            assert_eq!(has(&app, kind, copy), had, "{kind:?}: the copy");
            assert_eq!(holders_on(&app, kind, copy), (false, false), "{kind:?}");
            assert!(!recorded(&app, kind, copy), "{kind:?}: no record");
            app.update();
            assert_eq!(has(&app, kind, copy), had, "{kind:?}: the copy, a frame on");
            assert_eq!(has(&app, kind, node), held, "{kind:?}: the node held on");
            holding_by(&mut app, kind, node, false);
            assert_eq!(has(&app, kind, node), had, "{kind:?}: the node let go");
        }
    }

    /// A node held by a holder the game puts on, which is copied with it,
    /// and by one the kit puts on, which is not, has a copy held by the
    /// game's alone, as the node is held, that is the node as the game
    /// set it once that holder lets go of it, of each kind; and a shade
    /// the game wrote in place just before the copy, not yet held back on
    /// the node, is the copy's latest write, held back and the copy's
    /// after.
    ///
    /// Wrong answers: a copy recorded anew as it lands, taking what the
    /// node showed while held for the game's (ruled out by the tab index
    /// 3, no lock, and the shade 3, after the let go); a copy's held value,
    /// put on by the clone, taken for a write by its tick as the frame
    /// runs (ruled out by the shade 3 after, not 0); a held value cloned
    /// taken for the kit's by its tick whatever it is (ruled out by the
    /// written 5 held back at 0 on the copy, and the copy's 5 after).
    #[test]
    fn a_copy_of_a_node_the_game_holds_is_held_as_the_node_is() {
        for kind in KINDS {
            for written in [false, true] {
                let mut app = app();
                let (had, held) = had_and_held(kind);
                let node = spawn_with(&mut app, kind, had);
                holding_copied(&mut app, kind, node, true);
                holding_by(&mut app, kind, node, true);
                app.update();
                let own = match kind {
                    Kind::At if written => {
                        app.world_mut().get_mut::<Shade>(node).unwrap().0 = 5;
                        Some(5)
                    }
                    _ => had,
                };
                let copy = app.world_mut().entity_mut(node).clone_and_spawn();
                app.world_mut().flush();
                app.update();
                let at = format!("{kind:?} {written}");
                assert_eq!(holders_on(&app, kind, copy), (false, true), "{at}");
                assert_eq!(has(&app, kind, copy), held, "{at}: the copy held");
                app.update();
                assert_eq!(has(&app, kind, copy), held, "{at}: held back");
                holding_copied(&mut app, kind, copy, false);
                app.update();
                assert_eq!(has(&app, kind, copy), own, "{at}: the copy let go");
                assert!(!recorded(&app, kind, copy), "{at}: no record");
                assert_eq!(has(&app, kind, node), held, "{at}: the node held on");
            }
        }
    }

    /// A node held by the kit copied over another node (Bevy's
    /// `clone_entity` onto an entity that is there) gives it the node as
    /// the game set it, of each kind, as a write: one the kit doesn't
    /// hold has it at once, and one the kit holds is held on, counting
    /// its holder still, and has it once that lets go. The other's own
    /// (a tab index 3, a lock, a shade 3) is written over by the copy's
    /// (5, none, 5).
    ///
    /// Wrong answers: a copy of what the node shows while held (ruled out
    /// by the free node's 5, no lock and 5); a record written over by the
    /// copy's, forgetting the holder on the node it lands on, so that
    /// holder's let go finds itself never counted (ruled out by the held
    /// node held on, then let go of); and the held node's own kept,
    /// though the copy wrote over it (ruled out by its 5, no lock and 5
    /// after).
    #[test]
    fn a_node_copied_over_another_writes_the_node_as_the_game_set_it() {
        for kind in KINDS {
            let mut app = app();
            let (own, other, held) = match kind {
                Kind::Off => (Some(5), Some(3), None),
                Kind::On => (None, Some(1), Some(1)),
                Kind::At => (Some(5), Some(3), Some(0)),
            };
            let node = spawn_with(&mut app, kind, own);
            holding_nth(&mut app, kind, 0, node, true);
            let free = spawn_with(&mut app, kind, other);
            let taken = spawn_with(&mut app, kind, other);
            holding_nth(&mut app, kind, 1, taken, true);
            app.update();
            for target in [free, taken] {
                EntityCloner::build_opt_out(app.world_mut()).clone_entity(node, target);
            }
            app.world_mut().flush();
            app.update();
            assert_eq!(has(&app, kind, free), own, "{kind:?}: the free node");
            assert_eq!(has(&app, kind, taken), held, "{kind:?}: held on");
            holding_nth(&mut app, kind, 1, taken, false);
            app.update();
            assert_eq!(has(&app, kind, taken), own, "{kind:?}: let go");
            assert!(!recorded(&app, kind, taken), "{kind:?}: no record");
        }
    }

    /// Clones `node` with every component but those held: the keys, the
    /// lock, the shade.
    fn clone_but_held(app: &mut App, node: Entity) -> Entity {
        let copy = app
            .world_mut()
            .entity_mut(node)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<(
                    TabIndex,
                    AutoDirectionalNavigation,
                    InteractionDisabled,
                    Shade,
                )>();
            });
        app.world_mut().flush();
        copy
    }

    /// A copy made by a clone told to leave out what is held (a deny), or
    /// to copy only its holder (an allow), has what the clone left out as
    /// the clone left it: no lock, no shade, as for a node no hold knows
    /// of. A component held off is not on the node, so no clone's filter
    /// sees it: the copy has the tab index the game gave the node, which
    /// comes with the record.
    ///
    /// Wrong answer: the copied record's say of what the clone left out
    /// put on the copy, a lock or a shade the game told the clone to
    /// leave out (ruled out by none of either, of a node held by the
    /// kit's holder and of one held by the game's, once let go).
    #[test]
    fn a_copy_has_what_the_clone_was_told_to_leave_out_as_it_left_it() {
        for kind in KINDS {
            let (had, _) = had_and_held(kind);
            let left_out = match kind {
                Kind::Off => had,
                Kind::On | Kind::At => None,
            };
            let mut app = app();
            let node = spawn_with(&mut app, kind, had);
            holding_by(&mut app, kind, node, true);
            app.update();
            let copy = clone_but_held(&mut app, node);
            app.update();
            assert_eq!(has(&app, kind, copy), left_out, "{kind:?}: denied");
            assert!(!recorded(&app, kind, copy), "{kind:?}: denied, no record");

            let mut app = super::tests::app();
            let game = match kind {
                Kind::On => None,
                Kind::Off | Kind::At => Some(5),
            };
            let node = spawn_with(&mut app, kind, game);
            holding_copied(&mut app, kind, node, true);
            app.update();
            let copy = app
                .world_mut()
                .entity_mut(node)
                .clone_and_spawn_with_opt_in(|builder| {
                    builder.allow::<(CopiedA, CopiedL, CopiedS)>();
                });
            app.world_mut().flush();
            app.update();
            holding_copied(&mut app, kind, copy, false);
            app.update();
            let allowed = match kind {
                Kind::Off => Some(5),
                Kind::On | Kind::At => None,
            };
            assert_eq!(has(&app, kind, copy), allowed, "{kind:?}: the holder alone");
        }
    }

    /// A held node copied over another node by a clone that leaves the
    /// held component out (a deny), or keeps what the other has (Bevy's
    /// `InsertMode::Keep`), leaves the other's own: a lock and a shade of
    /// 7, once the holder copied with the node, if any, lets go of it.
    ///
    /// Wrong answer: the copied record's say put on the other, the node's
    /// no lock and its shade of 5 (ruled out by the lock and the 7, after,
    /// of a node held by the kit's holder and of one held by the game's).
    #[test]
    fn a_node_copied_over_another_leaves_what_the_clone_left_alone() {
        for kind in [Kind::On, Kind::At] {
            for game in [false, true] {
                for keep in [false, true] {
                    let mut app = app();
                    let (own, other) = match kind {
                        Kind::On => (None, Some(1)),
                        _ => (Some(5), Some(7)),
                    };
                    let node = spawn_with(&mut app, kind, own);
                    if game {
                        holding_copied(&mut app, kind, node, true);
                    } else {
                        holding_by(&mut app, kind, node, true);
                    }
                    let target = spawn_with(&mut app, kind, other);
                    app.update();
                    let mut cloner = EntityCloner::build_opt_out(app.world_mut());
                    if keep {
                        cloner.insert_mode(bevy::ecs::bundle::InsertMode::Keep);
                    } else {
                        cloner.deny::<(InteractionDisabled, Shade)>();
                    }
                    cloner.clone_entity(node, target);
                    app.world_mut().flush();
                    app.update();
                    if game {
                        holding_copied(&mut app, kind, target, false);
                        app.update();
                    }
                    let at = format!("{kind:?} game {game} keep {keep}");
                    assert_eq!(has(&app, kind, target), other, "{at}");
                    assert!(!recorded(&app, kind, target), "{at}: no record");
                }
            }
        }
    }

    /// A shade the game wrote in place on a held node just before it was
    /// copied, before it was held back there, is the node's and the
    /// copy's once let go of, even one that writes the very value held:
    /// a 0 written over the held 0.
    ///
    /// Wrong answer: the write told on the copy by its value, so that one
    /// of the value held looks as the kit's (ruled out by the copy's 0
    /// after, as the node's, not the 3 from before).
    #[test]
    fn a_held_value_written_just_before_a_copy_is_the_copys_as_the_nodes() {
        let mut app = app();
        let node = spawn_with(&mut app, Kind::At, Some(3));
        holding_copied(&mut app, Kind::At, node, true);
        app.update();
        app.world_mut().get_mut::<Shade>(node).unwrap().0 = 0;
        let copy = app.world_mut().entity_mut(node).clone_and_spawn();
        app.world_mut().flush();
        app.update();
        assert_eq!(shade(&app, copy), Some(Shade(0)), "held");
        for entity in [node, copy] {
            holding_copied(&mut app, Kind::At, entity, false);
        }
        app.update();
        assert_eq!(shade(&app, node), Some(Shade(0)), "the node's write");
        assert_eq!(
            shade(&app, copy),
            Some(Shade(0)),
            "the copy's, as the node's"
        );
    }

    #[derive(Component, Clone, Default)]
    struct Twin;

    /// The copies a game's observer of [`Twin`] made.
    #[derive(Resource, Default)]
    struct Twins(Vec<Entity>);

    /// Has a game copy each node given [`Twin`], from an observer of it:
    /// so a copy of a node with it is copied as it lands, before the kit
    /// holds the copy.
    fn twin_on_add(app: &mut App) {
        app.init_resource::<Twins>();
        app.world_mut()
            .add_observer(|add: On<Add<Twin>>, mut commands: Commands| {
                let entity = add.entity;
                commands.queue(move |world: &mut World| {
                    let twin = world
                        .entity_mut(entity)
                        .clone_and_spawn_with_opt_out(|builder| {
                            builder.deny::<Twin>();
                        });
                    world.resource_mut::<Twins>().0.push(twin);
                });
            });
    }

    /// A copy of a copy made as that lands, before the kit holds it, is
    /// the node as the game set it: held by the game's holder copied with
    /// it, it has the node's tab index 3, no lock, its shade 3 once let
    /// go. And one copied over a node with its own shade of 7, by a clone
    /// that leaves the shade out, has a copy of 7.
    ///
    /// Wrong answers: the copy not yet held copied as what it shows (ruled
    /// out by 3, no lock and 3, not none, a lock and 0, held for good);
    /// and the copy's record copied as it was, saying what the node had
    /// whatever the clone that made it wrote (ruled out by the 7, not 5).
    #[test]
    fn a_copy_of_a_copy_as_it_lands_is_the_node_as_the_game_set_it() {
        for kind in KINDS {
            let mut app = app();
            twin_on_add(&mut app);
            let (had, held) = had_and_held(kind);
            let node = spawn_with(&mut app, kind, had);
            holding_copied(&mut app, kind, node, true);
            app.update();
            app.world_mut().entity_mut(node).insert(Twin);
            app.world_mut().flush();
            app.world_mut().resource_mut::<Twins>().0.clear();
            let copy = app.world_mut().entity_mut(node).clone_and_spawn();
            app.world_mut().flush();
            app.update();
            let twin = app.world().resource::<Twins>().0[0];
            assert_eq!(has(&app, kind, twin), held, "{kind:?}: held");
            for entity in [copy, twin] {
                holding_copied(&mut app, kind, entity, false);
            }
            app.update();
            assert_eq!(has(&app, kind, twin), had, "{kind:?}: let go");
        }

        let mut app = app();
        twin_on_add(&mut app);
        let node = spawn_with(&mut app, Kind::At, Some(5));
        holding_copied(&mut app, Kind::At, node, true);
        app.world_mut().entity_mut(node).insert(Twin);
        let target = spawn_with(&mut app, Kind::At, Some(7));
        app.update();
        app.world_mut().resource_mut::<Twins>().0.clear();
        EntityCloner::build_opt_out(app.world_mut())
            .deny::<Shade>()
            .clone_entity(node, target);
        app.world_mut().flush();
        app.update();
        let twin = app.world().resource::<Twins>().0[0];
        for entity in [target, twin] {
            holding_copied(&mut app, Kind::At, entity, false);
        }
        app.update();
        assert_eq!(shade(&app, target), Some(Shade(7)), "the target's own");
        assert_eq!(
            shade(&app, twin),
            Some(Shade(7)),
            "its copy's, as the target's"
        );
    }

    /// A copy no holder came with is never held: it has what the game gave
    /// the node at once, and its holders are never told of, since none
    /// came or went.
    ///
    /// Wrong answer: a copy held and then let go of at once, which writes
    /// the held value and tells the holders twice (ruled out by none
    /// told of the copy).
    #[test]
    fn a_copy_no_holder_came_with_is_never_held() {
        let mut app = app();
        app.init_resource::<Told>();
        let node = spawn_with(&mut app, Kind::At, Some(3));
        holding_by(&mut app, Kind::At, node, true);
        app.update();
        let copy = app.world_mut().entity_mut(node).clone_and_spawn();
        app.world_mut().flush();
        app.update();
        assert_eq!(shade(&app, copy), Some(Shade(3)));
        let told = app.world().resource::<Told>().0.get(&copy).copied();
        assert_eq!(told, None, "the copy's holders told of");
    }

    /// A shade a game's observer of the clone writes in place on the copy
    /// as it lands, before the kit holds it, is the copy's own: what it
    /// has once let go of, or at once with no holder.
    ///
    /// Wrong answer: what the clone wrote taken for the kit's held value
    /// whatever it is, so that the copy has the node's 5 (ruled out by 6).
    #[test]
    fn a_write_made_as_a_copy_lands_is_the_copys() {
        for game in [false, true] {
            let mut app = app();
            let node = spawn_with(&mut app, Kind::At, Some(5));
            if game {
                holding_copied(&mut app, Kind::At, node, true);
            } else {
                holding_by(&mut app, Kind::At, node, true);
            }
            let target = app.world_mut().spawn_empty().id();
            app.world_mut().add_observer(
                move |insert: On<Insert<Shade>>, mut world: DeferredWorld| {
                    if insert.entity == target {
                        world.get_mut::<Shade>(target).unwrap().0 = 6;
                    }
                },
            );
            app.update();
            EntityCloner::build_opt_out(app.world_mut()).clone_entity(node, target);
            app.world_mut().flush();
            app.update();
            if game {
                assert_eq!(shade(&app, target), Some(Shade(0)), "held");
                holding_copied(&mut app, Kind::At, target, false);
                app.update();
            }
            assert_eq!(shade(&app, target), Some(Shade(6)), "game {game}");
        }
    }

    /// A held node copied over itself is as it was: held while held, and
    /// as the game set it once let go of, with no record left, of each
    /// kind, held by the kit's holder or the game's.
    ///
    /// Wrong answers: the node's record written over by its own copy,
    /// forgetting its holders (ruled out by the node held, then let go
    /// of, with no assertion that a holder was never counted); and what
    /// the node shows while held taken for the game's (ruled out by what
    /// it had, after).
    #[test]
    fn a_node_copied_over_itself_is_as_it_was() {
        for kind in KINDS {
            for game in [false, true] {
                let mut app = app();
                let (had, held) = had_and_held(kind);
                let node = spawn_with(&mut app, kind, had);
                let hold = |app: &mut App, on| {
                    if game {
                        holding_copied(app, kind, node, on);
                    } else {
                        holding_by(app, kind, node, on);
                    }
                };
                hold(&mut app, true);
                app.update();
                EntityCloner::build_opt_out(app.world_mut()).clone_entity(node, node);
                app.world_mut().flush();
                app.update();
                assert_eq!(has(&app, kind, node), held, "{kind:?} {game}: held");
                hold(&mut app, false);
                app.update();
                assert_eq!(has(&app, kind, node), had, "{kind:?} {game}: let go");
                assert!(!recorded(&app, kind, node), "{kind:?} {game}: no record");
            }
        }
    }

    /// A copy of a copy, each made with `EntityCloner` in turn, is the
    /// node as the game set it, held by the game's holder copied with it.
    ///
    /// Wrong answer: the first copy, held, copied as what it shows (ruled
    /// out by what the node had, once the second copy is let go of).
    #[test]
    fn a_copy_of_a_copy_is_the_node_as_the_game_set_it() {
        for kind in KINDS {
            let mut app = app();
            let (had, held) = had_and_held(kind);
            let node = spawn_with(&mut app, kind, had);
            holding_copied(&mut app, kind, node, true);
            app.update();
            let first = app.world_mut().spawn_empty().id();
            let second = app.world_mut().spawn_empty().id();
            EntityCloner::build_opt_out(app.world_mut()).clone_entity(node, first);
            EntityCloner::build_opt_out(app.world_mut()).clone_entity(first, second);
            app.world_mut().flush();
            app.update();
            assert_eq!(has(&app, kind, second), held, "{kind:?}: held");
            for entity in [first, second] {
                holding_copied(&mut app, kind, entity, false);
            }
            app.update();
            assert_eq!(has(&app, kind, first), had, "{kind:?}: the first");
            assert_eq!(has(&app, kind, second), had, "{kind:?}: the second");
        }
    }

    /// A held node's components moved onto another node by Bevy's entity
    /// cloning (`move_components`) are that node's, as a copy's would be,
    /// and gone from the node they were moved off, which has none of them
    /// once let go of, whether a holder the kit puts on, left on it,
    /// holds it still, or a holder the game puts on went with them.
    ///
    /// Wrong answer: the node moved off has back what its record kept,
    /// once let go of, so that what was moved is on both (ruled out by
    /// none there, after, of each kind).
    #[test]
    fn a_held_node_moved_is_moved_once() {
        for kind in KINDS {
            for game in [false, true] {
                let mut app = app();
                let (had, held) = had_and_held(kind);
                let node = spawn_with(&mut app, kind, had);
                if game {
                    holding_copied(&mut app, kind, node, true);
                } else {
                    holding_by(&mut app, kind, node, true);
                }
                app.update();
                let target = app.world_mut().spawn_empty().id();
                EntityCloner::build_opt_out(app.world_mut())
                    .move_components(true)
                    .clone_entity(node, target);
                app.world_mut().flush();
                app.update();
                let at = format!("{kind:?} game {game}");
                if game {
                    assert_eq!(has(&app, kind, target), held, "{at}: held");
                    holding_copied(&mut app, kind, target, false);
                } else {
                    holding_by(&mut app, kind, node, false);
                }
                app.update();
                assert_eq!(has(&app, kind, target), had, "{at}: moved");
                assert_eq!(has(&app, kind, node), None, "{at}: moved off");
                for entity in [node, target] {
                    assert!(!recorded(&app, kind, entity), "{at}: no record");
                }
            }
        }
    }

    /// A held node whose record a move takes, by a clone told to leave
    /// the held component, keeps the game's own once let go of: what the
    /// move left on it.
    ///
    /// Wrong answer: everything the record kept taken for moved, so that
    /// the node has nothing back (ruled out by its shade of 3 after).
    #[test]
    fn what_a_move_leaves_on_a_held_node_is_the_nodes() {
        let kind = Kind::At;
        let mut app = app();
        let (had, _) = had_and_held(kind);
        let node = spawn_with(&mut app, kind, had);
        holding_by(&mut app, kind, node, true);
        app.update();
        let target = app.world_mut().spawn_empty().id();
        EntityCloner::build_opt_out(app.world_mut())
            .move_components(true)
            .deny::<Shade>()
            .clone_entity(node, target);
        app.world_mut().flush();
        app.update();
        holding_by(&mut app, kind, node, false);
        app.update();
        assert_eq!(has(&app, kind, node), had, "{kind:?}: left");
        assert_eq!(has(&app, kind, target), None, "{kind:?}: not moved");
    }

    /// A game's write to a node made just after it takes the last holder
    /// off with what it requires (`remove_with_requires`), before the
    /// command flush after, is the node's: a key or a lock put on, a shade
    /// written, as a write made just after any let go is.
    ///
    /// Wrong answer: the record kept aside put back over the write at the
    /// flush, as the node was before it was held (ruled out by the 9, a
    /// lock, and a shade of 9 after, not 3, none and 3).
    #[test]
    fn a_write_just_after_a_record_is_taken_off_with_its_last_holder_is_the_nodes() {
        for kind in KINDS {
            let mut app = app();
            let (had, _) = had_and_held(kind);
            let node = spawn_with(&mut app, kind, had);
            holding_nth(&mut app, kind, 0, node, true);
            app.update();
            let mut entity = app.world_mut().entity_mut(node);
            match kind {
                Kind::Off => {
                    entity.remove_with_requires::<A>();
                    entity.insert(TabIndex(9));
                }
                Kind::On => {
                    entity.remove_with_requires::<L0>();
                    entity.insert(InteractionDisabled);
                }
                Kind::At => {
                    entity.remove_with_requires::<S0>();
                    entity.get_mut::<Shade>().unwrap().0 = 9;
                }
            }
            app.world_mut().flush();
            app.update();
            let written = match kind {
                Kind::Off | Kind::At => Some(9),
                Kind::On => Some(1),
            };
            assert_eq!(has(&app, kind, node), written, "{kind:?}");
            assert!(!recorded(&app, kind, node), "{kind:?}: no record");
        }
    }
}
