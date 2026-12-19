//! What a fade holds back of a node's colours: each colour the node draws,
//! as it would be without the fade, so that the fade dims it from there
//! and puts it back as it was. A thing held by the rule of [`crate::hold`],
//! as all a fade holds: a node's record of it is its [`ColourTracks`].

use std::marker::PhantomData;

use bevy::{
    ecs::{
        change_detection::Tick,
        component::{ComponentCloneBehavior, Immutable, Mutable, StorageType},
        entity::{ComponentCloneCtx, EntityMapper, SourceComponent},
        query::{QueryData, QueryState},
        world::DeferredWorld,
    },
    prelude::*,
    text::{StrikethroughColor, TextCursorStyle, UnderlineColor},
};

use crate::{
    hold::{Copied, Gone, Held, Kind, Record, Thing, stand_in_copied, there},
    redraw::{ImageRedraw, ImageRedrawItem},
};

/// Each colour a node under a fade draws, as it would be without the fade,
/// and how much of its alpha the fades left it when they last painted it:
/// a node's record of its colours, held by a fade ([`Faded`](super::Faded)).
/// The fade paints the node itself, and sees others' writes as it does.
#[derive(Clone, Debug)]
pub(crate) struct ColourTracks {
    /// How much of their alpha the fades left the colours when they last
    /// painted them.
    left: f32,
    /// The tick the fade last painted the colours at: a colour written
    /// since, of a component that is a colour and nothing else, is
    /// someone else's ([`Shape::Colour`]). For a copy, the tick the clone
    /// wrote it at, which wrote the copy's colours as the fade left the
    /// node's.
    ours: Tick,
    /// Each colour the node draws, sorted by component, in the order of
    /// [`Painted`], then by place in the component.
    tracks: Vec<Track>,
    /// Room for the colours listed anew, kept so that fading allocates
    /// nothing from frame to frame.
    spare: Vec<Track>,
}

impl ColourTracks {
    /// Dims each of the node's colours to `left` of its alpha as it would
    /// be without the fade, at the tick `now`.
    #[inline]
    pub(super) fn fade(&mut self, left: f32, node: &mut PaintedItem, now: Tick) {
        let mut listed = std::mem::take(&mut self.spare);
        listed.clear();
        let mut brush = Brush::new(
            Stroke::Fade(left),
            (self.left, self.ours, now),
            &self.tracks,
            &mut listed,
        );
        node.paint(&mut brush);
        match brush.kept() {
            Some(kept) => {
                self.tracks.truncate(kept);
                self.spare = listed;
            }
            None => self.spare = std::mem::replace(&mut self.tracks, listed),
        }
        self.left = left;
        self.ours = now;
    }

    /// Sees the fade's own dimming through in `outline`, a write to the
    /// node's outline recorded as it was found, which the fade may have
    /// dimmed: a colour as the fade left the outline is the one it dims
    /// from, as the fade itself takes a colour found so ([`Shape::Fixed`]).
    /// A ring's field written under a fade is so recorded with the ring's
    /// own colour, not with the fade's dimming of it.
    pub(super) fn see_through(&self, outline: &mut Outline) {
        let track = self
            .tracks
            .iter()
            .find(|t| (t.component, t.slot) == (OUTLINE, 0));
        if let Some(track) = track
            && dim(track.base, self.left) == outline.color
        {
            outline.color = track.base;
        }
    }

    /// Puts each of the node's colours back as it would be without the
    /// fade, at the tick `now`, but for those written since the fade last
    /// painted them.
    fn put_back_now(&self, node: &mut PaintedItem, now: Tick) {
        let mut unlisted = Vec::new();
        let mut brush = Brush::new(
            Stroke::PutBack,
            (self.left, self.ours, now),
            &self.tracks,
            &mut unlisted,
        );
        node.paint(&mut brush);
    }
}

