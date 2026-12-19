//! Naming controls to assistive technology by what they say, and keeping
//! from it what isn't to be read.
//!
//! A kit marks the text of a control with [`Names`]: a button's caption, a
//! check box's or an option's label names it, and a dropdown's chosen
//! option is its value. As the text is spawned and changed, the nearest
//! control around it (the nearest with an `AccessibilityNode`) takes it. A
//! control with a caption of its own, or a glyph for a label, can be named
//! by the game with an `AccessibleLabel`.
//!
//! What isn't to be read is marked [`HiddenFromScreenReaders`] and
//! skipped: what only decorates, a printed pattern or an ornament, and
//! whatever the game keeps from screen readers for a while.
//!
//! What screen readers skip is held from them by the rule of
//! [`crate::hold`]: each holder of a node's hidden flag ([`HiddenFlag`]),
//! the mark, a fade over the node, a carousel page off the keys, holds it
//! set, and the node is met only once none does.

use crate::hold::{self, Copied, Gone, Kind, Record, Thing};
use crate::schedule::UiPhase;
use bevy::{
    a11y::AccessibilityNode,
    ecs::{
        component::{ComponentCloneBehavior, Immutable, StorageType},
        entity::{ComponentCloneCtx, EntityHashMap, EntityMapper, SourceComponent},
    },
    prelude::*,
};

/// A node screen readers skip while it is marked: one that only
/// decorates, a printed pattern or an ornament, or one the game keeps
/// from them for a while (a button not yet to be used, say).
///
/// The mark brings no accessibility node: a node marked has the one Bevy
/// gives it, or none, and while it is marked that node is hidden,
/// whenever it is put in. A node that is hidden stays so as Bevy makes it
/// an image again whenever its image changes, setting its role and label.
/// The mark holds the node's hidden flag, as a
/// [`FadeOut`](crate::anim::FadeOut) over it and a carousel page off the
/// keys do, and the node is met only when none does: taking the mark off
/// puts the flag back as the node would have it without any of them.
///
/// Hide a node by this mark, not by setting the flag yourself
/// (`AccessibilityNode::set_hidden`), wherever the kit may hold it: under
/// a fade, on a carousel page off the keys. The kit holds the flag set
/// there and knows others' writes to it by their value, so a node hidden
/// in place while it is held looks as held, and is shown again as the
/// last holder lets go if it was shown before. (A node hidden before it
/// is held, or given a new `AccessibilityNode` already hidden, stays
/// hidden.) The mark is a holder like the others, so it holds however
/// they come and go. A node copied with Bevy's entity cloning has a copy
/// marked too, which is as the game had the node once its mark is off.
///
/// Mark a leaf: a node marked holds nothing to read. Bevy hangs a node's
/// accessible children under it, so a hidden node hides those too, but
/// not what is under a plain node between them, nor anything in a marked
/// node Bevy gives no node.
///
/// It needs [`HeadlessUiPlugin`](crate::HeadlessUiPlugin) (or
/// [`AnimPlugin`](crate::anim::AnimPlugin)), added before a node is
/// marked, which sees the writes to what it hides: marked in an app with
/// neither, it panics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default, PartialEq)]
pub struct HiddenFromScreenReaders;

hold::holder!(HiddenFromScreenReaders, HiddenFlag, game, immutable);

/// The screen readers' hidden flag of a node's `AccessibilityNode`, held
/// set: the one field held, not a whole component. Its holders share one
/// record of it on a node, and take it over and let it go, as a whole
/// component's do ([`hold::Record`]): the first holder hides the node; the
/// last to let go shows it again, unless it would be hidden without them.
/// What is its own is what the record keeps, a flag, and how others'
/// writes to it are seen.
///
/// The node is held whether or not it has an accessibility node: one put
/// on it while held, by the game or by Bevy, is hidden as it is put
/// there, and recorded as it came. The flag is a field, and a write to it
/// can't be told from a write to the node's label by change tick, so a
/// write in place is known by its value: a node found shown before Bevy
/// builds the accessibility tree was shown by someone else, recorded and
/// hidden again. One hidden by someone else in place looks as held, so
/// is put back as recorded before.
#[derive(Clone, Debug)]
pub(crate) struct HiddenFlag {
    /// Whether the node would be hidden if no holder held it: as the
    /// latest write by anyone else left it, or, with none, as it was.
    without: bool,
}

impl Thing for HiddenFlag {
    type Kind = Self;
}

impl HiddenFlag {
    /// Records a node held found `shown` as shown by someone else: the
    /// kit only ever hides it. Says whether it was.
    fn see_shown(&mut self, shown: bool) -> bool {
        if shown {
            self.without = false;
        }
        shown
    }
}

/// A node's hidden flag held: the node's one record of it, shared by
/// every holder that holds it there.
type HeldHidden = Record<HiddenFlag>;

