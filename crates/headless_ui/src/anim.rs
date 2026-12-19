//! Animations a widget plays once: a fade out.

use bevy::{picking::Pickable, prelude::*};

use crate::redraw::ImageRedraw;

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

/// Fades a node and everything under it to transparent over `seconds`:
/// their fills (gradients too), frames, glows, text and images, eased in and
/// out (smoothstep).
///
/// - It fades the colours they would have without it, so a skin easing to
///   another look meanwhile fades too instead of showing through.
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
/// its colours as the fade found them and as it last wrote them.
#[derive(Component, Debug, Default)]
struct Faded {
    /// Whether the node took the pointer before the fade.
    pickable: Option<Pickable>,
    background: Option<Track<Color>>,
    gradient: Option<Track<Vec<Color>>>,
    border: Option<Track<BorderColor>>,
    text: Option<Track<Color>>,
    shadows: Option<Track<Vec<Color>>>,
    image: Option<Track<Color>>,
}

/// A colour being faded: what it would be without the fade, and what the
/// fade last wrote. A colour found different from what the fade wrote was
/// written by someone else, such as a kit's look easing
/// to another look: that is the colour faded from then on, so the fade
/// fades whatever the node would show, and nothing paints it back.
#[derive(Debug)]
struct Track<T> {
    base: T,
    wrote: T,
}

impl<T: Clone + PartialEq> Track<T> {
    /// The colour `current` should be, `dim`med, if it isn't already.
    fn fade(track: &mut Option<Track<T>>, current: &T, dim: impl Fn(&T) -> T) -> Option<T> {
        let track = track.get_or_insert_with(|| Track {
            base: current.clone(),
            wrote: current.clone(),
        });
        if *current != track.wrote {
            track.base = current.clone();
        }
        track.wrote = dim(&track.base);
        (track.wrote != *current).then(|| track.wrote.clone())
    }

    /// The colour to put back once the fade is gone: the one faded from,
    /// unless someone else has written another since.
    fn restore(track: Option<Track<T>>, current: &T) -> Option<T> {
        track.filter(|t| *current == t.wrote).map(|t| t.base)
    }
}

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
            commands.entity(entity).try_insert((
                Faded {
                    pickable: pickable.copied(),
                    ..default()
                },
                Pickable::IGNORE,
            ));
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

