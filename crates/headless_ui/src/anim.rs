//! Animations a widget plays once: a fade out.

use bevy::{
    ecs::component::Mutable,
    picking::Pickable,
    prelude::*,
    text::{StrikethroughColor, TextCursorStyle, UnderlineColor},
};

use crate::redraw::{ImageRedraw, ImageRedrawItem};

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
///   the colours of a [`TextCursorStyle`], and the tint of an
///   [`InlineImage`].
///
/// Not faded is what Bevy draws in colours no component holds: a
/// [`ViewportNode`]'s camera image, which it draws untinted, and a
/// `UiMaterial`'s own uniforms, which only the material knows.
///
/// - It fades the colours they would have without it, so a skin easing to
///   another look meanwhile fades too instead of showing through. Each
///   colour is its own: a write to one shadow, stop or side leaves the
///   others as the fade has them, and a colour the fade wrote is known as
///   its own even moved to another place in its component, as when a
///   shadow before it is taken away.
/// - What is spawned or moved under the node while it fades, or after it
///   has faded and stayed, fades with it; what is moved out from under it
///   is put back, as if the fade were taken away.
/// - A fade inside a fade multiplies: the inner node is as faint as both
///   make it.
/// - The node and everything under it take no pointer from the moment the
///   fade begins ([`Pickable::IGNORE`]), so nothing hovers or presses a
///   node on its way out, nor one left faded with [`AfterFade::Stay`].
/// - Inserting it again on a node already fading keeps the time it has
///   faded for, not how far it got: the new `seconds` and `then` apply to
///   that time, so the fade never starts over, but a longer `seconds`
///   lightens the node (a second's fade half way, lengthened to two, is a
///   quarter of the way), a shorter one darkens it, and one lengthened
///   past its end, even after it ended, picks up from there.
/// - Removing it puts the node back: its colours unfaded, and on the
///   pointer as it was.
///
/// Once a fade that stays is over, it writes nothing more unless something
/// else repaints the node.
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

/// A node under a fade: what to put back when the fade is taken away, and
/// each colour it draws as it would be without the fade.
#[derive(Component, Debug)]
struct Faded {
    /// Whether the node took the pointer before the fade.
    pickable: Option<Pickable>,
    /// How much of their alpha the fades left the colours when they last
    /// painted them.
    left: f32,
    /// Each colour the node draws, in the order [`Painted`] lists them.
    colours: Vec<Track>,
    /// Room for the colours listed anew, kept so that fading allocates
    /// nothing from frame to frame.
    spare: Vec<Track>,
}

impl Faded {
    fn new(pickable: Option<Pickable>) -> Self {
        Faded {
            pickable,
            left: 1.0,
            colours: Vec::new(),
            spare: Vec::new(),
        }
    }
}

/// A colour being faded: what it would be without the fade. Each colour
/// is tracked on its own, so a write to one leaves the others as the fade
/// has them. A colour found other than the fade left it was written by
/// someone else, such as a kit's look easing to another look: that is the
/// colour faded from then on, so the fade fades whatever the node would
/// show, and nothing paints it back. A clear colour is tracked too: a fade
/// that is over leaves every colour clear, and only its place tells it
/// from one that was clear before.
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
    /// Hands each of them to `paint`, in an order that holds while the
    /// component keeps its shape.
    fn each(&mut self, paint: impl FnMut(&mut Color));
}

/// Goes over a node's colours, component by component in the order of
/// [`Painted`], and fades each, or puts it back. While every colour stands
/// as the fade left it, as from frame to frame of a fade no one else
/// paints over, the colours found are kept as they are; the first that
/// doesn't sets the brush to list them anew.
struct Brush<'a> {
    /// How much of their alpha the fades around the node leave, or `None`
    /// where no fade is left, to put the colours back.
    left: Option<f32>,
    /// How much they left when they last painted the node.
    was: f32,
    /// The node's colours as the fade last found them, in the order it
    /// paints them.
    found: &'a [Track],
    /// Whether they still stand: if so, the colours found now are those
    /// in `found` before `next`, and `listed` is empty.
    keep: bool,
    /// The node's colours as found now, once they are listed anew.
    listed: &'a mut Vec<Track>,
    component: u8,
    /// Which of the component's colours comes next.
    slot: u32,
    /// Where the colour to come, or the next after it, is in `found`.
    next: usize,
}

