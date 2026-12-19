//! Focus rings: an outline around what keyboard focus is on, shown after
//! keyboard navigation and hidden again by the pointer. The kit sets how it
//! looks ([`FocusRing`]); neon draws it in the pointer's colour.
//!
//! A ring is the widget's [`Outline`], held at the ring while it shows by
//! the rule of [`crate::hold`]: a widget's own outline, and whatever the
//! game writes to it meanwhile, is held back, and is the widget's again
//! once the ring goes.

use bevy::{
    input_focus::{InputFocus, InputFocusVisible},
    platform::collections::HashSet,
    prelude::*,
};

use crate::hold::{self, Held, HeldAs, Holdable, hold_back};
use crate::popup::UiTree;
use crate::schedule::UiPhase;

/// Shows a focus ring on this entity while it, or something inside it, has
/// keyboard focus. Put it on the part of a widget the ring should go around.
///
/// The ring is the entity's [`Outline`]. An outline of the game's own is
/// held back while the ring shows, and whatever the game writes to it
/// meanwhile, put on, changed or taken off, is recorded: the latest is the
/// entity's again once the ring goes. A write is held back before the
/// ring is laid out if it is made before Bevy's layout
/// (`UiSystems::Layout`), and before it is drawn if made after but before
/// [`UiPhase::FinalPaint`]; one made later is drawn in that frame, in its
/// own colour around the ring, and held back in the next. A write is of
/// the whole outline: one field written while the ring shows, as
/// `outline.width = px(4)` does, writes the ring with that field, in the
/// ring's own colour even under a fade. Taking the marker off while the
/// ring shows takes the ring off.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct FocusIndicator;

/// Shows a focus ring on this entity while keyboard focus is anywhere
/// inside it, for groups of controls such as a list. Inside it is what is
/// under it, popups included (see [`PopupOf`](crate::popup::PopupOf)): a
/// group keeps its ring while focus is in the open list of a dropdown in
/// it.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct FocusWithinIndicator;

/// How focus rings look. A kit keeps it in step with its palette; insert
/// your own to change it. A ring that shows takes a change at once. The
/// rings need it: taken away, the next frame panics, as does the next
/// ring to show. To show none, leave widgets unmarked, or give it no
/// width.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct FocusRing {
    pub width: Val,
    /// How far out from the widget the ring is drawn.
    pub offset: Val,
    pub color: Color,
}

impl Default for FocusRing {
    fn default() -> Self {
        Self {
            width: px(2),
            offset: px(3),
            color: Color::srgb(0.25, 0.55, 1.0),
        }
    }
}

impl FocusRing {
    pub(crate) fn outline(&self) -> Outline {
        Outline {
            width: self.width,
            offset: self.offset,
            color: self.color,
        }
    }
}

/// An indicator whose ring shows: its outline is held at the ring.
#[derive(Debug, Default)]
pub(crate) struct Ringed;

hold::holder!(Ringed, Outline, kit);

/// A widget's outline: held at the ring, as [`FocusRing`] has it, and
/// restyled with it ([`hold_rings_back`]). One ring for every widget: the
/// held value is the component's, so every holder of an `Outline` holds
/// it at the ring. A second kind of outline the kit held (a selection's,
/// an error's) would need its own record of the field, as the screen
/// readers' hidden flag has.
impl Holdable for Outline {
    const HELD: HeldAs<Self> = HeldAs::at(|world| world.resource::<FocusRing>().outline());
}

/// The systems in [`UiPhase::FocusRings`] that let go of focus that can't
/// stay where it is (under a fade, on a page off the keys), which the
/// rings follow, so no ring is drawn round focus let go in that frame.
/// The one ordering inside a phase between systems of different modules.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LetGoOfFocus;

pub(crate) struct FocusPlugin;

impl Plugin for FocusPlugin {
    fn build(&self, app: &mut App) {
        hold::watch::<Ringed>(app);
        app.init_resource::<FocusRing>()
            .register_type::<FocusRing>()
            .register_type::<FocusIndicator>()
            .register_type::<FocusWithinIndicator>()
            .add_systems(
                PostUpdate,
                (
                    update_focus_rings
                        .in_set(UiPhase::FocusRings)
                        .after(LetGoOfFocus),
                    // Just before layout reads the outline, after any write
                    // of the game's ordered before layout.
                    hold_rings_back.in_set(UiPhase::BeforeLayout),
                ),
            )
            // And before it is drawn: a game's write after layout, in
            // `Last` before the final paint, is held back in its frame. A
            // fade holds back what it paints itself.
            .add_systems(Last, hold_back::<Outline>.in_set(UiPhase::FinalPaint));
    }
}