/// The colours of every node, to put them back from a command
/// ([`ColourTracks::put_back`]), where no system's query reaches them;
/// and a ring's outline held at the ring, which they are put back through.
#[derive(Resource)]
struct Painting(QueryState<(Painted, Option<&'static mut Held<Outline>>)>);

impl FromWorld for Painting {
    fn from_world(world: &mut World) -> Self {
        Painting(QueryState::new(world))
    }
}

impl Thing for ColourTracks {
    type Kind = Self;
}

/// The fade paints a node it holds itself, and sees there what others
/// wrote ([`super::fade`]): a node is held as it is painted, and nothing
/// watches it but the fade.
impl Kind for ColourTracks {
    fn watch(app: &mut App) {
        app.init_resource::<Painting>();
        macro_rules! stand_ins {
            ($($colours:ty),*) => {$(
                app.add_observer(stand_on::<$colours>)
                    .add_observer(stand_off::<$colours>);
            )*};
        }
        stand_ins!(
            BackgroundColor,
            OuterColor,
            BorderColor,
            Outline,
            BackgroundGradient,
            BorderGradient,
            BoxShadow,
            ImageNode,
            TextColor,
            TextShadow,
            TextBackgroundColor,
            StrikethroughColor,
            UnderlineColor,
            TextCursorStyle,
            InlineImage
        );
    }

    /// No colour yet: the fade lists them as it first paints the node.
    fn record(world: &World, _node: Entity) -> Self {
        ColourTracks {
            left: 1.0,
            ours: world.read_change_tick(),
            tracks: Vec::new(),
            spare: Vec::new(),
        }
    }

    /// The fade paints the node: only the stand-ins of its colours go on
    /// ([`OwnColours`]).
    fn hold(node: &mut EntityWorldMut) -> Result<(), Gone> {
        stand_for_colours(node)
    }

    /// Puts the colours back as the last fade lets go, as
    /// [`super::fade`] paints them: a ring's through its hold, which sees
    /// the ring's write made since, and takes the colours put back for
    /// the kit's own.
    fn put_back(self, node: &mut EntityWorldMut) -> Result<(), Gone> {
        unstand_colours(node)?;
        let entity = node.id();
        node.world_scope(|world| {
            let now = world.change_tick();
            world.resource_scope(|world, mut painting: Mut<Painting>| {
                let Ok((mut painted, ring)) = painting.0.get_mut(world, entity) else {
                    return;
                };
                let Some(mut ring) = ring else {
                    self.put_back_now(&mut painted, now);
                    return;
                };
                // No one reads a record's change: only the outline's is marked.
                ring.bypass_change_detection().write_over(
                    &mut painted,
                    PaintedItem::outline,
                    |painted, written| {
                        if let Some(written) = written {
                            self.see_through(written);
                        }
                        self.put_back_now(painted, now);
                    },
                );
            });
        });
        Ok(())
    }

    /// Only the stand-ins of its colours, which a move takes with the
    /// record, are put back ([`OwnColours`]).
    fn hold_again(node: &mut EntityWorldMut) -> Result<(), Gone> {
        stand_for_colours(node)
    }

    /// A colour written since the fade last painted it, of a component
    /// that is a colour and nothing else, is someone else's, which the
    /// copy has as the node does: the fade lists it anew as it finds it.
    /// Every other is told by its value ([`Shape`]).
    fn look(node: &mut EntityWorldMut) {
        let now = node.world().read_change_tick();
        let Some(ours) = node
            .get::<Record<Self>>()
            .and_then(Record::held)
            .map(|held| held.ours)
        else {
            return;
        };
        let changed = |component: u8| match component {
            BACKGROUND => changed_since::<BackgroundColor>(node, ours, now),
            OUTER => changed_since::<OuterColor>(node, ours, now),
            TEXT => changed_since::<TextColor>(node, ours, now),
            TEXT_BACKGROUND => changed_since::<TextBackgroundColor>(node, ours, now),
            STRIKETHROUGH => changed_since::<StrikethroughColor>(node, ours, now),
            UNDERLINE => changed_since::<UnderlineColor>(node, ours, now),
            _ => false,
        };
        let written: Vec<u8> = COLOURS.into_iter().filter(|&c| changed(c)).collect();
        if written.is_empty() {
            return;
        }
        if let Some(mut record) = node.get_mut::<Record<Self>>()
            && let Some(held) = record.held_mut()
        {
            held.tracks.retain(|t| !written.contains(&t.component));
        }
    }

    /// The colours of the copy are those the clone wrote, at `landed`, as
    /// the fade left the copied node's, and the node's own where it wrote
    /// none, as the node's fade left them: each is tracked as the fade
    /// that left it says it would be without it. On a node a fade holds,
    /// the colours the clone wrote are dimmed as far as the node's own
    /// are, before anyone sees them, so that the node's fade goes on from
    /// there for them all ([`ColourTracks::merge`]).
    fn landing(copy: &mut Copied<Self>, world: &mut DeferredWorld, node: Entity) {
        copy.of = ColourTracks::merge(copy, world, node);
    }

    fn copied(copy: Copied<Self>, _world: &World, _node: Entity) -> Option<Self> {
        Some(copy.of)
    }
}

impl ColourTracks {
    /// What the record of `node`, a copy landing there, keeps of its
    /// colours ([`Kind::landing`]): the colours of the components the
    /// clone wrote, at the copy's tick, as the copied node's record keeps
    /// them, and of the rest as the node's own does, all at the node's
    /// fade's alpha if a fade held the node, or else the copied node's.
    /// The colours the clone wrote are dimmed there, past change detection:
    /// the clone marked them as written already.
    fn merge(copy: &Copied<Self>, world: &mut DeferredWorld, node: Entity) -> Self {
        let left = if copy.held {
            copy.before.left
        } else {
            copy.of.left
        };
        let mut wrote = 0u32;
        let recolour =
            |component: u8, slot: u32, colour: &mut Color| {
                let was = copy.of.left;
                if let Some(track) = copy.of.tracks.iter().find(|t| {
                    (t.component, t.slot) == (component, slot) && dim(t.base, was) == *colour
                }) {
                    *colour = dim(track.base, left);
                }
            };
        let landed = copy.landed;
        let r = &mut (recolour, &mut wrote);
        macro_rules! recolour {
            ($($colours:ty),*) => {$(
                recolour_written::<$colours>(world, node, landed, r);
            )*};
        }
        recolour!(
            BackgroundColor,
            OuterColor,
            BorderColor,
            Outline,
            BackgroundGradient,
            BorderGradient,
            BoxShadow,
            ImageNode,
            TextColor,
            TextShadow,
            TextBackgroundColor,
            StrikethroughColor,
            UnderlineColor,
            TextCursorStyle,
            InlineImage
        );
        let written = |t: &&Track| wrote & (1 << t.component) != 0;
        let mut tracks: Vec<Track> = copy.of.tracks.iter().filter(written).copied().collect();
        if copy.held {
            tracks.extend(copy.before.tracks.iter().filter(|t| !written(t)));
            tracks.sort_by_key(|t| (t.component, t.slot));
        }
        ColourTracks {
            left,
            ours: landed,
            tracks,
            spare: Vec::new(),
        }
    }
}

/// Hands each colour of `node`'s `C` to `recolour`, with its component's
/// number and its place, if the clone wrote it at `landed`, past change
/// detection, and marks it in `wrote`.
fn recolour_written<C: Colours>(
    world: &mut DeferredWorld,
    node: Entity,
    landed: Tick,
    (recolour, wrote): &mut (impl FnMut(u8, u32, &mut Color), &mut u32),
) {
    let Some(mut found) = world.get_mut::<C>(node) else {
        return;
    };
    if found.last_changed() != landed {
        return;
    }
    **wrote |= 1 << C::NUMBER;
    let mut slot = 0;
    found.bypass_change_detection().each(|colour| {
        recolour(C::NUMBER, slot, colour);
        slot += 1;
    });
}

/// A faded node's stand-in, to Bevy's entity cloning, for its `C`, as the
/// fade's record of it keeps it ([`ColourTracks`]): on the node while a
/// fade holds it and it has `C`, and never without `C`. A clone that keeps
/// what the node it lands on has (Bevy's `InsertMode::Keep`) writes no
/// record over a faded node's, so it lands on no record ([`Kind::landing`])
/// for the colours it writes there, of each component the node lacks, as
/// the copied node's fade dimmed them; and Bevy gives a clone behaviour no
/// insert mode (`ComponentCloneCtx`). The stand-in, which the clone skips
/// onto a node that has `C`, is copied exactly when `C` is written, and
/// has the node's fade dim them as it dims the node's own, from the
/// colours the copied node's record keeps ([`own_colours_copied`]). It
/// writes nothing of itself.
pub(crate) struct OwnColours<C>(PhantomData<C>);

impl<C: Colours> Component for OwnColours<C> {
    const STORAGE_TYPE: StorageType = StorageType::SparseSet;
    type Mutability = Immutable;

    fn clone_behavior() -> ComponentCloneBehavior {
        ComponentCloneBehavior::Custom(own_colours_copied::<C>)
    }
}

/// Puts on `node`, held by a fade, the stand-in of each colour component
/// it has ([`OwnColours`]).
fn stand_for_colours(node: &mut EntityWorldMut) -> Result<(), Gone> {
    if !node
        .get::<Record<ColourTracks>>()
        .is_some_and(|r| r.held().is_some())
    {
        return Ok(());
    }
    macro_rules! stand {
        ($($colours:ty),*) => {$(
            if node.contains::<$colours>() && !node.contains::<OwnColours<$colours>>() {
                node.insert(OwnColours::<$colours>(PhantomData));
                there(node)?;
            }
        )*};
    }
    stand!(
        BackgroundColor,
        OuterColor,
        BorderColor,
        Outline,
        BackgroundGradient,
        BorderGradient,
        BoxShadow,
        ImageNode,
        TextColor,
        TextShadow,
        TextBackgroundColor,
        StrikethroughColor,
        UnderlineColor,
        TextCursorStyle,
        InlineImage
    );
    Ok(())
}

/// Takes the stand-ins of `node`'s colours off it ([`OwnColours`]).
fn unstand_colours(node: &mut EntityWorldMut) -> Result<(), Gone> {
    macro_rules! unstand {
        ($($colours:ty),*) => {$(
            if node.contains::<OwnColours<$colours>>() {
                node.remove::<OwnColours<$colours>>();
                there(node)?;
            }
        )*};
    }
    unstand!(
        BackgroundColor,
        OuterColor,
        BorderColor,
        Outline,
        BackgroundGradient,
        BorderGradient,
        BoxShadow,
        ImageNode,
        TextColor,
        TextShadow,
        TextBackgroundColor,
        StrikethroughColor,
        UnderlineColor,
        TextCursorStyle,
        InlineImage
    );
    Ok(())
}

/// Puts `C`'s stand-in ([`OwnColours`]) on a faded node given `C`, at the
/// command flush after.
fn stand_on<C: Colours>(
    insert: On<Insert<C>>,
    nodes: Query<&Record<ColourTracks>, Without<OwnColours<C>>>,
    mut commands: Commands,
) {
    let entity = insert.entity;
    if nodes
        .get(entity)
        .is_ok_and(|record| record.held().is_some())
    {
        commands.queue(move |world: &mut World| {
            if let Ok(mut node) = world.get_entity_mut(entity) {
                let _gone = stand_for_colours(&mut node);
            }
        });
    }
}

/// Takes `C`'s stand-in ([`OwnColours`]) off a node whose `C` is taken
/// off, at the command flush after, unless it has another.
fn stand_off<C: Colours>(
    remove: On<Remove<C>>,
    stands: Query<(), With<OwnColours<C>>>,
    mut commands: Commands,
) {
    let entity = remove.entity;
    if stands.contains(entity) {
        commands.queue(move |world: &mut World| {
            if let Ok(mut node) = world.get_entity_mut(entity)
                && !node.contains::<C>()
            {
                node.remove::<OwnColours<C>>();
            }
        });
    }
}

/// How Bevy's entity cloning copies `C`'s stand-in ([`OwnColours`]): it
/// writes none, and, onto a faded node whose record the clone left alone,
/// has the `C` the clone writes there, which the node lacked, dimmed as
/// the node's fade dims its own, from the colours the copied node's record
/// keeps of it, at the command flush the clone makes ([`adopt`]).
fn own_colours_copied<C: Colours>(_own: &SourceComponent, ctx: &mut ComponentCloneCtx) {
    let (node, copy) = (ctx.source(), ctx.target());
    ctx.queue_deferred(move |world: &mut World, _: &mut dyn EntityMapper| {
        let Some(game) = stand_in_copied::<ColourTracks>(world, node, copy) else {
            return;
        };
        world.commands().queue(move |world: &mut World| {
            if let Ok(mut node) = world.get_entity_mut(copy) {
                adopt::<C>(&mut node, &game);
            }
        });
    });
}

/// Has `node`'s fade take its `C`, which a clone wrote there just now from
/// a node whose record keeps it as `game`, as the node's own: each colour
/// the clone wrote as `game` says that node's fade left it is dimmed as
/// far as the node's own, past change detection, and tracked as `game`
/// says it would be without the fade. Every write to the node the fade
/// hasn't seen is seen first ([`Kind::look`]), so that the fade can take
/// the clone's tick for its own.
fn adopt<C: Colours>(node: &mut EntityWorldMut, game: &ColourTracks) {
    ColourTracks::look(node);
    let Some(left) = node
        .get::<Record<ColourTracks>>()
        .and_then(Record::held)
        .map(|held| held.left)
    else {
        return;
    };
    let Some(mut found) = node.get_mut::<C>() else {
        return;
    };
    let written = found.last_changed();
    let mut tracks = Vec::new();
    let mut slot = 0;
    found.bypass_change_detection().each(|colour| {
        if let Some(track) = game.tracks.iter().find(|t| {
            (t.component, t.slot) == (C::NUMBER, slot) && dim(t.base, game.left) == *colour
        }) {
            *colour = dim(track.base, left);
            tracks.push(*track);
        }
        slot += 1;
    });
    if let Some(mut record) = node.get_mut::<Record<ColourTracks>>()
        && let Some(held) = record.held_mut()
    {
        held.tracks.retain(|t| t.component != C::NUMBER);
        held.tracks.extend(tracks);
        held.tracks.sort_by_key(|t| (t.component, t.slot));
        held.ours = written;
    }
}

/// Whether `node`'s `T` was written since `ours`, at `now`.
fn changed_since<T: Component>(node: &EntityWorldMut, ours: Tick, now: Tick) -> bool {
    node.get_ref::<T>()
        .is_some_and(|found| found.last_changed().is_newer_than(ours, now))
}

/// The numbers of the components [`Painted`] goes over that are a colour
/// and nothing else ([`Shape::Colour`]), and of the outline.
const BACKGROUND: u8 = 1;
const OUTER: u8 = 2;
const OUTLINE: u8 = 4;
const TEXT: u8 = 9;
const TEXT_BACKGROUND: u8 = 11;
const STRIKETHROUGH: u8 = 12;
const UNDERLINE: u8 = 13;
const COLOURS: [u8; 6] = [
    BACKGROUND,
    OUTER,
    TEXT,
    TEXT_BACKGROUND,
    STRIKETHROUGH,
    UNDERLINE,
];

/// A colour being faded: what it would be without the fade. Each colour
/// is tracked on its own, so a write to one leaves the others as the fade
/// has them. A colour someone else wrote, such as a kit's look easing to
/// another look, is the colour faded from then on, so the fade fades
/// whatever the node would show, and nothing paints it back. It is told
/// from the fade's own by its component's change tick where the component
/// is a colour and nothing else ([`Shape::Colour`]), and elsewhere by
/// being found other than the fade left it. A clear colour is tracked
/// too: a fade that is over leaves every colour clear, and only its place
/// tells it from one that was clear before.
#[derive(Clone, Copy, Debug)]
struct Track {
    /// Which of the components in [`Painted`] draws it.
    component: u8,
    /// Which of the component's colours it is.
    slot: u32,
    base: Color,
}

/// `colour` with `left` of its alpha.
fn dim(colour: Color, left: f32) -> Color {
    colour.with_alpha(colour.alpha() * left)
}

/// The colours Bevy's UI draws from a component.
trait Colours: Component<Mutability = Mutable> {
    /// What a write to the component says of its colours.
    const SHAPE: Shape;

    /// Its number, as [`PaintedItem::paint`] numbers it.
    const NUMBER: u8;

    /// Hands each of them to `paint`, in an order that holds while the
    /// component keeps its shape.
    fn each(&mut self, paint: impl FnMut(&mut Color));
}

/// What a write to a component says of its colours, which tells a colour
/// someone else wrote from one the fade left.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// The component is a colour and nothing else: marked as changed by
    /// anyone but the fade, its colour was written, whatever it is, even
    /// just as the fade showed it.
    Colour,
    /// The component holds more than one colour, or more than a colour
    /// (a ring's width, an image's crop), each colour always in its place:
    /// a write may be to any of it, so only a colour found other than the
    /// fade left it was written.
    Fixed,
    /// The component holds a list of colours (shadows, stops), which move
    /// when one before them is taken away or put in: a colour found other
    /// than the fade left it may be one of the others, moved, and is
    /// looked for among them by what the fade left it as.
    Moving,
}

/// What a [`Brush`] does to each colour.
#[derive(Clone, Copy)]
enum Stroke {
    /// Dims it to this much of its alpha.
    Fade(f32),
    /// Puts it back as it would be without the fade.
    PutBack,
}

/// Goes over a node's colours, component by component in the order of
/// [`Painted`], and fades each, or puts it back. While every colour stands
/// as the fade left it, as from frame to frame of a fade no one else
/// paints over, the colours found are kept as they are; the first that
/// doesn't sets the brush to list them anew.
struct Brush<'a> {
    stroke: Stroke,
    /// How much of their alpha the fades left the colours when they last
    /// painted the node.
    was: f32,
    /// The tick they last painted it at.
    ours: Tick,
    /// The tick it is painted at.
    now: Tick,
    /// The node's colours as the fade last found them, sorted by
    /// component and place.
    found: &'a [Track],
    /// Whether they still stand: if so, the colours found now are those
    /// in `found` before `next`, and `listed` is empty. A brush that puts
    /// colours back keeps them all, since it lists none.
    keep: bool,
    /// The node's colours as found now, once they are listed anew.
    listed: &'a mut Vec<Track>,
    component: u8,
    /// Which of the component's colours comes next.
    slot: u32,
    /// Whether someone else wrote the component's colour since the fade
    /// last painted it: known only of a component that is a colour.
    written: bool,
    /// Whether the component's colours can move ([`Shape::Moving`]).
    moves: bool,
    /// Where the colour to come, or the next after it, is in `found`.
    next: usize,
}