impl Kind for HiddenFlag {
    fn watch(app: &mut App) {
        app.init_resource::<Landing>()
            .add_observer(hide_new_node)
            .add_observer(unstand)
            .add_systems(PostUpdate, hide_again.in_set(UiPhase::AfterLayout));
    }

    fn record(world: &World, node: Entity) -> Self {
        let without = world
            .get::<AccessibilityNode>(node)
            .is_some_and(|a11y| a11y.is_hidden());
        HiddenFlag { without }
    }

    /// A write in place, which runs no one's code; and the flag's
    /// stand-in put on beside the accessibility node ([`OwnFlag`]).
    fn hold(node: &mut EntityWorldMut) -> Result<(), Gone> {
        if let Some(mut a11y) = node.get_mut::<AccessibilityNode>() {
            hide(&mut a11y);
        }
        stand_for_flag(node)
    }

    /// What was written meanwhile, in place or by a new accessibility
    /// node, is a change, which [`hide_again`] sees before Bevy builds
    /// the tree next: only the flag's stand-in, which a move takes with
    /// the record, is put back ([`OwnFlag`]).
    fn hold_again(node: &mut EntityWorldMut) -> Result<(), Gone> {
        stand_for_flag(node)
    }

    /// The flag came with the copy's accessibility node, if the clone
    /// wrote one: the hold leaves the node on, so the clone's filter sees
    /// it as on the node as the game set it. A node shown was shown by
    /// someone else: on the node, unseen by [`hide_again`] yet, or on the
    /// copy, by a game's observer as it landed. Only the kit hides it, so
    /// that is exact, and the node needs no look as it is copied. With no
    /// accessibility node written, the node keeps its own flag.
    fn copied(copy: Copied<Self>, world: &World, node: Entity) -> Option<Self> {
        let Copied {
            mut of,
            before,
            held,
            landed,
            ..
        } = copy;
        match world
            .entity(node)
            .get_ref::<AccessibilityNode>()
            .filter(|a11y| a11y.last_changed() == landed)
        {
            Some(a11y) => {
                of.see_shown(!a11y.is_hidden());
                Some(of)
            }
            None => held.then_some(before),
        }
    }

    /// A write in place, which runs no one's code; and the flag's
    /// stand-in taken off ([`OwnFlag`]).
    fn put_back(self, node: &mut EntityWorldMut) -> Result<(), Gone> {
        if node.contains::<OwnFlag>() {
            node.remove::<OwnFlag>();
            hold::there(node)?;
        }
        if !self.without
            && let Some(mut a11y) = node.get_mut::<AccessibilityNode>()
            && a11y.is_hidden()
        {
            a11y.clear_hidden();
        }
        Ok(())
    }
}

/// Hides `a11y`, and says whether it was hidden already: one that was is
/// not written, so not marked changed.
fn hide(a11y: &mut Mut<AccessibilityNode>) -> bool {
    if a11y.is_hidden() {
        return true;
    }
    a11y.set_hidden();
    false
}

/// Hides an accessibility node put on a held node, the one Bevy gives it
/// or a new one the game gives it, as it is put there, recording whether
/// it came hidden, and puts the flag's stand-in on beside it ([`OwnFlag`]).
/// One a clone that keeps what the node has put there comes with the flag
/// the copied node had as the game set it ([`Landing`]).
fn hide_new_node(
    insert: On<Insert<AccessibilityNode>>,
    mut nodes: Query<(&mut HeldHidden, &mut AccessibilityNode, Has<OwnFlag>)>,
    mut landing: ResMut<Landing>,
    mut commands: Commands,
) {
    let entity = insert.entity;
    let Ok((mut record, mut a11y, stands)) = nodes.get_mut(entity) else {
        return;
    };
    let Some(held) = record.held_mut() else {
        return;
    };
    let came_hidden = hide(&mut a11y);
    held.without = landing.0.remove(&entity).unwrap_or(came_hidden);
    if !stands {
        commands.queue(move |world: &mut World| {
            if let Ok(mut node) = world.get_entity_mut(entity) {
                let _gone = stand_for_flag(&mut node);
            }
        });
    }
}

/// Takes the flag's stand-in ([`OwnFlag`]) off a node whose accessibility
/// node is taken off, at the command flush after, unless it has another.
fn unstand(
    remove: On<Remove<AccessibilityNode>>,
    stands: Query<(), With<OwnFlag>>,
    mut commands: Commands,
) {
    let entity = remove.entity;
    if stands.contains(entity) {
        commands.queue(move |world: &mut World| {
            if let Ok(mut node) = world.get_entity_mut(entity)
                && !node.contains::<AccessibilityNode>()
            {
                node.remove::<OwnFlag>();
            }
        });
    }
}