/// Holds every ring back from the game's writes to its outline, and
/// restyles each as [`FocusRing`] changes.
fn hold_rings_back(ring: Res<FocusRing>, mut rings: Query<(&mut Held<Outline>, &mut Outline)>) {
    let restyled = ring.is_changed().then(|| ring.outline());
    for (mut held, mut found) in &mut rings {
        // No one reads a record's change: only the outline's is marked.
        let held = held.bypass_change_detection();
        match restyled {
            Some(restyled) => held.hold_at(restyled, &mut found),
            None => held.hold_back(&mut found),
        }
    }
}

type Indicators<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Has<FocusIndicator>,
        Has<FocusWithinIndicator>,
        Has<Ringed>,
    ),
    Or<(
        With<FocusIndicator>,
        With<FocusWithinIndicator>,
        With<Ringed>,
    )>,
>;

/// Indicators marked since the rings were last worked out.
type Marked<'w, 's> = Query<'w, 's, (), Or<(Added<FocusIndicator>, Added<FocusWithinIndicator>)>>;

/// Rings the indicators around the focused entity while focus is visible,
/// and lets go of the rest: of each that is no longer lit, or is no longer
/// an indicator. Runs only as the focus, its visibility or the indicators
/// change (a marker put on or taken off); a ring restyled is followed by
/// its hold ([`hold_rings_back`]).
fn update_focus_rings(
    mut commands: Commands,
    (focus, focus_visible): (Res<InputFocus>, Res<InputFocusVisible>),
    indicators: Indicators,
    children: Query<&Children>,
    tree: UiTree,
    mut lit: Local<HashSet<Entity>>,
    (marked, mut unmarked, mut unmarked_within): (
        Marked,
        RemovedComponents<FocusIndicator>,
        RemovedComponents<FocusWithinIndicator>,
    ),
) {
    // Both read, so that neither is left to be read next time.
    let unmarked = unmarked.read().count() + unmarked_within.read().count() != 0;
    let marked = !marked.is_empty();
    if !focus.is_changed() && !focus_visible.is_changed() && !unmarked && !marked {
        return;
    }
    lit.clear();
    if let Some(focused) = focus.get().filter(|_| focus_visible.0) {
        // The focused entity and its parts (a ring may go on a part, such as
        // a checkbox's box).
        let down = std::iter::once(focused).chain(children.iter_descendants(focused));
        lit.extend(down.filter(|&e| indicators.get(e).is_ok_and(|(_, on_self, ..)| on_self)));
        // The groups around it, round a popup's owner too.
        let up = tree.up(focused);
        lit.extend(up.filter(|&e| indicators.get(e).is_ok_and(|(_, _, within, _)| within)));
    }
    // Only where a ring comes or goes: a ring put on is laid out.
    for (entity, .., ringed) in &indicators {
        let lit = lit.contains(&entity);
        if lit != ringed {
            commands
                .entity(entity)
                .queue_silenced(hold::holding::<Ringed>(lit));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bevy::input_focus::FocusCause;

    use super::*;
    use crate::anim::{AfterFade, AnimPlugin, FadeOut};

    const GOLD: Color = Color::srgba(0.9, 0.8, 0.1, 0.7);
    const GREEN: Color = Color::srgba(0.1, 0.8, 0.3, 0.9);
    pub(crate) const BLUE: Color = Color::srgba(0.1, 0.3, 0.9, 0.6);

    /// The game's own outline on a widget: 1 px of gold, right on it.
    fn own() -> Outline {
        Outline::new(px(1), Val::ZERO, GOLD)
    }

    /// Three focus indicators: `ringed`, with an outline of the game's
    /// own; `bare`, with none; and `beside`, with a green one of the
    /// game's, never focused.
    struct Widgets {
        ringed: Entity,
        bare: Entity,
        beside: Entity,
    }

    fn app() -> (App, Widgets) {
        let mut app = ui_testkit::layout_app(400, 800, (AnimPlugin, FocusPlugin));
        let world = app.world_mut();
        let ringed = world.spawn((Node::default(), FocusIndicator, own())).id();
        let bare = world.spawn((Node::default(), FocusIndicator)).id();
        let green = Outline::new(px(4), px(1), GREEN);
        let beside = world.spawn((Node::default(), FocusIndicator, green)).id();
        app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
        app.update();
        (
            app,
            Widgets {
                ringed,
                bare,
                beside,
            },
        )
    }

    /// Focuses `entity` as the keyboard would, or nothing, and runs a
    /// frame.
    fn focus(app: &mut App, entity: Option<Entity>) {
        let mut focus = app.world_mut().resource_mut::<InputFocus>();
        match entity {
            Some(entity) => focus.set(entity, FocusCause::Navigated),
            None => focus.clear(),
        }
        app.update();
    }

    pub(crate) fn outline(app: &App, entity: Entity) -> Option<Outline> {
        app.world().get::<Outline>(entity).copied()
    }

    fn ring(app: &App) -> Outline {
        app.world().resource::<FocusRing>().outline()
    }

    /// A widget's own outline is held back while its ring shows, and is
    /// its own again once the ring goes: the latest the game wrote, in
    /// place, meanwhile. A widget never focused keeps its own throughout.
    ///
    /// Wrong answers: a ring that takes the outline off as it goes (ruled
    /// out by the gold one back); one that puts back what it found as it
    /// came, not the latest write (ruled out by the blue one the game
    /// wrote while the ring showed); and rings taken off every indicator
    /// that isn't lit (ruled out by `beside`'s green one, there all
    /// along).
    #[test]
    fn a_widgets_own_outline_is_its_own_once_the_ring_goes() {
        let (mut app, w) = app();
        focus(&mut app, Some(w.ringed));
        assert_eq!(outline(&app, w.ringed), Some(ring(&app)), "ringed");
        let blue = Outline::new(px(5), px(2), BLUE);
        *app.world_mut().get_mut::<Outline>(w.ringed).unwrap() = blue;
        app.update();
        assert_eq!(outline(&app, w.ringed), Some(ring(&app)), "held back");
        focus(&mut app, Some(w.bare));
        assert_eq!(outline(&app, w.ringed), Some(blue), "the latest write");
        assert_eq!(outline(&app, w.bare), Some(ring(&app)));
        focus(&mut app, None);
        assert_eq!(outline(&app, w.bare), None, "none of its own");
        let green = Outline::new(px(4), px(1), GREEN);
        assert_eq!(outline(&app, w.beside), Some(green), "never focused");
    }

    /// A ring restyled while it shows takes the new style at once, and
    /// the widget's own outline is its own once the ring goes; one taken
    /// away while the ring shows is gone after.
    ///
    /// Wrong answers: the restyled ring taken for the game's write (ruled
    /// out by the gold outline, not the green ring, back after); and a
    /// ring that shows the style it came with (ruled out by the green
    /// ring while lit).
    #[test]
    fn a_ring_restyled_while_it_shows_leaves_the_widgets_own_outline() {
        let (mut app, w) = app();
        focus(&mut app, Some(w.ringed));
        let restyled = FocusRing {
            width: px(6),
            offset: px(1),
            color: GREEN,
        };
        app.insert_resource(restyled);
        app.update();
        assert_eq!(
            outline(&app, w.ringed),
            Some(restyled.outline()),
            "restyled"
        );
        focus(&mut app, Some(w.bare));
        assert_eq!(outline(&app, w.ringed), Some(own()), "its own back");
        app.world_mut().entity_mut(w.bare).remove::<Outline>();
        app.update();
        assert_eq!(outline(&app, w.bare), Some(restyled.outline()), "held anew");
        app.world_mut().entity_mut(w.ringed).remove::<Outline>();
        focus(&mut app, Some(w.ringed));
        focus(&mut app, None);
        assert_eq!(outline(&app, w.ringed), None, "taken away meanwhile");
    }

    /// What a game system of `PostUpdate` writes to an outline, once,
    /// from a [`Write`].
    #[derive(Resource, Default)]
    pub(crate) struct Write(pub(crate) Option<(Entity, Outline)>);

    pub(crate) fn write_once(mut write: ResMut<Write>, mut outlines: Query<&mut Outline>) {
        if let Some((entity, outline)) = write.0.take() {
            *outlines.get_mut(entity).unwrap() = outline;
        }
    }

    /// An outline the game writes as its widget's ring goes, after the
    /// rings come and go but before the ring is let go of, at the next
    /// command flush, is the widget's after: the latest write, not the
    /// one the hold last saw.
    ///
    /// Wrong answer: the outline the hold recorded put back over what is
    /// on the node as the ring is let go of. Ruled out by: the blue
    /// outline, written after the hold last ran, there after.
    #[test]
    fn an_outline_written_as_the_ring_goes_is_the_widgets() {
        let (mut app, w) = app();
        app.init_resource::<Write>().add_systems(
            PostUpdate,
            write_once
                .after_ignore_deferred(update_focus_rings)
                .before(bevy::ui::UiSystems::Layout),
        );
        focus(&mut app, Some(w.ringed));
        let blue = Outline::new(px(5), px(2), BLUE);
        app.world_mut().resource_mut::<Write>().0 = Some((w.ringed, blue));
        focus(&mut app, Some(w.bare));
        assert_eq!(outline(&app, w.ringed), Some(blue));
    }

    /// A game that writes a ringed widget's outline every frame, late in
    /// `PostUpdate` but before layout, has the ring laid out and drawn all
    /// the same: its width and offset as well as its colour.
    ///
    /// Wrong answer: the ring held back before such a write, and again
    /// only in `Last`, which lays out the game's width and offset and
    /// draws them in the ring's colour. Ruled out by: the laid-out width
    /// and offset, the ring's (2 px and 3 px, at 2 pixels to the px),
    /// not the game's 9 px and none.
    #[test]
    fn a_ring_written_each_frame_before_layout_is_laid_out_as_the_ring() {
        let (mut app, w) = app();
        let ringed = w.ringed;
        app.add_systems(
            PostUpdate,
            (move |mut outlines: Query<&mut Outline>| {
                *outlines.get_mut(ringed).unwrap() = Outline::new(px(9), Val::ZERO, BLUE);
            })
            .after(UiPhase::FocusRings)
            .before(bevy::ui::UiSystems::Layout),
        );
        focus(&mut app, Some(ringed));
        for frame in 0..3 {
            let node = app.world().get::<ComputedNode>(ringed).unwrap();
            let laid_out = (node.outline_width(), node.outline_offset());
            assert_eq!(laid_out, (4.0, 6.0), "frame {frame}");
            assert_eq!(outline(&app, ringed), Some(ring(&app)), "frame {frame}");
            app.update();
        }
    }

    /// A focused widget made an indicator, or given an indicator part,
    /// shows its ring at once, focus staying where it is.
    ///
    /// Wrong answer: rings that come only as the focus moves, or as an
    /// indicator's marker is taken off. Ruled out by: the ring on each
    /// with the focus unmoved.
    #[test]
    fn a_widget_made_an_indicator_while_focused_shows_its_ring() {
        let (mut app, _) = app();
        let widget = app.world_mut().spawn(Node::default()).id();
        focus(&mut app, Some(widget));
        app.world_mut()
            .entity_mut(widget)
            .insert(FocusWithinIndicator);
        app.update();
        assert_eq!(outline(&app, widget), Some(ring(&app)), "made one");
        let part = app
            .world_mut()
            .spawn((Node::default(), FocusIndicator, ChildOf(widget)))
            .id();
        app.update();
        assert_eq!(outline(&app, part), Some(ring(&app)), "a part given");
    }

    /// A widget that stops being an indicator while its ring shows has its
    /// own outline back at once, focus staying where it is; and so does a
    /// group that stops being one, around it.
    ///
    /// Wrong answer: rings let go of only as the focus moves, which leaves
    /// the ring on, and the game's outline held back, until it does.
    /// Ruled out by: the gold outline back with the focus unmoved, on the
    /// widget and on the group.
    #[test]
    fn a_widget_no_longer_an_indicator_has_its_own_outline_back() {
        let (mut app, w) = app();
        focus(&mut app, Some(w.ringed));
        app.world_mut()
            .entity_mut(w.ringed)
            .remove::<FocusIndicator>();
        app.update();
        assert_eq!(outline(&app, w.ringed), Some(own()), "a widget");

        let (mut app, _) = self::app();
        let world = app.world_mut();
        let group = world
            .spawn((Node::default(), FocusWithinIndicator, own()))
            .id();
        let inside = world.spawn((Node::default(), ChildOf(group))).id();
        focus(&mut app, Some(inside));
        assert_eq!(outline(&app, group), Some(ring(&app)), "lit");
        app.world_mut()
            .entity_mut(group)
            .remove::<FocusWithinIndicator>();
        app.update();
        assert_eq!(outline(&app, group), Some(own()), "a group");
    }

    /// A ring a fade has cleared, a fade of no time begun late in a frame,
    /// isn't taken for the widget's own outline: the gold one is back once
    /// the ring goes and the fade is taken away. Nor is the widget's own
    /// outline written in `Last`, before the fades dim it, lost.
    ///
    /// Wrong answers: the fade's dimming of the ring taken for a write by
    /// the game, so that a dimmed ring is put back as the widget's own;
    /// and a write the fade finds before the ring's hold does taken for
    /// the fade's own. Ruled out by: the gold outline after, and the blue
    /// one written in `Last` after.
    #[test]
    fn a_ring_cleared_by_a_fade_is_not_the_widgets_own() {
        for write in [false, true] {
            let (mut app, w) = app();
            focus(&mut app, Some(w.ringed));
            let blue = Outline::new(px(5), px(2), BLUE);
            let ringed = w.ringed;
            app.add_systems(
                Last,
                (move |mut commands: Commands,
                       mut outlines: Query<&mut Outline>,
                       mut once: Local<bool>| {
                    if !std::mem::replace(&mut *once, true) {
                        let fade = FadeOut::new(0.0, AfterFade::Stay);
                        commands.entity(ringed).insert(fade);
                        if write {
                            *outlines.get_mut(ringed).unwrap() = blue;
                        }
                    }
                })
                .before(UiPhase::FinalPaint),
            );
            app.update();
            let dimmed = outline(&app, w.ringed).unwrap();
            assert_eq!(dimmed.width, ring(&app).width, "{write}: the ring, held");
            assert!(
                dimmed.color.alpha() < ring(&app).color.alpha(),
                "{write}: cleared"
            );
            // The fade lets go of the focus, and the ring goes.
            ui_testkit::frames(&mut app, 2);
            app.world_mut().entity_mut(w.ringed).remove::<FadeOut>();
            app.update();
            let expected = if write { blue } else { own() };
            assert_eq!(outline(&app, w.ringed), Some(expected), "{write}");
        }
    }

    /// A widget focused for good, whose ring is on a part of it with an
    /// outline of the game's own, the gold one, and under a fade of its
    /// own that is long, and that doesn't take the focus from the widget:
    /// the ring is held under the fade for as long as it runs.
    pub(crate) fn fading_part() -> (App, Entity, Entity) {
        let (mut app, _) = app();
        let world = app.world_mut();
        let widget = world.spawn(Node::default()).id();
        let part = world
            .spawn((Node::default(), FocusIndicator, own(), ChildOf(widget)))
            .id();
        focus(&mut app, Some(widget));
        app.world_mut()
            .entity_mut(part)
            .insert(FadeOut::new(100.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 2);
        (app, widget, part)
    }

    /// Lets the ring go, and the fade, and runs a frame after each.
    pub(crate) fn ring_and_fade_go(app: &mut App, part: Entity) {
        focus(app, None);
        app.world_mut().entity_mut(part).remove::<FadeOut>();
        app.update();
    }

    /// The ring under a fade, as it should be: its width and offset, and
    /// its colour dimmed.
    pub(crate) fn assert_dimmed_ring(app: &App, part: Entity, what: &str) {
        let found = outline(app, part).unwrap();
        let ring = ring(app);
        assert_eq!(
            (found.width, found.offset),
            (ring.width, ring.offset),
            "{what}"
        );
        let alpha = found.color.alpha();
        assert!(alpha < ring.color.alpha() && alpha > 0.0, "{what}: {alpha}");
        assert_eq!(
            found.color.with_alpha(1.0),
            ring.color.with_alpha(1.0),
            "{what}"
        );
    }

    /// One field of a ring written under a fade, as `outline.width =
    /// px(4)` does, is a write of the whole outline as the game found it,
    /// as without a fade: the ring with that width, in the ring's own
    /// colour, not as the fade dimmed it.
    ///
    /// Wrong answer: the write recorded as found, so the fade's dimming is
    /// taken for the game's colour and is the part's for good once the
    /// fade is over. Ruled out by: the ring's full alpha after, the paired
    /// write with no fade beside it the same.
    #[test]
    fn a_field_of_a_ring_written_under_a_fade_is_written_undimmed() {
        let (mut app, _, part) = fading_part();
        app.world_mut().get_mut::<Outline>(part).unwrap().width = px(4);
        app.update();
        assert_dimmed_ring(&app, part, "held");
        ring_and_fade_go(&mut app, part);
        let written = Outline {
            width: px(4),
            ..ring(&app)
        };
        assert_eq!(outline(&app, part), Some(written), "under a fade");

        let (mut unfaded, w) = self::app();
        focus(&mut unfaded, Some(w.ringed));
        unfaded
            .world_mut()
            .get_mut::<Outline>(w.ringed)
            .unwrap()
            .width = px(4);
        unfaded.update();
        focus(&mut unfaded, None);
        assert_eq!(outline(&unfaded, w.ringed), Some(written), "without one");
    }

    /// A ring held under a fade for as long as it runs: restyled, it is
    /// dimmed in the new style; the fade over while it shows, it is the
    /// ring in full; gone while the fade runs, the part's own outline is
    /// dimmed in its place; and an outline taken away under the fade is
    /// held anew, and is gone once the ring goes. The part's own outline
    /// is its own after each.
    ///
    /// Wrong answers: the fade's put back of the ring as it ends taken for
    /// the game's write (ruled out by the gold outline after the fade
    /// ends first); the fade's dimming of a restyled ring taken for the
    /// game's (ruled out by the gold outline after the restyle); and the
    /// fade going on with the ring's colour once the ring goes (ruled out
    /// by the gold, dimmed, in its place).
    #[test]
    fn a_ring_held_under_a_long_fade_follows_the_ring_and_the_fade() {
        let gold_back = |app: &App, part, what: &str| {
            assert_eq!(outline(app, part), Some(own()), "{what}: the part's own");
        };

        // Restyled under the fade.
        let (mut app, _, part) = fading_part();
        let restyled = FocusRing {
            width: px(6),
            offset: px(1),
            color: GREEN,
        };
        app.insert_resource(restyled);
        app.update();
        assert_dimmed_ring(&app, part, "restyled");
        ring_and_fade_go(&mut app, part);
        gold_back(&app, part, "restyled");

        // The fade over first.
        let (mut app, _, part) = fading_part();
        app.world_mut().entity_mut(part).remove::<FadeOut>();
        app.update();
        assert_eq!(outline(&app, part), Some(ring(&app)), "the fade over");
        focus(&mut app, None);
        gold_back(&app, part, "the fade over");

        // The ring gone first.
        let (mut app, _, part) = fading_part();
        focus(&mut app, None);
        let found = outline(&app, part).unwrap();
        assert_eq!((found.width, found.offset), (own().width, own().offset));
        let alpha = found.color.alpha();
        assert!(
            alpha < GOLD.alpha() && alpha > 0.0,
            "the gold dimmed: {alpha}"
        );
        app.world_mut().entity_mut(part).remove::<FadeOut>();
        app.update();
        gold_back(&app, part, "the ring gone");

        // Taken away under the fade.
        let (mut app, _, part) = fading_part();
        app.world_mut().entity_mut(part).remove::<Outline>();
        app.update();
        assert_dimmed_ring(&app, part, "held anew");
        ring_and_fade_go(&mut app, part);
        assert_eq!(outline(&app, part), None, "taken away");
    }

    /// A copy of a ringed widget is, to the ring's rule, a widget spawned
    /// as the game set it, which is not focused: it has the widget's own
    /// outline, and a copy of a bare one none, as a widget the game spawns
    /// beside it, frame by frame, while the widget's ring shows.
    ///
    /// Wrong answers: a copy of the ring the widget shows, which no ring
    /// lets go of (ruled out by the gold outline, and none, on the copies,
    /// as on their twins); and a copy ringed by a holder copied with it
    /// (ruled out by the same).
    #[test]
    fn a_copy_of_a_ringed_widget_is_as_one_spawned_there() {
        let (mut app, w) = app();
        let mut twins = Vec::new();
        for (widget, own) in [(w.ringed, Some(own())), (w.bare, None)] {
            focus(&mut app, Some(widget));
            assert_eq!(outline(&app, widget), Some(ring(&app)), "ringed");
            let copy = app.world_mut().entity_mut(widget).clone_and_spawn();
            let mut fresh = app.world_mut().spawn((Node::default(), FocusIndicator));
            if let Some(own) = own {
                fresh.insert(own);
            }
            twins.push((copy, fresh.id(), own));
        }
        for frame in 0..3 {
            app.update();
            for &(copy, fresh, own) in &twins {
                assert_eq!(outline(&app, copy), outline(&app, fresh), "frame {frame}");
                assert_eq!(outline(&app, copy), own, "frame {frame}: the game's");
            }
        }
    }
}