impl<'a> Brush<'a> {
    /// A brush of `stroke` for colours last painted at `was` of their
    /// alpha, at the tick `ours`, painting at the tick `now`.
    fn new(
        stroke: Stroke,
        (was, ours, now): (f32, Tick, Tick),
        found: &'a [Track],
        listed: &'a mut Vec<Track>,
    ) -> Self {
        debug_assert!(
            found.is_sorted_by_key(|t| (t.component, t.slot)),
            "tracks out of order: {found:?}"
        );
        Brush {
            stroke,
            was,
            ours,
            now,
            found,
            keep: true,
            listed,
            component: 0,
            slot: 0,
            written: false,
            moves: false,
            next: 0,
        }
    }

    /// How many of the colours found still stand, if they all do but for
    /// any after them.
    fn kept(&self) -> Option<usize> {
        self.keep.then_some(self.next)
    }

    /// Paints the next component in [`Painted`], if the node has it, and
    /// says whether that changed it. A component the node lacks takes its
    /// number all the same, so that each keeps its own.
    #[inline(always)]
    fn component(&mut self, canvas: Option<&mut impl Canvas>) -> bool {
        self.component += 1;
        self.slot = 0;
        self.written = false;
        self.moves = false;
        canvas.is_some_and(|canvas| canvas.paint(self))
    }