impl<'a> Brush<'a> {
    fn new(left: Option<f32>, faded: &'a Faded, listed: &'a mut Vec<Track>) -> Self {
        Brush {
            left,
            was: faded.left,
            found: &faded.colours,
            keep: true,
            listed,
            component: 0,
            slot: 0,
            next: 0,
        }
    }

    /// How many of the colours found still stand, if they all do but for
    /// any after them.
    fn kept(&self) -> Option<usize> {
        self.keep.then_some(self.next)
    }

    /// Moves on to the next component.
    fn next_component(&mut self) {
        self.component += 1;
        self.slot = 0;
    }

    /// Fades `colour`, or puts it back, and says whether that changed it.
    /// Inlined: called for each colour of each node, a call would cost more
    /// than the work does when the colour stands as the fade left it, as
    /// nearly every one does from frame to frame of a fade.
    #[inline(always)]
    fn stroke(&mut self, colour: &mut Color) -> bool {
        let key = (self.component, self.slot);
        self.slot += 1;
        let was = self.was;
        let in_place = self
            .found
            .get(self.next)
            .filter(|t| (t.component, t.slot) == key && dim(t.base, was) == *colour);
        let found = match in_place {
            Some(t) => {
                self.next += 1;
                Some(t.base)
            }
            None => self.moved(key, *colour),
        };
        let to = match (self.left, found) {
            (Some(left), found) => {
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
            (None, Some(base)) => base,
            (None, None) => return false,
        };
        let changed = *colour != to;
        *colour = to;
        changed
    }

    /// What `colour`, the colour of the component and place `key`, would
    /// be without the fade, if it was not found in its place as the fade
    /// left it: the one of the component's colours the fade left as
    /// `colour`, moved, as a shadow is when one before it is taken away.
    /// The colours found that it passes over, gone or written since, and
    /// one it finds moved, set the brush to list the colours anew. A
    /// colour someone else writes just as the fade left one is taken for
    /// the fade's: no one can tell them apart.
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

    /// Lists the colours anew, starting with those found so far.
    fn renew(&mut self) {
        if self.keep {
            self.keep = false;
            self.listed.extend_from_slice(&self.found[..self.next]);
        }
    }
}

/// What a [`Brush`] goes over: a component's colours, or several
/// components'. Each `paint` is inlined into [`fade`]'s loop: called, once
/// for each of the components every node might have, they would cost a
/// fading screen more than the painting does (`fading/*` in the benches).
trait Canvas {
    fn paint(&mut self, brush: &mut Brush);
}

/// A component is written past change detection, and marked as changed
/// only if a colour is, so that a fade that has finished writes nothing.
impl<T: Colours> Canvas for Mut<'_, T> {
    #[inline(always)]
    fn paint(&mut self, brush: &mut Brush) {
        let mut changed = false;
        self.bypass_change_detection()
            .each(|colour| changed |= brush.stroke(colour));
        if changed {
            self.set_changed();
        }
    }
}

/// An image is tinted without laying the screen out again.
impl Canvas for ImageRedrawItem<'_, '_> {
    #[inline(always)]
    fn paint(&mut self, brush: &mut Brush) {
        let mut colour = self.color;
        brush.stroke(&mut colour);
        self.tint(colour);
    }
}

impl<C: Canvas> Canvas for Option<C> {
    #[inline(always)]
    fn paint(&mut self, brush: &mut Brush) {
        if let Some(canvas) = self {
            canvas.paint(brush);
        }
    }
}

/// Two groups of components, one after the other: more than a query takes
/// in one.
impl<A: Canvas, B: Canvas> Canvas for (A, B) {
    #[inline(always)]
    fn paint(&mut self, brush: &mut Brush) {
        self.0.paint(brush);
        self.1.paint(brush);
    }
}

