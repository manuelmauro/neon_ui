//! Animations a widget plays once: a fade out.

use bevy::{picking::Pickable, prelude::*};

/// What becomes of a node once it has faded out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum AfterFade {
    /// It stays, transparent.
    #[default]
    Stay,
    /// It is despawned, with everything under it.
    Despawn,
}

/// Fades a node and everything under it to transparent over `seconds`:
/// their fills, frames, glows, text and images, eased in and out (smoothstep).
/// It fades the colours they would have without it, so a skin easing to
/// another look meanwhile fades too instead of showing through. The node
/// and everything under it take no pointer from the moment the fade
/// begins ([`Pickable::IGNORE`]), so nothing hovers or presses a node on
/// its way out, nor one left faded with [`AfterFade::Stay`].
///
/// Inserting it again on a node already fading keeps the fade where it is:
/// the new `seconds` and `then` apply from there on.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component, Clone)]
pub struct FadeOut {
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
        if self.seconds <= 0.0 {
            1.0
        } else {
            (elapsed / self.seconds).clamp(0.0, 1.0)
        }
    }
}

/// How long a fading node has been fading. Kept apart from [`FadeOut`] so
/// that inserting the fade again doesn't start it over.
#[derive(Component, Clone, Copy, Debug, Default)]
struct Fading {
    elapsed: f32,
}

/// A node under a fade: its colours as the fade found them and as it last
/// wrote them.
#[derive(Component, Debug)]
struct Faded {
    root: Entity,
    background: Option<Track<Color>>,
    border: Option<Track<BorderColor>>,
    text: Option<Track<Color>>,
    shadows: Option<Track<Vec<Color>>>,
    image: Option<Track<Color>>,
}

impl Faded {
    fn new(root: Entity) -> Faded {
        Faded {
            root,
            background: None,
            border: None,
            text: None,
            shadows: None,
            image: None,
        }
    }
}

/// A colour being faded: what it would be without the fade, and what the
/// fade last wrote. A colour found different from what the fade wrote was
/// written by someone else, such as a [`Skin`](crate::theme::Skin) easing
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
}

/// The fade systems. Systems that colour nodes, such as the kit's skins,
/// run before them, so that the fade has the last word every frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FadeSystems;

/// The animations alone, for a test that wants no more of the kit. Part of
/// [`NeonUiPlugin`](crate::NeonUiPlugin).
pub struct AnimPlugin;

impl Plugin for AnimPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<FadeOut>()
            .add_observer(start_fade)
            .add_systems(Update, fade.in_set(FadeSystems));
    }
}

/// Marks the node and everything under it as fading, and takes them off
/// the pointer: a node on its way out takes no hover and no press.
fn start_fade(add: On<Add<FadeOut>>, children: Query<&Children>, mut commands: Commands) {
    let root = add.entity;
    commands.entity(root).insert(Fading::default());
    for entity in std::iter::once(root).chain(children.iter_descendants(root)) {
        commands
            .entity(entity)
            .insert((Faded::new(root), Pickable::IGNORE));
    }
}

type Painted<'a> = (
    &'a mut Faded,
    Option<&'a mut BackgroundColor>,
    Option<&'a mut BorderColor>,
    Option<&'a mut TextColor>,
    Option<&'a mut BoxShadow>,
    Option<&'a mut ImageNode>,
);

fn fade(
    time: Res<Time>,
    mut roots: Query<(Entity, &FadeOut, &mut Fading)>,
    mut painted: Query<Painted>,
    mut commands: Commands,
) {
    for (_, _, mut fading) in &mut roots {
        fading.elapsed += time.delta_secs();
    }
    for (mut faded, background, border, text, shadow, image) in &mut painted {
        let Ok((_, fade, fading)) = roots.get(faded.root) else {
            continue;
        };
        let t = fade.progress(fading.elapsed);
        let left = 1.0 - t * t * (3.0 - 2.0 * t);
        let dim = |c: &Color| c.with_alpha(c.alpha() * left);
        let faded = &mut *faded;
        if let Some(mut to) = background
            && let Some(c) = Track::fade(&mut faded.background, &to.0, dim)
        {
            to.0 = c;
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
            to.color = c;
        }
    }
    for (root, fade, fading) in &roots {
        if fade.progress(fading.elapsed) >= 1.0 && fade.then == AfterFade::Despawn {
            commands.entity(root).try_despawn();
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
}