    /// Fades `colour`, or puts it back, and says whether that changed it.
    /// Inlined: called for each colour of each node, a call would cost more
    /// than the work does when the colour stands as the fade left it, as
    /// nearly every one does from frame to frame of a fade.
    #[inline(always)]
    fn stroke(&mut self, colour: &mut Color) -> bool {
        let key = (self.component, self.slot);
        self.slot += 1;
        let (was, written) = (self.was, self.written);
        let in_place = self
            .found
            .get(self.next)
            .filter(|t| !written && (t.component, t.slot) == key && dim(t.base, was) == *colour);
        let found = match in_place {
            Some(t) => {
                self.next += 1;
                Some(t.base)
            }
            None => self.moved(key, *colour),
        };
        let to = match (self.stroke, found) {
            (Stroke::Fade(left), found) => {
                let base = found.unwrap_or(*colour);
                if found.is_none() {
                    // A colour the fade has not seen: listed anew.
                    self.renew();
                }
                if !self.keep {
                    let (component, slot) = key;
                    self.listed.push(Track {
                        component,
                        slot,
                        base,
                    });
                }
                dim(base, left)
            }
            (Stroke::PutBack, Some(base)) => base,
            (Stroke::PutBack, None) => return false,
        };
        let changed = *colour != to;
        *colour = to;
        changed
    }