type Painted<'a> = (
    Entity,
    &'a mut Faded,
    Option<&'a mut BackgroundColor>,
    Option<&'a mut BackgroundGradient>,
    Option<&'a mut BorderColor>,
    Option<&'a mut TextColor>,
    Option<&'a mut BoxShadow>,
    Option<ImageRedraw>,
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
    mut painted: Query<Painted>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    for (entity, mut faded, background, gradient, border, text, shadow, image) in &mut painted {
        // Every fade around the node, its own included, takes its share.
        let left = std::iter::once(entity)
            .chain(parents.iter_ancestors(entity))
            .filter_map(|e| roots.get(e).ok())
            .map(|(fade, fading)| fade.left(fading.elapsed))
            .reduce(|a, b| a * b);
        let Some(left) = left else {
            // The fade has been taken away: put the node back.
            let faded = std::mem::take(&mut *faded);
            if let Some(mut to) = background
                && let Some(c) = Track::restore(faded.background, &to.0)
            {
                to.0 = c;
            }
            if let Some(mut to) = gradient
                && let Some(colours) = Track::restore(faded.gradient, &stop_colours(&to))
            {
                paint_stops(&mut to, colours);
            }
            if let Some(mut to) = border
                && let Some(c) = Track::restore(faded.border, &to)
            {
                *to = c;
            }
            if let Some(mut to) = text
                && let Some(c) = Track::restore(faded.text, &to.0)
            {
                to.0 = c;
            }
            if let Some(mut to) = shadow {
                let current: Vec<Color> = to.0.iter().map(|s| s.color).collect();
                if let Some(colours) = Track::restore(faded.shadows, &current) {
                    for (style, c) in to.0.iter_mut().zip(colours) {
                        style.color = c;
                    }
                }
            }
            if let Some(mut to) = image
                && let Some(c) = Track::restore(faded.image, &to.color)
            {
                to.tint(c);
            }
            let mut node = commands.entity(entity);
            node.remove::<Faded>();
            match faded.pickable {
                Some(pickable) => node.insert(pickable),
                None => node.remove::<Pickable>(),
            };
            continue;
        };
        let dim = |c: &Color| c.with_alpha(c.alpha() * left);
        let faded = &mut *faded;
        if let Some(mut to) = background
            && let Some(c) = Track::fade(&mut faded.background, &to.0, dim)
        {
            to.0 = c;
        }
        if let Some(mut to) = gradient
            && let Some(colours) = Track::fade(&mut faded.gradient, &stop_colours(&to), |cs| {
                cs.iter().map(dim).collect()
            })
        {
            paint_stops(&mut to, colours);
        }
        if let Some(mut to) = border
            && let Some(c) = Track::fade(&mut faded.border, &to, |b| BorderColor {
                top: dim(&b.top),
                right: dim(&b.right),
                bottom: dim(&b.bottom),
                left: dim(&b.left),
            })
        {
            *to = c;
        }
        if let Some(mut to) = text
            && let Some(c) = Track::fade(&mut faded.text, &to.0, dim)
        {
            to.0 = c;
        }
        if let Some(mut to) = shadow {
            let current: Vec<Color> = to.0.iter().map(|s| s.color).collect();
            if let Some(colours) = Track::fade(&mut faded.shadows, &current, |cs| {
                cs.iter().map(dim).collect()
            }) {
                for (style, c) in to.0.iter_mut().zip(colours) {
                    style.color = c;
                }
            }
        }
        if let Some(mut to) = image
            && let Some(c) = Track::fade(&mut faded.image, &to.color, dim)
        {
            to.tint(c);
        }
    }
}

/// The colours of a gradient's stops, gradient after gradient.
fn stop_colours(gradient: &BackgroundGradient) -> Vec<Color> {
    let mut colours = Vec::new();
    for gradient in &gradient.0 {
        match gradient {
            Gradient::Linear(g) => colours.extend(g.stops.iter().map(|s| s.color)),
            Gradient::Radial(g) => colours.extend(g.stops.iter().map(|s| s.color)),
            Gradient::Conic(g) => colours.extend(g.stops.iter().map(|s| s.color)),
        }
    }
    colours
}

/// Paints a gradient's stops in `colours`, in the order of [`stop_colours`].
fn paint_stops(gradient: &mut BackgroundGradient, colours: Vec<Color>) {
    let mut colours = colours.into_iter();
    for gradient in &mut gradient.0 {
        let stops: Box<dyn Iterator<Item = &mut Color>> = match gradient {
            Gradient::Linear(g) => Box::new(g.stops.iter_mut().map(|s| &mut s.color)),
            Gradient::Radial(g) => Box::new(g.stops.iter_mut().map(|s| &mut s.color)),
            Gradient::Conic(g) => Box::new(g.stops.iter_mut().map(|s| &mut s.color)),
        };
        for (stop, colour) in stops.zip(&mut colours) {
            *stop = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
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

    /// A gradient fill, like a panel's, fades too.
    #[test]
    fn a_gradient_fades() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                BackgroundGradient::from(LinearGradient::to_bottom(vec![
                    ColorStop::auto(Color::WHITE),
                    ColorStop::auto(Color::BLACK),
                ])),
            ))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let gradient = app.world().get::<BackgroundGradient>(root).unwrap();
        let Gradient::Linear(linear) = &gradient.0[0] else {
            panic!("still linear");
        };
        assert!(linear.stops.iter().all(|stop| stop.color.alpha() == 0.0));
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
}