/// A held node's stand-in, to Bevy's entity cloning, for its hidden flag
/// as the game set it: on the node while a record holds it and it has an
/// accessibility node, and never without one. A clone that keeps what the
/// node it lands on has (Bevy's `InsertMode::Keep`) writes neither a
/// record nor an accessibility node over one that has them; onto a held
/// node with no accessibility node it writes the copied node's, as the
/// hold shows it, hidden, and leaves the node's own record, which would
/// record it as it comes. Bevy gives a clone behaviour no insert mode
/// (`ComponentCloneCtx`): the stand-in, which the clone skips onto a node
/// that has an accessibility node, is copied exactly when that is
/// written, and sets aside for it the copied node's flag as the game set
/// it ([`Landing`]). It writes nothing of itself ([`own_flag_copied`]).
#[derive(Debug)]
pub(crate) struct OwnFlag;

impl Component for OwnFlag {
    const STORAGE_TYPE: StorageType = StorageType::SparseSet;
    type Mutability = Immutable;

    fn clone_behavior() -> ComponentCloneBehavior {
        ComponentCloneBehavior::Custom(own_flag_copied)
    }
}

/// Puts the flag's stand-in ([`OwnFlag`]) on `node`, if a record holds it
/// and it has an accessibility node.
fn stand_for_flag(node: &mut EntityWorldMut) -> Result<(), Gone> {
    if node.contains::<OwnFlag>()
        || !node.contains::<AccessibilityNode>()
        || !node.get::<HeldHidden>().is_some_and(|r| r.held().is_some())
    {
        return Ok(());
    }
    node.insert(OwnFlag);
    hold::there(node)
}

/// How Bevy's entity cloning copies the flag's stand-in ([`OwnFlag`]): it
/// writes none, and, onto a held node whose record the clone left alone,
/// sets aside the copied node's flag as the game set it for the
/// accessibility node the clone writes there ([`hide_new_node`]), until
/// the command flush the clone makes.
fn own_flag_copied(_own: &SourceComponent, ctx: &mut ComponentCloneCtx) {
    let (node, copy) = (ctx.source(), ctx.target());
    ctx.queue_deferred(move |world: &mut World, _: &mut dyn EntityMapper| {
        let Some(game) = hold::stand_in_copied::<HiddenFlag>(world, node, copy) else {
            return;
        };
        world.resource_mut::<Landing>().0.insert(copy, game.without);
        world.commands().queue(move |world: &mut World| {
            world.resource_mut::<Landing>().0.remove(&copy);
        });
    });
}

/// The hidden flag of the node a clone copies, as the game set it, by the
/// held node it lands on, whose record the clone left alone, for the
/// accessibility node it writes there, from when the clone reads it until
/// it writes ([`own_flag_copied`]).
#[derive(Resource, Default)]
struct Landing(EntityHashMap<bool>);

/// Hides again each held node that someone showed to screen readers,
/// before Bevy builds the accessibility tree, recording that it would be
/// shown without its holders. Visits only the nodes whose accessibility
/// node was written since it last ran.
fn hide_again(
    mut written: Query<(&mut HeldHidden, &mut AccessibilityNode), Changed<AccessibilityNode>>,
) {
    for (mut record, mut a11y) in &mut written {
        if !a11y.is_hidden()
            && let Some(held) = record.held_mut()
            && held.see_shown(true)
        {
            a11y.set_hidden();
        }
    }
}

/// Which of its control's properties a text gives to assistive
/// technology: what the control is called (a button's caption, a check
/// box's or an option's label), or its value (a dropdown's chosen option).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub enum Names {
    #[default]
    Label,
    Value,
}