/// Components one after another, each one a component to the brush,
/// whether the node has it or not, so that each keeps its number.
macro_rules! canvas_tuple {
    ($($c:ident),*) => {
        impl<$($c: Canvas),*> Canvas for ($($c,)*) {
            #[allow(non_snake_case)]
            #[inline(always)]
    fn paint(&mut self, brush: &mut Brush) {
                let ($($c,)*) = self;
                $(
                    brush.next_component();
                    $c.paint(brush);
                )*
            }
        }
    };
}

canvas_tuple!(A, B, C, D, E, F, G);
canvas_tuple!(A, B, C, D, E, F, G, H);

/// The fade systems that adopt and dim, in [`Last`]: after everything
/// `Update` and `PostUpdate` spawn, move or colour, so that the colours a
/// fade dims are dimmed in the frame that draws them, however late in it
/// a node came under a fade or was given a colour. Bevy's UI and text read
/// those colours only to draw them, so dimming them last costs no frame.
/// A system that reads one under a fade after `Update`, as bevy_feathers'
/// themed icons read their `TextColor` in `PostUpdate`, gets it as it
/// stands then: as the fade dimmed it the frame before, or undimmed if it
/// was written since. A system of your own that colours nodes in `Last`
/// runs before them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FadeSystems;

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
        app.register_type::<FadeOut>()
            .add_observer(start_fade)
            .add_observer(stop_fade)
            .add_systems(Update, tick_fades)
            .add_systems(Last, (adopt_newcomers, fade).chain().in_set(FadeSystems));
    }

    fn is_unique(&self) -> bool {
        false
    }
}

/// Marks `entity` and everything under it as fading, and takes them off
/// the pointer. A node already under another fade keeps what it had.
fn mark_faded(
    entity: Entity,
    children: &Query<&Children>,
    pickables: &Query<Option<&Pickable>, Without<Faded>>,
    commands: &mut Commands,
) {
    for entity in std::iter::once(entity).chain(children.iter_descendants(entity)) {
        if let Ok(pickable) = pickables.get(entity) {
            commands
                .entity(entity)
                .try_insert((Faded::new(pickable.copied()), Pickable::IGNORE));
        }
    }
}

fn start_fade(
    add: On<Add<FadeOut>>,
    children: Query<&Children>,
    pickables: Query<Option<&Pickable>, Without<Faded>>,
    mut commands: Commands,
) {
    commands.entity(add.entity).try_insert(Fading::default());
    mark_faded(add.entity, &children, &pickables, &mut commands);
}

fn stop_fade(remove: On<Remove<FadeOut>>, mut commands: Commands) {
    commands.entity(remove.entity).try_remove::<Fading>();
}

/// Marks what has just been put under a fading node as fading too, whether
/// spawned there or moved there from elsewhere. What is moved out from
/// under a fade is put back by [`fade`], which finds no fade around it.
fn adopt_newcomers(
    newcomers: Query<Entity, (Changed<ChildOf>, Without<Faded>)>,
    parents: Query<&ChildOf>,
    fades: Query<(), With<FadeOut>>,
    children: Query<&Children>,
    pickables: Query<Option<&Pickable>, Without<Faded>>,
    mut commands: Commands,
) {
    for entity in &newcomers {
        if parents.iter_ancestors(entity).any(|e| fades.contains(e)) {
            mark_faded(entity, &children, &pickables, &mut commands);
        }
    }
}

