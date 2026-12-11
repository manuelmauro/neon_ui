//! Skins in motion: [`skinned`] draws a widget in its skin's resting look,
//! and every frame each skinned widget eases ([`SkinEasing`]) towards the
//! look of its interaction state, its gradient fill included.

use bevy::{
    ecs::entity::{EntityHashMap, EntityHashSet},
    input_focus::{InputFocus, InputFocusVisible},
    picking::{
        hover::{HoverMap, Hovered},
        pointer::PointerId,
    },
    prelude::*,
    ui::{InteractionDisabled, Pressed},
};

use super::{STRIPE_BORDER, Shade, Skin, paint::SkinTexts};
use crate::{
    scroll::HeldByScroll,
    theme::{Palette, themed, tinted},
};

/// The colours currently on screen, between two [`Skin`] looks while
/// easing.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct SkinState(pub(super) Option<Shade>);

/// The pointer that pressed a widget, or none for a press from the keyboard
/// (a shortcut, Enter or Space): its press shows while that pointer stays
/// on the widget, and a keyboard press shows until let go.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PressedBy(Option<PointerId>);

/// The frame every skinned widget is drawn with: hairlines and a thick
/// stripe on the left ([`STRIPE_BORDER`], which a widget may override).
/// Colours come from the [`Skin`].
pub fn skinned(skin: Skin) -> impl Scene {
    let idle = skin.idle;
    let gradient = skin.has_gradient();
    let fill = tinted(idle.fill, move |fill| {
        BackgroundColor(if gradient { Color::NONE } else { fill })
    });
    let fill_gradient = gradient.then(|| {
        themed(move |p| {
            let shade = idle.resolve(p);
            BackgroundGradient::from(LinearGradient::new(
                shade.fill_angle,
                vec![ColorStop::auto(shade.fill), ColorStop::auto(shade.fill_end)],
            ))
        })
    });
    let border = themed(move |p| {
        let (edge, stripe) = (idle.edge.resolve(p), idle.stripe.resolve(p));
        BorderColor {
            top: edge,
            right: edge,
            bottom: edge,
            left: stripe,
        }
    });
    let glow = tinted(idle.glow, move |color| {
        BoxShadow::new(
            color,
            px(0),
            px(0),
            px(idle.glow_spread),
            px(idle.glow_radius),
        )
    });
    bsn! {
        skin
        Node { border: { STRIPE_BORDER } }
        @{fill}
        @{fill_gradient}
        @{border}
        @{glow}
        UiTransform
    }
}

/// How fast skinned widgets ease towards a new look, as rates per second:
/// what is left to go shrinks by `e^-rate` each second. Insert your own to
/// change it; [`SkinEasing::DEFAULT`] unless you do.
///
/// ```ignore
/// // Like CSS transitions of 0.12s on the colours and 0.3s on the glow.
/// app.insert_resource(SkinEasing::from_seconds(0.12, 0.3));
/// ```
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct SkinEasing {
    /// The fill, frame, stripe and text colours, and the nudge.
    pub rate: f32,
    /// The glow: its colour, radius and spread.
    pub glow_rate: f32,
}

impl SkinEasing {
    /// Everything at 24 per second: most of the way (95%) in an eighth of a
    /// second.
    pub const DEFAULT: SkinEasing = SkinEasing {
        rate: 24.0,
        glow_rate: 24.0,
    };

    /// Easing that is most of the way (95%) there after `seconds` for the
    /// colours and `glow_seconds` for the glow, as a CSS transition of that
    /// duration would be. No time at all is no easing.
    pub fn from_seconds(seconds: f32, glow_seconds: f32) -> SkinEasing {
        // e^-3 is 5% left.
        let rate = |seconds: f32| {
            if seconds > 0.0 {
                3.0 / seconds
            } else {
                f32::INFINITY
            }
        };
        SkinEasing {
            rate: rate(seconds),
            glow_rate: rate(glow_seconds),
        }
    }