    /// What `colour`, the colour of the component and place `key`, would
    /// be without the fade, if it was not found in its place as the fade
    /// left it: none if it was written, or if its component's colours
    /// never move; or else the one of the component's colours the fade
    /// left as `colour`, moved, as a shadow is when one before it is taken
    /// away. The colours found that it passes over, gone or written since,
    /// and one it finds moved, set the brush to list the colours anew. In
    /// a component of [`Shape::Moving`], a colour someone else writes just
    /// as the fade left another is taken for that one: nothing tells them
    /// apart.
    #[cold]
    #[inline(never)]
    fn moved(&mut self, key: (u8, u32), colour: Color) -> Option<Color> {
        // Colours no longer there, of a component the node no longer has
        // or that has fewer colours, and the colour in this place, which
        // someone else has written.
        while self
            .found
            .get(self.next)
            .is_some_and(|t| (t.component, t.slot) <= key)
        {
            self.renew();
            self.next += 1;
        }
        // A written colour is in a component of `Shape::Colour`, which
        // doesn't move.
        if !self.moves {
            return None;
        }
        let was = self.was;
        let own = self.found.partition_point(|t| t.component < key.0);
        let base = self.found[own..]
            .iter()
            .take_while(|t| t.component == key.0)
            .find(|t| dim(t.base, was) == colour)
            .map(|t| t.base);
        if base.is_some() {
            self.renew();
        }
        base
    }

