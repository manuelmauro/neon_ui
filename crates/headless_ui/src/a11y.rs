//! Naming controls to assistive technology by what they say, and keeping
//! decoration from it.
//!
//! A kit marks the text of a control with [`Names`]: a button's caption, a
//! check box's or an option's label names it, and a dropdown's chosen
//! option is its value. As the text is spawned and changed, the nearest
//! control around it (the nearest with an `AccessibilityNode`) takes it. A
//! control with a caption of its own, or a glyph for a label, can be named
//! by the game with an `AccessibleLabel`.
//!
//! What only decorates, a printed pattern or an ornament, is marked
//! [`Decoration`] and skipped.
//!
//! What screen readers skip is held from them by the rule of
//! [`crate::hold`]: each holder of a node's hidden flag ([`Hidden`]), a
//! decoration, a fade over the node, a carousel page off the keys, holds
//! it set, and the node is met only once none does.

use crate::hold::{self, Holder, Holders, Holds};
use crate::schedule::UiPhase;
use bevy::{a11y::AccessibilityNode, ecs::component::ComponentId, prelude::*};

/// A node that only decorates, a printed pattern or an ornament, which
/// assistive technology skips.
///
/// The mark brings no accessibility node: a decoration has the one Bevy
/// gives it, or none, and while it is marked that node is hidden,
/// whenever it is put in. A node that is hidden stays so as Bevy makes it
/// an image again whenever its image changes, setting its role and label.
/// The mark holds the node's hidden flag, as a
/// [`FadeOut`](crate::anim::FadeOut) over it and a carousel page off the
/// keys do, and the node is shown only when none does: taking the mark
/// off puts the flag back as the node would have it without the mark.
///
/// Mark a leaf: a decoration holds nothing to read. Bevy hangs a node's
/// accessible children under it, so a hidden decoration hides those too,
/// but not what is under a plain node between them, nor anything in a
/// decoration Bevy gives no node.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default, PartialEq)]
#[component(immutable, on_add = hold::seized::<Self>, on_remove = hold::released::<Self>)]
pub struct Decoration;

impl Holder for Decoration {
    type Holds = Hidden;
}

/// The screen readers' hidden flag of a node's `AccessibilityNode`, held
/// set: a field, not a whole component, held by the rule of
/// [`crate::hold`] all the same. Every holder of it on a node shares one
/// record there ([`HeldHidden`]): whether the node would be hidden
/// without any of them, and the set of them. The first holder hides the
/// node; the last to let go shows it again, unless it would be hidden
/// without them.
///
/// The node is held whether or not it has an accessibility node: one put
/// on it while held, by the game or by Bevy, is hidden as it is put
/// there, and recorded as it came. The flag is a field, and a write to it
/// can't be told from a write to the node's label by change tick, so a
/// write in place is known by its value: a node found shown before Bevy
/// builds the accessibility tree was shown by someone else, recorded and
/// hidden again. One hidden by someone else in place looks as held, so
/// is put back as recorded before.
pub(crate) struct Hidden;

/// A node's hidden flag held: the node's one record of it, shared by
/// every holder that holds it there. Put on as the first holder takes the
/// node over, and taken off as the last lets go.
#[derive(Component, Debug)]
pub(crate) struct HeldHidden {
    /// Whether the node would be hidden if no holder held it: as the
    /// latest write by anyone else left it, or, with none, as it was.
    without: bool,
    /// The holders that hold it.
    holders: Holders,
}

/// That the hidden flag's observer and system are added: once, however
/// many holders hold it.
#[derive(Resource)]
struct HiddenObserved;

impl Holds for Hidden {
    fn register(app: &mut App) {
        if app.world().contains_resource::<HiddenObserved>() {
            return;
        }
        app.insert_resource(HiddenObserved)
            .add_observer(hide_new_node)
            .add_systems(PostUpdate, hide_again.in_set(UiPhase::AfterLayout));
    }

    fn seize(node: &mut EntityWorldMut, holder: ComponentId) {
        debug_assert!(
            node.world().contains_resource::<HiddenObserved>(),
            "the hidden flag is held without its observer: `hold::register` its holder"
        );
        if let Some(mut held) = node.get_mut::<HeldHidden>() {
            held.holders.add(holder);
            return;
        }
        let without = node
            .get_mut::<AccessibilityNode>()
            .is_some_and(|mut a11y| hide(&mut a11y));
        node.insert(HeldHidden {
            without,
            holders: Holders::of(holder),
        });
    }

    fn release(node: &mut EntityWorldMut, holder: ComponentId) {
        let Some(mut held) = node.get_mut::<HeldHidden>() else {
            return;
        };
        if !matches!(held.holders.remove(holder), hold::LetGo::Last) {
            return;
        }
        if let Some(held) = node.take::<HeldHidden>()
            && !held.without
            && let Some(mut a11y) = node.get_mut::<AccessibilityNode>()
            && a11y.is_hidden()
        {
            a11y.clear_hidden();
        }
    }
}