    /// How far to go towards the target this frame, at `rate`.
    fn step(rate: f32, delta: f32) -> f32 {
        if rate.is_infinite() {
            // No easing, even in a frame that takes no time.
            1.0
        } else {
            1.0 - (-rate * delta).exp()
        }
    }
}

impl Default for SkinEasing {
    fn default() -> Self {
        Self::DEFAULT
    }
}

type SkinQuery<'w> = (
    Entity,
    &'w Skin,
    &'w mut SkinState,
    Option<&'w Hovered>,
    Has<Pressed>,
    Option<&'w PressedBy>,
    Has<InteractionDisabled>,
    Option<&'w HeldByScroll>,
    &'w mut BackgroundColor,
    Option<&'w mut BackgroundGradient>,
    &'w mut BorderColor,
    &'w mut BoxShadow,
    &'w mut UiTransform,
);

/// The fingers on each entity: those a touch hovers, and their ancestors.
/// Bevy's [`Hovered`] follows only the mouse.
fn under_touches(
    hover_map: Option<&HoverMap>,
    parents: &Query<&ChildOf>,
) -> EntityHashMap<Vec<PointerId>> {
    let mut under = EntityHashMap::<Vec<PointerId>>::default();
    for (pointer, hits) in hover_map.into_iter().flat_map(|map| map.iter()) {
        if !matches!(pointer, PointerId::Touch(_)) {
            continue;
        }
        let mut entities = EntityHashSet::default();
        for &entity in hits.keys() {
            entities.insert(entity);
            entities.extend(parents.iter_ancestors(entity));
        }
        for entity in entities {
            under.entry(entity).or_default().push(*pointer);
        }
    }
    under
}

/// Whether `pointer` is on the widget: the mouse by [`Hovered`], a finger by
/// `fingers`, those on the widget.
fn on_widget(pointer: PointerId, mouse_over: bool, fingers: &[PointerId]) -> bool {
    match pointer {
        PointerId::Mouse => mouse_over,
        finger => fingers.contains(&finger),
    }
}

/// The pointer pressing a widget just pressed: the mouse with its button
/// down on it, or a finger on it; none, and the keyboard pressed it.
fn pressing_pointer(
    mouse_over: bool,
    mouse_down: bool,
    fingers: &[PointerId],
) -> Option<PointerId> {
    if mouse_over && mouse_down {
        Some(PointerId::Mouse)
    } else {
        fingers.first().copied()
    }
}

/// Where the pointers are, and whether the mouse is down.
type Pointers<'w, 's> = (
    Option<Res<'w, HoverMap>>,
    Query<'w, 's, &'static ChildOf>,
    Option<Res<'w, ButtonInput<MouseButton>>>,
);

