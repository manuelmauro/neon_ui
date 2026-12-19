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

use crate::anim::Faded;
use bevy::{
    a11y::AccessibilityNode,
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    prelude::*,
};

/// A node that only decorates, a printed pattern or an ornament, which
/// assistive technology skips.
///
/// The mark brings no accessibility node: a decoration has the one Bevy
/// gives it, or none, and while it is marked that node is hidden,
/// whenever it is put in. A node that is hidden stays so as Bevy makes it
/// an image again whenever its image changes, setting its role and label.
/// The mark and a [`FadeOut`](crate::anim::FadeOut) each hold the
/// node's hidden flag, and the node is shown only when neither does:
/// taking the mark off shows it unless a fade still covers it.
///
/// Mark a leaf: a decoration holds nothing to read. Bevy hangs a node's
/// accessible children under it, so a hidden decoration hides those too,
/// but not what is under a plain node between them, nor anything in a
/// decoration Bevy gives no node.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default, PartialEq)]
#[component(immutable, on_insert = hide, on_remove = show)]
pub struct Decoration;

fn hide(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    if let Some(mut node) = world.get_mut::<AccessibilityNode>(entity) {
        node.set_hidden();
    }
}

fn show(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    // A fade holds it hidden too, and shows it as it goes.
    if world.entity(entity).contains::<Faded>() {
        return;
    }
    if let Some(mut node) = world.get_mut::<AccessibilityNode>(entity) {
        node.clear_hidden();
    }
}

/// Hides an accessibility node put on a decoration: the one Bevy gives an
/// image, or a new one a game gives it.
pub(crate) fn hide_new_nodes(
    insert: On<Insert<AccessibilityNode>>,
    mut decorations: Query<&mut AccessibilityNode, With<Decoration>>,
) {
    if let Ok(mut node) = decorations.get_mut(insert.entity) {
        node.set_hidden();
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

/// When controls take their names, in `Update`: a kit that rewrites a
/// control's text in `Update` does it before.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NamingSystems;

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