/// Hides `a11y`, and says whether it was hidden already.
fn hide(a11y: &mut AccessibilityNode) -> bool {
    if a11y.is_hidden() {
        return true;
    }
    a11y.set_hidden();
    false
}

/// Hides an accessibility node put on a held node, the one Bevy gives it
/// or a new one the game gives it, as it is put there, recording whether
/// it came hidden.
fn hide_new_node(
    insert: On<Insert<AccessibilityNode>>,
    mut nodes: Query<(&mut HeldHidden, &mut AccessibilityNode)>,
) {
    if let Ok((mut held, mut a11y)) = nodes.get_mut(insert.entity) {
        held.without = hide(&mut a11y);
    }
}

/// Hides again each held node that someone showed to screen readers,
/// before Bevy builds the accessibility tree, recording that it would be
/// shown without its holders. Visits only the nodes whose accessibility
/// node was written since it last ran.
fn hide_again(
    mut written: Query<(&mut HeldHidden, &mut AccessibilityNode), Changed<AccessibilityNode>>,
) {
    for (mut held, mut a11y) in &mut written {
        if !a11y.is_hidden() {
            held.without = false;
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

    /// Holders of the hidden flag, each knowing nothing of the others.
    macro_rules! holder {
        ($name:ident) => {
            #[derive(Component, Debug, Default)]
            #[component(on_remove = hold::released::<Self>)]
            struct $name;

            impl Holder for $name {
                type Holds = Hidden;
            }
        };
    }
    holder!(H0);
    holder!(H1);
    holder!(H2);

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
    /// game's latest write while they held it left it: `shown`, shown
    /// before, hidden by a new node the game gave it, stays hidden;
    /// `shut`, hidden before, shown in place by the game, is hidden
    /// again before the tree is built and shown after; `bare`, with no
    /// node as they took it, given a shown one, is hidden as it comes and
    /// shown after. A node beside them, held by the first to let go
    /// alone, is shown as that one lets go.
    ///
    /// Wrong answers: one holder's let go showing a node another still
    /// holds (ruled out by each node hidden after every let go but the
    /// last), and a hold that puts back what it found rather than the
    /// latest write (ruled out by `shown` hidden after, and `shut`
    /// shown after).
    #[test]
    fn holders_of_the_hidden_flag_compose_in_any_order() {
        const ORDERS: [[usize; 3]; 6] = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        for seize in ORDERS {
            for release in ORDERS {
                let mut app = App::new();
                hold::register::<H0>(&mut app);
                hold::register::<H1>(&mut app);
                hold::register::<H2>(&mut app);
                let world = app.world_mut();
                let shown = world.spawn(button()).id();
                let mut node = button();
                node.set_hidden();
                let shut = world.spawn(node).id();
                let bare = world.spawn_empty().id();
                let beside = world.spawn(button()).id();
                let nodes = [shown, shut, bare];
                for which in seize {
                    for node in nodes {
                        holding(&mut app, node, which, true);
                    }
                }
                holding(&mut app, beside, release[0], true);
                let mut renewed = button();
                renewed.set_hidden();
                let world = app.world_mut();
                world.entity_mut(shown).insert(renewed);
                world
                    .get_mut::<AccessibilityNode>(shut)
                    .unwrap()
                    .clear_hidden();
                world.entity_mut(bare).insert(button());
                app.update();
                assert!(nodes.iter().all(|&e| hidden(&app, e)), "held");
                for (n, which) in release.into_iter().enumerate() {
                    for node in nodes.into_iter().chain([beside]) {
                        holding(&mut app, node, which, false);
                    }
                    let last = n == 2;
                    let found = nodes.map(|e| hidden(&app, e));
                    assert_eq!(found, [true, !last, !last], "{seize:?} {release:?} {n}");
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
            .spawn((Node::default(), ImageNode::default(), Decoration))
            .id();
        let later = app
            .world_mut()
            .spawn((Node::default(), ImageNode::default()))
            .id();
        app.update();
        assert!(hidden(&app, made), "made decoration");
        assert!(!hidden(&app, later), "read before it is marked");
        app.world_mut().entity_mut(later).insert(Decoration);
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
        let plain = app.world_mut().spawn((Node::default(), Decoration)).id();
        let image = app
            .world_mut()
            .spawn((Node::default(), ImageNode::default(), Decoration))
            .id();
        app.update();
        for entity in [plain, image] {
            app.world_mut().entity_mut(entity).remove::<Decoration>();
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
            .spawn((Node::default(), ImageNode::default(), Decoration))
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
}