/// Eases every skinned widget towards the look of its interaction state and
/// colours the text inside it to match.
pub(super) fn animate_skins(
    time: Res<Time>,
    mut widgets: Query<SkinQuery>,
    mut texts: SkinTexts,
    (focus, focus_visible): (Res<InputFocus>, Res<InputFocusVisible>),
    (palette, easing): (Res<Palette>, Res<SkinEasing>),
    (hover_map, parents, mouse): Pointers,
    mut commands: Commands,
) {
    let focused = focus.get().filter(|_| focus_visible.0);
    let touched = under_touches(hover_map.as_deref(), &parents);
    let mouse_down = mouse.is_some_and(|mouse| mouse.pressed(MouseButton::Left));
    let t = SkinEasing::step(easing.rate, time.delta_secs());
    let glow_t = SkinEasing::step(easing.glow_rate, time.delta_secs());
    for item in &mut widgets {
        let (
            entity,
            skin,
            mut state,
            hovered,
            pressed,
            pressed_by,
            disabled,
            held,
            mut bg,
            gradient,
            mut border,
            mut shadow,
            mut transform,
        ) = item;
        let mouse_over = hovered.is_some_and(|h| h.get());
        let fingers = touched.get(&entity).map(Vec::as_slice).unwrap_or_default();
        let by = match (pressed, pressed_by) {
            (true, Some(by)) => Some(by.0),
            (true, None) => {
                let by = pressing_pointer(mouse_over, mouse_down, fingers);
                commands.entity(entity).try_insert(PressedBy(by));
                Some(by)
            }
            (false, by) => {
                if by.is_some() {
                    commands.entity(entity).try_remove::<PressedBy>();
                }
                None
            }
        };
        // A pointer's press shows only while that pointer is on the
        // widget: slid off, the tap is cancelled (see `TapToActivate`), and
        // it looks so. A keyboard press shows until the key is let go.
        let pressed =
            by.is_some_and(|by| by.is_none_or(|pointer| on_widget(pointer, mouse_over, fingers)));
        // Keyboard focus looks like hover, so the keyboard user sees where they are.
        let hovered = mouse_over || focused == Some(entity);
        // A control a scroll holds off is disabled only to refuse the
        // release: it keeps looking enabled, unless locked meanwhile.
        let disabled = disabled && held.is_none_or(|held| held.locked);
        let target = skin.pick(disabled, pressed, hovered).resolve(&palette);
        // A skin swapped for one with a gradient, or without, takes or
        // drops the widget's gradient, even when the looks match.
        let gradient_matches = gradient.is_some() == skin.has_gradient();
        let look = match state.0 {
            Some(current) if current == target && gradient_matches => continue,
            Some(current) if current.distance(&target) > 0.002 => current.mix(&target, t, glow_t),
            _ => target,
        };
        state.0 = Some(look);

        match (gradient, skin.has_gradient()) {
            (Some(mut gradient), true) => {
                paint_gradient(&mut gradient, &look);
                bg.0 = Color::NONE;
            }
            (None, true) => {
                commands.entity(entity).try_insert(gradient_of(&look));
                bg.0 = Color::NONE;
            }
            (Some(_), false) => {
                commands.entity(entity).try_remove::<BackgroundGradient>();
                bg.0 = look.fill;
            }
            (None, false) => bg.0 = look.fill,
        }
        *border = BorderColor {
            top: look.edge,
            right: look.edge,
            bottom: look.edge,
            left: look.stripe,
        };
        if let Some(style) = shadow.0.first_mut() {
            style.color = look.glow;
            style.blur_radius = px(look.glow_radius);
            style.spread_radius = px(look.glow_spread);
        }
        transform.translation = Val2::px(look.nudge.x, look.nudge.y);
        texts.paint(entity, look.text, look.stripe);
    }
}

/// Draws `look`'s fill as the widget's gradient.
fn paint_gradient(gradient: &mut BackgroundGradient, look: &Shade) {
    if let [Gradient::Linear(linear)] = gradient.0.as_mut_slice()
        && let [from, to] = linear.stops.as_mut_slice()
    {
        linear.angle = look.fill_angle;
        from.color = look.fill;
        to.color = look.fill_end;
    } else {
        *gradient = gradient_of(look);
    }
}

