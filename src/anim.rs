//! Animations a widget plays once: a fade out.

use bevy::prelude::*;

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
/// their fills, frames, glows, text and images, eased in and out (smoothstep). The
/// colours they have when it is inserted are the ones faded from.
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

/// The colours a fading node had when its fade began.
#[derive(Component, Clone, Debug)]
struct FadeFrom {
    root: Entity,
    background: Option<Color>,
    border: Option<BorderColor>,
    text: Option<Color>,
    shadows: Vec<Color>,
    image: Option<Color>,
}

/// The animations alone, for a test that wants no more of the kit. Part of
/// [`NeonUiPlugin`](crate::NeonUiPlugin).
pub struct AnimPlugin;

impl Plugin for AnimPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<FadeOut>()
            .add_observer(start_fade)
            .add_systems(Update, fade);
    }
}

type Colours<'a> = (
    Option<&'a BackgroundColor>,
    Option<&'a BorderColor>,
    Option<&'a TextColor>,
    Option<&'a BoxShadow>,
    Option<&'a ImageNode>,
);

fn start_fade(
    add: On<Add<FadeOut>>,
    children: Query<&Children>,
    colours: Query<Colours>,
    mut commands: Commands,
) {
    let root = add.entity;
    commands.entity(root).insert(Fading::default());
    for entity in std::iter::once(root).chain(children.iter_descendants(root)) {
        let Ok((background, border, text, shadow, image)) = colours.get(entity) else {
            continue;
        };
        commands.entity(entity).insert(FadeFrom {
            root,
            background: background.map(|c| c.0),
            border: border.copied(),
            text: text.map(|c| c.0),
            shadows: shadow
                .map(|s| s.0.iter().map(|s| s.color).collect())
                .unwrap_or_default(),
            image: image.map(|i| i.color),
        });
    }
}

type Painted<'a> = (
    &'a FadeFrom,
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
    for (from, background, border, text, shadow, image) in &mut painted {
        let Ok((_, fade, fading)) = roots.get(from.root) else {
            continue;
        };
        let t = fade.progress(fading.elapsed);
        let left = 1.0 - t * t * (3.0 - 2.0 * t);
        let dim = |c: Color| c.with_alpha(c.alpha() * left);
        if let (Some(mut to), Some(from)) = (background, from.background) {
            to.0 = dim(from);
        }
        if let (Some(mut to), Some(from)) = (border, from.border) {
            *to = BorderColor {
                top: dim(from.top),
                right: dim(from.right),
                bottom: dim(from.bottom),
                left: dim(from.left),
            };
        }
        if let (Some(mut to), Some(from)) = (text, from.text) {
            to.0 = dim(from);
        }
        if let Some(mut to) = shadow {
            for (style, from) in to.0.iter_mut().zip(&from.shadows) {
                style.color = dim(*from);
            }
        }
        if let (Some(mut to), Some(from)) = (image, from.image) {
            to.color = dim(from);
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