    /// Lists the colours anew, starting with those found so far. A brush
    /// that puts colours back lists none.
    fn renew(&mut self) {
        if self.keep && matches!(self.stroke, Stroke::Fade(_)) {
            self.keep = false;
            self.listed.extend_from_slice(&self.found[..self.next]);
        }
    }
}

/// A component a [`Brush`] goes over. Its `paint` is inlined into
/// [`fade`](super::fade)'s loop: called, once for each of the components
/// every node might have, it would cost a fading screen more than the
/// painting does (`fading/*` in the benches).
trait Canvas {
    /// Fades each of its colours, or puts it back, and says whether that
    /// changed any.
    fn paint(&mut self, brush: &mut Brush) -> bool;
}

/// A component is written past change detection, and marked as changed
/// only if a colour is, so that a fade that has finished writes nothing.
/// One marked since the fade last painted it is someone else's: the
/// fade's own marks are made at that tick.
impl<T: Colours> Canvas for Mut<'_, T> {
    #[inline(always)]
    fn paint(&mut self, brush: &mut Brush) -> bool {
        brush.written =
            T::SHAPE == Shape::Colour && self.last_changed().is_newer_than(brush.ours, brush.now);
        brush.moves = T::SHAPE == Shape::Moving;
        let mut changed = false;
        self.bypass_change_detection()
            .each(|colour| changed |= brush.stroke(colour));
        if changed {
            self.set_changed();
        }
        changed
    }
}