/// `look`'s fill as a gradient.
fn gradient_of(look: &Shade) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::new(
        look.fill_angle,
        vec![ColorStop::auto(look.fill), ColorStop::auto(look.fill_end)],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::ROW;

    /// Easing set in seconds is 95% of the way there after those seconds,
    /// as a CSS transition of that duration would be; no time at all,
    /// however it is written, is no easing.
    #[test]
    fn easing_in_seconds_is_most_of_the_way_there_in_time() {
        let easing = SkinEasing::from_seconds(0.12, 0.3);
        let there = SkinEasing::step(easing.rate, 0.12);
        assert!((there - 0.95).abs() < 1e-3, "{there}");
        let glow_there = SkinEasing::step(easing.glow_rate, 0.3);
        assert!((glow_there - 0.95).abs() < 1e-3, "{glow_there}");
        assert_eq!(SkinEasing::step(easing.rate, 0.0), 0.0);
        for none in [0.0, -0.0, -1.0] {
            let easing = SkinEasing::from_seconds(none, none);
            assert_eq!(easing.rate, f32::INFINITY, "{none}");
            assert_eq!(easing.glow_rate, f32::INFINITY, "{none}");
        }
    }

    #[test]
    fn easing_runs_from_one_look_to_the_other() {
        let palette = Palette::NEON;
        let (from, to) = (ROW.idle.resolve(&palette), ROW.hover.resolve(&palette));
        assert_eq!(from.mix(&to, 0.0, 0.0).distance(&from), 0.0);
        assert!(from.mix(&to, 1.0, 1.0).distance(&to) < 1e-6);
        let halfway = from.mix(&to, 0.5, 0.5);
        assert!(halfway.distance(&from) > 0.0 && halfway.distance(&to) > 0.0);
        assert_eq!(halfway.nudge, to.nudge / 2.0);
        assert_eq!(SkinEasing::step(f32::INFINITY, 0.0), 1.0);
        let glow_behind = from.mix(&to, 1.0, 0.0);
        assert_eq!(glow_behind.fill, to.fill);
        assert_eq!(glow_behind.glow, from.glow);
    }

    /// A pressed widget looks pressed while the finger that pressed it is
    /// on it, and not once it slides off.
    #[test]
    fn a_press_shows_while_the_finger_is_on_the_widget() {
        use bevy::{
            input::{InputPlugin, touch::TouchInput},
            input_focus::InputFocusPlugin,
            picking::backend::HitData,
            scene::ScenePlugin,
            ui::UiScale,
        };

        use crate::{NeonUiPlugin, controls::NeonTextButton};

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            ScenePlugin,
            InputPlugin,
            InputFocusPlugin,
            bevy::ui_widgets::ButtonPlugin,
            NeonUiPlugin,
        ))
        .init_resource::<UiScale>()
        .init_asset::<Font>()
        .add_message::<TouchInput>()
        .insert_resource(SkinEasing::from_seconds(0.0, 0.0));
        app.world_mut()
            .commands()
            .spawn_scene(bsn! { @NeonTextButton { @label: "GO" } });
        app.update();
        app.update();
        let (button, skin) = app
            .world_mut()
            .query_filtered::<(Entity, &Skin), With<bevy::ui_widgets::Button>>()
            .single(app.world())
            .map(|(entity, skin)| (entity, *skin))
            .unwrap();
        let palette = Palette::NEON;
        let shown = |app: &App| app.world().get::<SkinState>(button).unwrap().0.unwrap();
        let under_finger = |on: Option<Entity>| {
            let mut map = HoverMap::default();
            map.insert(
                PointerId::Touch(1),
                on.map(|entity| (entity, HitData::new(Entity::PLACEHOLDER, 0.0, None, None)))
                    .into_iter()
                    .collect(),
            );
            map
        };

        app.world_mut().entity_mut(button).insert(Pressed);
        app.insert_resource(under_finger(Some(button)));
        app.update();
        assert_eq!(shown(&app), skin.press.resolve(&palette), "pressed");

        app.insert_resource(under_finger(None));
        app.update();
        assert_eq!(shown(&app), skin.idle.resolve(&palette), "slid off");

        // A key pressing it (a shortcut), with no pointer on it.
        app.world_mut().entity_mut(button).remove::<Pressed>();
        app.update();
        assert_eq!(shown(&app), skin.idle.resolve(&palette), "let go");
        app.world_mut().entity_mut(button).insert(Pressed);
        app.update();
        app.update();
        assert_eq!(
            shown(&app),
            skin.press.resolve(&palette),
            "pressed by a key"
        );
        // A finger landing on it meanwhile doesn't take the key's press.
        app.insert_resource(under_finger(Some(button)));
        app.update();
        app.insert_resource(under_finger(None));
        app.update();
        assert_eq!(shown(&app), skin.press.resolve(&palette), "still the key's");
    }
}