/// Tells assistive technology what each control says: each text marked
/// [`Names`], as it is spawned and changed, is the label or value of the
/// nearest control around it.
pub(crate) fn name_controls(
    texts: Query<(Entity, &Text, &Names), Changed<Text>>,
    parents: Query<&ChildOf>,
    mut controls: Query<&mut AccessibilityNode>,
) {
    for (entity, text, names) in &texts {
        let Some(control) = parents
            .iter_ancestors(entity)
            .find(|&e| controls.contains(e))
        else {
            continue;
        };
        let Ok(mut node) = controls.get_mut(control) else {
            continue;
        };
        match names {
            Names::Label if node.label() != Some(text.0.as_str()) => {
                node.set_label(text.0.clone());
            }
            Names::Value if node.value() != Some(text.0.as_str()) => {
                node.set_value(text.0.clone());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use accesskit::Role;
    use ui_testkit::layout_app;

    use super::*;
    use crate::HeadlessUiPlugin;

    fn hidden(app: &App, entity: Entity) -> bool {
        app.world()
            .get::<AccessibilityNode>(entity)
            .unwrap()
            .is_hidden()
    }

    // Holders of the hidden flag, each knowing nothing of the others.
    hold::test_holder!(H0, HiddenFlag);
    hold::test_holder!(H1, HiddenFlag);
    hold::test_holder!(H2, HiddenFlag);

    /// Has holder `which` hold `node`, or let go of it.
    fn holding(app: &mut App, node: Entity, which: usize, on: bool) {
        let node = app.world_mut().entity_mut(node);
        match which {
            0 => hold::holding::<H0>(on)(node),
            1 => hold::holding::<H1>(on)(node),
            _ => hold::holding::<H2>(on)(node),
        }
        app.world_mut().flush();
    }

    fn button() -> AccessibilityNode {
        AccessibilityNode::from(accesskit::Node::new(Role::Button))
    }

    /// Three holders hold the hidden flag in any order, and a node is
    /// shown only once all three have let go, in any order, as the
    /// game's latest write while they held it left it, whether it wrote
    /// before the others joined or after: `shown`, shown before, hidden
    /// by a new node the game gave it once the first held it, stays
    /// hidden; `bare`, with no node as the first took it, given a shown
    /// one then, is hidden as it comes and shown after; `shut`, hidden
    /// before, shown in place by the game once all held it, is hidden
    /// again before the tree is built and shown after; `quiet`, shown
    /// before and never written, is shown after. A node beside them, held
    /// by the first to let go alone, is shown as that one lets go.
    ///
    /// Wrong answers: one holder's let go showing a node another still
    /// holds (ruled out by each node hidden after every let go but the
    /// last); a hold that puts back what it found rather than the latest
    /// write (ruled out by `shown` hidden after, and `shut` shown after);
    /// and a holder that records the node anew as it joins, taking the
    /// hold's own hiding for the node's (ruled out by `bare` and `quiet`
    /// shown after).
    #[test]
    fn holders_of_the_hidden_flag_compose_in_any_order() {
        use hold::ORDERS;
        for seize in ORDERS {
            for release in ORDERS {
                let mut app = App::new();
                hold::watch::<H0>(&mut app);
                let world = app.world_mut();
                let shown = world.spawn(button()).id();
                let mut node = button();
                node.set_hidden();
                let shut = world.spawn(node).id();
                let bare = world.spawn_empty().id();
                let quiet = world.spawn(button()).id();
                let beside = world.spawn(button()).id();
                let nodes = [shown, shut, bare, quiet];
                let hold_all = |app: &mut App, which| {
                    for node in nodes {
                        holding(app, node, which, true);
                    }
                };
                hold_all(&mut app, seize[0]);
                let mut renewed = button();
                renewed.set_hidden();
                let world = app.world_mut();
                world.entity_mut(shown).insert(renewed);
                world.entity_mut(bare).insert(button());
                app.update();
                hold_all(&mut app, seize[1]);
                hold_all(&mut app, seize[2]);
                holding(&mut app, beside, release[0], true);
                app.world_mut()
                    .get_mut::<AccessibilityNode>(shut)
                    .unwrap()
                    .clear_hidden();
                app.update();
                assert!(nodes.iter().all(|&e| hidden(&app, e)), "held");
                for (n, which) in release.into_iter().enumerate() {
                    for node in nodes.into_iter().chain([beside]) {
                        holding(&mut app, node, which, false);
                    }
                    let last = n == 2;
                    let found = nodes.map(|e| hidden(&app, e));
                    assert_eq!(
                        found,
                        [true, !last, !last, !last],
                        "{seize:?} {release:?} {n}"
                    );
                    assert!(!hidden(&app, beside), "beside");
                }
                assert!(app.world().get::<HeldHidden>(shut).is_none());
            }
        }
    }

    /// An image marked as decoration is hidden, whether it is made so or
    /// marked after Bevy made it an image, and stays hidden as its image
    /// changes and Bevy makes it an image again.
    ///
    /// Wrong answer: hiding only a node the mark brings into the tree,
    /// which leaves one Bevy already made an image read (ruled out by the
    /// image marked after).
    #[test]
    fn decoration_is_hidden_while_marked() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let made = app
            .world_mut()
            .spawn((
                Node::default(),
                ImageNode::default(),
                HiddenFromScreenReaders,
            ))
            .id();
        let later = app
            .world_mut()
            .spawn((Node::default(), ImageNode::default()))
            .id();
        app.update();
        assert!(hidden(&app, made), "made decoration");
        assert!(!hidden(&app, later), "read before it is marked");
        app.world_mut()
            .entity_mut(later)
            .insert(HiddenFromScreenReaders);
        assert!(hidden(&app, later), "marked after");
        for entity in [made, later] {
            let mut image = app.world_mut().get_mut::<ImageNode>(entity).unwrap();
            image.set_changed();
        }
        app.update();
        for entity in [made, later] {
            let node = app.world().get::<AccessibilityNode>(entity).unwrap();
            assert_eq!(node.role(), Role::Image, "made an image again");
            assert!(node.is_hidden(), "{entity} hidden as its image changes");
        }
    }

    /// Taking the mark off leaves a node as Bevy has it without the mark:
    /// an image is read, as an image, and a node Bevy gives no place in
    /// the tree has none.
    ///
    /// Wrong answer: a mark that brings a node of its own, left behind as
    /// an empty node of no role, read, once the mark is off (ruled out by
    /// the plain node).
    #[test]
    fn unmarked_a_node_is_as_bevy_has_it() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let plain = app
            .world_mut()
            .spawn((Node::default(), HiddenFromScreenReaders))
            .id();
        let image = app
            .world_mut()
            .spawn((
                Node::default(),
                ImageNode::default(),
                HiddenFromScreenReaders,
            ))
            .id();
        app.update();
        for entity in [plain, image] {
            app.world_mut()
                .entity_mut(entity)
                .remove::<HiddenFromScreenReaders>();
        }
        app.update();
        assert!(
            app.world().get::<AccessibilityNode>(plain).is_none(),
            "the plain node"
        );
        let node = app.world().get::<AccessibilityNode>(image).unwrap();
        assert_eq!(node.role(), Role::Image, "the image");
        assert!(!node.is_hidden(), "the image");
    }

    /// A node the game hid before it was marked stays hidden once the
    /// mark is off; one it showed is shown.
    ///
    /// Wrong answer: a mark that shows every node as it is taken off
    /// (ruled out by the node hidden before). The control: the node
    /// shown before.
    #[test]
    fn unmarked_a_node_is_as_the_game_had_it() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let mut shut = AccessibilityNode::from(accesskit::Node::new(Role::Button));
        shut.set_hidden();
        let shut = app.world_mut().spawn((Node::default(), shut)).id();
        let open = app
            .world_mut()
            .spawn((Node::default(), bevy::ui_widgets::Button))
            .id();
        app.update();
        for entity in [shut, open] {
            app.world_mut()
                .entity_mut(entity)
                .insert(HiddenFromScreenReaders);
        }
        app.update();
        assert!(hidden(&app, shut) && hidden(&app, open), "marked");
        for entity in [shut, open] {
            app.world_mut()
                .entity_mut(entity)
                .remove::<HiddenFromScreenReaders>();
        }
        app.update();
        assert!(hidden(&app, shut), "hidden before it was marked");
        assert!(!hidden(&app, open), "shown before it was marked");
    }

    /// A node the game marks again from its observer of the mark taken
    /// off stays hidden, marked; one beside it, whose mark is taken off
    /// alike and left off, is shown.
    ///
    /// Wrong answer: a mark counted out of the node's record only at a
    /// command after it is gone, after the game's mark put back has found
    /// itself counted already, so that the node is shown though marked.
    /// Ruled out by: the node hidden after, and the one beside shown.
    #[test]
    fn a_mark_put_back_as_it_is_taken_off_keeps_the_node_hidden() {
        #[derive(Resource)]
        struct Once;
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let world = app.world_mut();
        let marked = world
            .spawn((Node::default(), bevy::ui_widgets::Button))
            .id();
        let beside = world
            .spawn((Node::default(), bevy::ui_widgets::Button))
            .id();
        world.add_observer(
            move |e: On<Remove<HiddenFromScreenReaders>>, o: Option<Res<Once>>, mut c: Commands| {
                if e.entity == marked && o.is_some() {
                    c.remove_resource::<Once>();
                    c.entity(marked).insert(HiddenFromScreenReaders);
                }
            },
        );
        app.update();
        for entity in [marked, beside] {
            app.world_mut()
                .entity_mut(entity)
                .insert(HiddenFromScreenReaders);
        }
        app.update();
        assert!(hidden(&app, marked) && hidden(&app, beside), "marked");
        app.world_mut().insert_resource(Once);
        for entity in [marked, beside] {
            app.world_mut()
                .entity_mut(entity)
                .remove::<HiddenFromScreenReaders>();
        }
        app.update();
        assert!(
            app.world()
                .entity(marked)
                .contains::<HiddenFromScreenReaders>(),
            "marked again"
        );
        assert!(hidden(&app, marked), "hidden while marked");
        assert!(!hidden(&app, beside), "beside: shown once unmarked");
    }

    /// Marked in an app without the kit, a node panics, naming the
    /// plugin the mark needs, in every build: it can't hide what it
    /// doesn't see.
    ///
    /// Wrong answer: a mark that hides the node as it is put on, and
    /// leaves the accessibility node Bevy gives it later read. Ruled out
    /// by: the panic.
    #[test]
    #[should_panic(expected = "needs `HeadlessUiPlugin`")]
    fn marked_without_the_kit_a_node_says_what_it_needs() {
        let mut app = App::new();
        app.world_mut().spawn((
            AccessibilityNode::from(accesskit::Node::new(Role::Image)),
            HiddenFromScreenReaders,
        ));
        app.update();
    }

    /// A decoration given a new accessibility node, by the game or by a
    /// command of Bevy's that lands after the mark, is hidden all the same.
    ///
    /// Wrong answer: hiding the node there is as the mark goes on, which
    /// leaves the new one read (ruled out by the decoration). The control:
    /// an image that isn't decoration, given the same node, is read.
    #[test]
    fn a_decoration_given_a_new_node_is_hidden() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let decoration = app
            .world_mut()
            .spawn((
                Node::default(),
                ImageNode::default(),
                HiddenFromScreenReaders,
            ))
            .id();
        let image = app
            .world_mut()
            .spawn((Node::default(), ImageNode::default()))
            .id();
        app.update();
        for entity in [decoration, image] {
            app.world_mut()
                .entity_mut(entity)
                .insert(AccessibilityNode::from(accesskit::Node::new(Role::Image)));
        }
        app.update();
        assert!(hidden(&app, decoration), "the decoration");
        assert!(!hidden(&app, image), "the image");
    }

    /// A node already hidden that a holder takes over is not written: a
    /// reader of its changes, Bevy's accessibility tree among them, sees
    /// none. One shown, taken over beside it, is hidden, and seen so.
    ///
    /// Wrong answer: a hold that opens the node's accessibility node to
    /// write whether or not it hides it, which marks it changed. Ruled
    /// out by: no change on the hidden node, and one on the shown node.
    #[test]
    fn a_node_hidden_already_is_taken_over_unwritten() {
        #[derive(Resource, Default)]
        struct Written(Vec<Entity>);
        fn written(nodes: Query<Entity, Changed<AccessibilityNode>>, mut seen: ResMut<Written>) {
            seen.0.extend(&nodes);
        }
        let mut app = App::new();
        hold::watch::<H0>(&mut app);
        app.init_resource::<Written>().add_systems(Update, written);
        let shown = app.world_mut().spawn(button()).id();
        let mut node = button();
        node.set_hidden();
        let shut = app.world_mut().spawn(node).id();
        app.update();
        app.world_mut().resource_mut::<Written>().0.clear();
        holding(&mut app, shut, 0, true);
        holding(&mut app, shown, 0, true);
        app.update();
        assert_eq!(app.world().resource::<Written>().0, [shown]);
        assert!(hidden(&app, shut) && hidden(&app, shown));
    }

    /// A node already hidden that a game shows in place from its observer
    /// of a holder landing is shown once the holder lets go: the game's
    /// write is the latest. One beside it, hidden alike and not written,
    /// stays hidden.
    ///
    /// Wrong answer: a node recorded as its holder lands, before the
    /// game's observer of the landing runs, so that its write is lost.
    /// Ruled out by: the node shown after, and the one beside hidden.
    #[test]
    fn shown_in_place_as_the_holder_lands_is_shown_after() {
        let mut app = App::new();
        hold::watch::<H0>(&mut app);
        let world = app.world_mut();
        let mut shut = button();
        shut.set_hidden();
        let node = world.spawn(shut.clone()).id();
        let beside = world.spawn(shut).id();
        world.add_observer(
            move |e: On<Insert<H0>>, mut nodes: Query<&mut AccessibilityNode>| {
                if e.entity == node {
                    nodes.get_mut(node).unwrap().clear_hidden();
                }
            },
        );
        world.flush();
        for entity in [node, beside] {
            holding(&mut app, entity, 0, true);
        }
        app.update();
        assert!(hidden(&app, node) && hidden(&app, beside), "held");
        for entity in [node, beside] {
            holding(&mut app, entity, 0, false);
        }
        assert!(!hidden(&app, node), "shown by the game");
        assert!(hidden(&app, beside), "beside: hidden before");
    }

    /// A mark a game takes off with the components it requires
    /// (`remove_with_requires`), which takes the record its holders share
    /// with it, lets go: a node marked alone is shown; one a holder of the
    /// kit's holds too stays hidden until that one lets go too.
    ///
    /// Wrong answer: a record taken off with the mark's requirements, gone
    /// for good, so that the node is hidden for good. Ruled out by: both
    /// nodes shown, the second only once its other holder lets go.
    #[test]
    fn a_mark_taken_off_with_its_requirements_lets_go() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        hold::watch::<H0>(&mut app);
        let world = app.world_mut();
        let alone = world
            .spawn((Node::default(), bevy::ui_widgets::Button))
            .id();
        let shared = world
            .spawn((Node::default(), bevy::ui_widgets::Button))
            .id();
        app.update();
        for entity in [alone, shared] {
            app.world_mut()
                .entity_mut(entity)
                .insert(HiddenFromScreenReaders);
        }
        holding(&mut app, shared, 0, true);
        app.update();
        assert!(hidden(&app, alone) && hidden(&app, shared), "marked");
        for entity in [alone, shared] {
            app.world_mut()
                .entity_mut(entity)
                .remove_with_requires::<HiddenFromScreenReaders>();
        }
        app.update();
        assert!(!hidden(&app, alone), "alone: shown");
        assert!(hidden(&app, shared), "shared: held on");
        holding(&mut app, shared, 0, false);
        app.update();
        assert!(!hidden(&app, shared), "shared: shown once let go");
    }

    /// A marked node copied with Bevy's entity cloning has a marked copy,
    /// hidden as the node is, which is as the game had it once its mark is
    /// taken off: shown if the game showed the node, hidden if the game
    /// hid it before marking it. The nodes themselves stay marked and
    /// hidden.
    ///
    /// Wrong answers: a copy recorded anew as it lands, taking the mark's
    /// hiding for the game's, so that it is hidden for good (ruled out by
    /// the open copy shown once unmarked); a copy shown as it is unmarked
    /// whatever the game had (ruled out by the shut copy hidden); and a
    /// mark not copied, so that the copy is shown at once (ruled out by
    /// both copies marked and hidden before).
    ///
    /// And a node the game hid before marking it, and then showed in place
    /// just before it was copied, before the kit saw it shown, has a copy
    /// shown once unmarked. Wrong answer: a copy that keeps what the node's
    /// record said, missing the write the clone brought (ruled out by the
    /// lit copy shown).
    #[test]
    fn a_copy_of_a_marked_node_is_as_the_game_had_it_once_unmarked() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let shut_node = || {
            let mut node = AccessibilityNode::from(accesskit::Node::new(Role::Button));
            node.set_hidden();
            node
        };
        let shut = app.world_mut().spawn((Node::default(), shut_node())).id();
        let lit = app.world_mut().spawn((Node::default(), shut_node())).id();
        let open = app
            .world_mut()
            .spawn((Node::default(), bevy::ui_widgets::Button))
            .id();
        app.update();
        for entity in [shut, lit, open] {
            app.world_mut()
                .entity_mut(entity)
                .insert(HiddenFromScreenReaders);
        }
        app.update();
        app.world_mut()
            .get_mut::<AccessibilityNode>(lit)
            .unwrap()
            .clear_hidden();
        let copies = [shut, lit, open].map(|entity| {
            let mut commands = app.world_mut().commands();
            let copy = commands.entity(entity).clone_and_spawn().id();
            app.world_mut().flush();
            copy
        });
        app.update();
        for copy in copies {
            assert!(
                app.world()
                    .entity(copy)
                    .contains::<HiddenFromScreenReaders>(),
                "the copy marked"
            );
            assert!(hidden(&app, copy), "the copy hidden while marked");
        }
        for copy in copies {
            app.world_mut()
                .entity_mut(copy)
                .remove::<HiddenFromScreenReaders>();
        }
        app.update();
        let [shut_copy, lit_copy, open_copy] = copies;
        assert!(!hidden(&app, open_copy), "the open copy shown");
        assert!(hidden(&app, shut_copy), "the shut copy hidden");
        assert!(!hidden(&app, lit_copy), "the lit copy shown");
        assert!(hidden(&app, shut) && hidden(&app, open), "the nodes marked");
    }

    /// A marked node with no accessibility node copied over a node shown
    /// to screen readers (Bevy's `clone_entity` onto an entity that is
    /// there) marks it, and the node is hidden at once, before Bevy builds
    /// the tree; once the mark is taken off it is shown again, as the
    /// marked node would be.
    ///
    /// Wrong answer: a copy that holds only what the clone wrote, leaving
    /// the node's own accessibility node shown while it is marked (ruled
    /// out by the node hidden as the clone's commands are applied).
    #[test]
    fn a_mark_copied_over_a_shown_node_hides_it() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let marked = app
            .world_mut()
            .spawn((Node::default(), HiddenFromScreenReaders))
            .id();
        let shown = app
            .world_mut()
            .spawn((Node::default(), bevy::ui_widgets::Button))
            .id();
        app.update();
        assert!(!hidden(&app, shown), "shown before");
        bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut()).clone_entity(marked, shown);
        app.world_mut().flush();
        assert!(hidden(&app, shown), "hidden as the copy lands");
        app.world_mut()
            .entity_mut(shown)
            .remove::<HiddenFromScreenReaders>();
        app.update();
        assert!(!hidden(&app, shown), "shown once unmarked");
    }

    /// A marked node the game hid, copied over a node shown to screen
    /// readers by a clone that leaves the accessibility node out, marks
    /// it, and the node is hidden while marked and shown once unmarked:
    /// its own accessibility node, which the clone left as it was.
    ///
    /// Wrong answer: the marked node's flag put on the other's own
    /// accessibility node, which the clone was told to leave alone, so
    /// that it is hidden once unmarked (ruled out by it shown).
    #[test]
    fn a_mark_copied_without_its_accessibility_node_leaves_the_others() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let mut shut = AccessibilityNode::from(accesskit::Node::new(Role::Button));
        shut.set_hidden();
        let marked = app
            .world_mut()
            .spawn((Node::default(), shut, HiddenFromScreenReaders))
            .id();
        let shown = app
            .world_mut()
            .spawn((Node::default(), bevy::ui_widgets::Button))
            .id();
        app.update();
        bevy::ecs::entity::EntityCloner::build_opt_out(app.world_mut())
            .deny::<AccessibilityNode>()
            .clone_entity(marked, shown);
        app.world_mut().flush();
        app.update();
        assert!(hidden(&app, shown), "hidden while marked");
        app.world_mut()
            .entity_mut(shown)
            .remove::<HiddenFromScreenReaders>();
        app.update();
        assert!(!hidden(&app, shown), "its own, shown, once unmarked");
    }

    /// A node the game shows to screen readers, held hidden, copied over
    /// another by a clone that leaves the accessibility node out (a deny)
    /// or keeps what the other has (Bevy's `InsertMode::Keep`), leaves the
    /// other its own, shown or hidden, or none, once every holder lets go
    /// of it; and onto one with none, the clone keeping, gives it the
    /// node's as the game set it, shown, whether a holder of the other's
    /// holds it or none does. Copied with neither, it gives it the node's,
    /// shown.
    ///
    /// Wrong answers: the node's flag put on the other's own (ruled out by
    /// the hidden one hidden after a deny or a keep); and the flag as the
    /// held node shows it, hidden, taken for the game's, as an
    /// accessibility node put on a held node is recorded as it comes
    /// (ruled out by one with none, held, then let go of, shown after a
    /// keep).
    #[test]
    fn a_copy_has_the_flag_the_clone_was_told_to_copy_as_the_game_set_it() {
        use bevy::ecs::{bundle::InsertMode, entity::EntityCloner};
        let shut = || {
            let mut node = button();
            node.set_hidden();
            node
        };
        // What the other has of its own: none, shown, hidden.
        let owns: [Option<fn() -> AccessibilityNode>; 3] = [None, Some(button), Some(shut)];
        for how in ["deny", "keep", "replace"] {
            for held in [false, true] {
                for (which, own) in owns.iter().enumerate() {
                    let mut app = layout_app(400, 800, HeadlessUiPlugin);
                    let node = app.world_mut().spawn((Node::default(), button())).id();
                    holding(&mut app, node, 0, true);
                    let other = app.world_mut().spawn(Node::default()).id();
                    if let Some(own) = own {
                        app.world_mut().entity_mut(other).insert(own());
                    }
                    if held {
                        holding(&mut app, other, 1, true);
                    }
                    app.update();
                    let mut cloner = EntityCloner::build_opt_out(app.world_mut());
                    match how {
                        "deny" => {
                            cloner.deny::<AccessibilityNode>();
                        }
                        "keep" => {
                            cloner.insert_mode(InsertMode::Keep);
                        }
                        _ => {}
                    }
                    cloner.clone_entity(node, other);
                    app.world_mut().flush();
                    app.update();
                    if held {
                        holding(&mut app, other, 1, false);
                        app.update();
                    }
                    let at = format!("{how} held {held} own {which}");
                    let has = app.world().get::<AccessibilityNode>(other);
                    match (how, which) {
                        ("deny", 0) => assert!(has.is_none(), "{at}: none"),
                        ("replace", _) | ("keep", 0) | (_, 1) => {
                            assert!(!hidden(&app, other), "{at}: shown");
                        }
                        _ => assert!(hidden(&app, other), "{at}: its own, hidden"),
                    }
                }
            }
        }
    }

    /// A marked node the game shows to screen readers, copied by an
    /// opt-in clone that allows the mark and the accessibility node, has
    /// a copy hidden while marked and shown once unmarked, as the game had
    /// the node; one that allows only the mark, copied over a node the
    /// game hid, leaves that node its own, hidden once unmarked.
    ///
    /// Wrong answers: the flag as the marked node shows it, hidden, taken
    /// for the game's (ruled out by the copy shown once unmarked); and the
    /// marked node's flag put on the other's own, which the clone wasn't
    /// told to copy (ruled out by it hidden once unmarked).
    #[test]
    fn a_mark_copied_by_an_allow_is_as_the_game_had_it() {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let marked = app
            .world_mut()
            .spawn((Node::default(), button(), HiddenFromScreenReaders))
            .id();
        let mut shut = button();
        shut.set_hidden();
        let other = app.world_mut().spawn((Node::default(), shut)).id();
        app.update();
        let copy = app
            .world_mut()
            .entity_mut(marked)
            .clone_and_spawn_with_opt_in(|builder| {
                builder.allow::<(HiddenFromScreenReaders, AccessibilityNode)>();
            });
        bevy::ecs::entity::EntityCloner::build_opt_in(app.world_mut())
            .allow::<HiddenFromScreenReaders>()
            .clone_entity(marked, other);
        app.world_mut().flush();
        app.update();
        assert!(hidden(&app, copy) && hidden(&app, other), "hidden marked");
        for entity in [copy, other] {
            app.world_mut()
                .entity_mut(entity)
                .remove::<HiddenFromScreenReaders>();
        }
        app.update();
        assert!(!hidden(&app, copy), "the copy shown once unmarked");
        assert!(hidden(&app, other), "the other's own, hidden");
    }
}