/// An image is tinted without laying the screen out again. It is of
/// [`Shape::Fixed`]: a change to its crop or texture marks it as one to
/// its tint does, and Bevy marks its size when it measures it again.
impl Canvas for ImageRedrawItem<'_, '_> {
    #[inline(always)]
    fn paint(&mut self, brush: &mut Brush) -> bool {
        let mut colour = self.color;
        let changed = brush.stroke(&mut colour);
        self.tint(colour);
        changed
    }
}

/// Every component whose colours Bevy's UI draws. A component listed here,
/// and painted in [`PaintedItem::paint`], with its [`Colours`], is faded,
/// and put back, like every other.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Painted {
    background: Option<&'static mut BackgroundColor>,
    outer: Option<&'static mut OuterColor>,
    border: Option<&'static mut BorderColor>,
    outline: Option<&'static mut Outline>,
    background_gradient: Option<&'static mut BackgroundGradient>,
    border_gradient: Option<&'static mut BorderGradient>,
    shadow: Option<&'static mut BoxShadow>,
    image: Option<ImageRedraw>,
    text: Option<&'static mut TextColor>,
    text_shadow: Option<&'static mut TextShadow>,
    text_background: Option<&'static mut TextBackgroundColor>,
    strikethrough: Option<&'static mut StrikethroughColor>,
    underline: Option<&'static mut UnderlineColor>,
    cursor: Option<&'static mut TextCursorStyle>,
    inline_image: Option<&'static mut InlineImage>,
}