/// Every component whose colours Bevy's UI draws, in the order a [`Brush`]
/// goes over them. A component listed here, with its [`Colours`], is
/// faded, and put back, like every other.
type Painted = (
    (
        Option<&'static mut BackgroundColor>,
        Option<&'static mut OuterColor>,
        Option<&'static mut BorderColor>,
        Option<&'static mut Outline>,
        Option<&'static mut BackgroundGradient>,
        Option<&'static mut BorderGradient>,
        Option<&'static mut BoxShadow>,
        Option<ImageRedraw>,
    ),
    (
        Option<&'static mut TextColor>,
        Option<&'static mut TextShadow>,
        Option<&'static mut TextBackgroundColor>,
        Option<&'static mut StrikethroughColor>,
        Option<&'static mut UnderlineColor>,
        Option<&'static mut TextCursorStyle>,
        Option<&'static mut InlineImage>,
    ),
);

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
fn fade(
    roots: Query<(&FadeOut, &Fading)>,
    mut nodes: Query<(Entity, &mut Faded, Painted)>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    for (entity, mut faded, mut canvas) in &mut nodes {
        // Every fade around the node, its own included, takes its share.
        let left = std::iter::once(entity)
            .chain(parents.iter_ancestors(entity))
            .filter_map(|e| roots.get(e).ok())
            .map(|(fade, fading)| fade.left(fading.elapsed))
            .reduce(|a, b| a * b);
        let faded = &mut *faded;
        let mut listed = std::mem::take(&mut faded.spare);
        listed.clear();
        let mut brush = Brush::new(left, faded, &mut listed);
        canvas.paint(&mut brush);
        let kept = brush.kept();
        if let Some(left) = left {
            faded.left = left;
            match kept {
                Some(kept) => {
                    faded.colours.truncate(kept);
                    faded.spare = listed;
                }
                None => faded.spare = std::mem::replace(&mut faded.colours, listed),
            }
            continue;
        }
        // The fade has been taken away: the colours are put back, and so
        // is how the node took the pointer.
        let mut node = commands.entity(entity);
        node.remove::<Faded>();
        match faded.pickable {
            Some(pickable) => node.insert(pickable),
            None => node.remove::<Pickable>(),
        };
    }
}

impl Colours for BackgroundColor {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for OuterColor {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for BorderColor {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.top);
        paint(&mut self.right);
        paint(&mut self.bottom);
        paint(&mut self.left);
    }
}

impl Colours for Outline {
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
    fn each(&mut self, paint: impl FnMut(&mut Color)) {
        each_stop(&mut self.0, paint);
    }
}

impl Colours for BorderGradient {
    fn each(&mut self, paint: impl FnMut(&mut Color)) {
        each_stop(&mut self.0, paint);
    }
}

impl Colours for BoxShadow {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        for shadow in &mut self.0 {
            paint(&mut shadow.color);
        }
    }
}

impl Colours for TextColor {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for TextShadow {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.color);
    }
}

impl Colours for TextBackgroundColor {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for StrikethroughColor {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for UnderlineColor {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.0);
    }
}

impl Colours for TextCursorStyle {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.color);
        paint(&mut self.selection_color);
        paint(&mut self.unfocused_selection_color);
        if let Some(colour) = &mut self.selected_text_color {
            paint(colour);
        }
    }
}

impl Colours for InlineImage {
    fn each(&mut self, mut paint: impl FnMut(&mut Color)) {
        paint(&mut self.color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{time::TimeUpdateStrategy, ui::widget::ImageNodeSize};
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
    /// which takes a fill copied from the ring as shown for the ring's own
    /// colour, and puts it back in the ring's. Ruled out by: the fill
    /// checked faded from the copy, and put back as the copy.
    #[test]
    fn a_colour_copied_from_another_as_shown_is_the_writers() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundColor(Color::WHITE),
                Outline::new(Val::Px(2.0), Val::ZERO, RED),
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
        app.world_mut().get_mut::<BackgroundColor>(root).unwrap().0 = shown;
        app.update();
        let fill = app.world().get::<BackgroundColor>(root).unwrap().0;
        let ring = app.world().get::<Outline>(root).unwrap().color;
        let left = ring.alpha() / RED.alpha();
        assert_eq!(fill.alpha(), shown.alpha() * left, "faded from the copy");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        let fill = app.world().get::<BackgroundColor>(root).unwrap().0;
        assert_eq!(fill, shown, "put back as copied");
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
}