impl PaintedItem<'_, '_> {
    /// The node's outline, if it has one.
    pub(super) fn outline(&mut self) -> Option<Mut<'_, Outline>> {
        self.outline.as_mut().map(Mut::reborrow)
    }

    /// Goes over each component, always in this order, which numbers them.
    #[inline(always)]
    fn paint(&mut self, brush: &mut Brush) {
        brush.component(self.background.as_mut());
        debug_assert_eq!(brush.component, BACKGROUND, "the background's number");
        brush.component(self.outer.as_mut());
        debug_assert_eq!(brush.component, OUTER, "the outer colour's number");
        brush.component(self.border.as_mut());
        brush.component(self.outline.as_mut());
        debug_assert_eq!(brush.component, OUTLINE, "the outline's number");
        brush.component(self.background_gradient.as_mut());
        brush.component(self.border_gradient.as_mut());
        brush.component(self.shadow.as_mut());
        brush.component(self.image.as_mut());
        brush.component(self.text.as_mut());
        debug_assert_eq!(brush.component, TEXT, "the text's number");
        brush.component(self.text_shadow.as_mut());
        if brush.component(self.text_background.as_mut()) {
            // Bevy 0.20 draws a text again for a change to its
            // `TextColor`, but for one to its `TextBackgroundColor` only
            // on a span (`extract_uinode_changes` in bevy_ui_render): the
            // mark makes it draw the background as faded on a text whose
            // `TextColor` the fade leaves as it is, being clear. Look at
            // this again when Bevy is upgraded.
            if let Some(text) = &mut self.text {
                text.set_changed();
            }
        }
        debug_assert_eq!(brush.component, TEXT_BACKGROUND, "its number");
        brush.component(self.strikethrough.as_mut());
        debug_assert_eq!(brush.component, STRIKETHROUGH, "its number");
        brush.component(self.underline.as_mut());
        debug_assert_eq!(brush.component, UNDERLINE, "its number");
        brush.component(self.cursor.as_mut());
        brush.component(self.inline_image.as_mut());
    }
}

impl Colours for BackgroundColor {
    const SHAPE: Shape = Shape::Colour;
    const NUMBER: u8 = BACKGROUND;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for OuterColor {
    const SHAPE: Shape = Shape::Colour;
    const NUMBER: u8 = OUTER;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for BorderColor {
    const SHAPE: Shape = Shape::Fixed;
    const NUMBER: u8 = 3;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.top);
        paint(&mut self.right);
        paint(&mut self.bottom);
        paint(&mut self.left);
    }
}

impl Colours for Outline {
    const SHAPE: Shape = Shape::Fixed;
    const NUMBER: u8 = OUTLINE;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.color);
    }
}

/// Each stop of each gradient, gradient after gradient.
fn each_stop(gradients: &mut [Gradient], mut paint: impl FnMut(&mut Color)) {
    for gradient in gradients {
        match gradient {
            Gradient::Linear(g) => g.stops.iter_mut().for_each(|s| paint(&mut s.color)),
            Gradient::Radial(g) => g.stops.iter_mut().for_each(|s| paint(&mut s.color)),
            Gradient::Conic(g) => g.stops.iter_mut().for_each(|s| paint(&mut s.color)),
        }
    }
}

impl Colours for BackgroundGradient {
    const SHAPE: Shape = Shape::Moving;
    const NUMBER: u8 = 5;

    fn each(&mut self, paint: impl FnMut(&mut Color)) {
        each_stop(&mut self.0, paint);
    }
}

impl Colours for BorderGradient {
    const SHAPE: Shape = Shape::Moving;
    const NUMBER: u8 = 6;

    fn each(&mut self, paint: impl FnMut(&mut Color)) {
        each_stop(&mut self.0, paint);
    }
}

impl Colours for BoxShadow {
    const SHAPE: Shape = Shape::Moving;
    const NUMBER: u8 = 7;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        for shadow in &mut self.0 {
            paint(&mut shadow.color);
        }
    }
}

impl Colours for TextColor {
    const SHAPE: Shape = Shape::Colour;
    const NUMBER: u8 = TEXT;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for TextShadow {
    const SHAPE: Shape = Shape::Fixed;
    const NUMBER: u8 = 10;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.color);
    }
}

impl Colours for TextBackgroundColor {
    const SHAPE: Shape = Shape::Colour;
    const NUMBER: u8 = TEXT_BACKGROUND;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for StrikethroughColor {
    const SHAPE: Shape = Shape::Colour;
    const NUMBER: u8 = STRIKETHROUGH;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for UnderlineColor {
    const SHAPE: Shape = Shape::Colour;
    const NUMBER: u8 = UNDERLINE;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for TextCursorStyle {
    const SHAPE: Shape = Shape::Fixed;
    const NUMBER: u8 = 14;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.color);
        paint(&mut self.selection_color);
        paint(&mut self.unfocused_selection_color);
        if let Some(colour) = &mut self.selected_text_color {
            paint(colour);
        }
    }
}

/// Painted through [`ImageRedraw`], which tints an image without laying
/// it out again: only a copy's colours are written through this.
impl Colours for ImageNode {
    const SHAPE: Shape = Shape::Fixed;
    const NUMBER: u8 = 8;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.color);
    }
}

impl Colours for InlineImage {
    const SHAPE: Shape = Shape::Fixed;
    const NUMBER: u8 = 15;

    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.color);
    }
}
