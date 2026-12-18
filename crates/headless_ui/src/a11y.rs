//! Naming controls to assistive technology by what they say.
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

use bevy::{
    a11y::AccessibilityNode,
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    prelude::*,
};

/// A node that only decorates, a printed pattern or an ornament, which
/// assistive technology skips, with everything in it.
///
/// It is hidden, rather than left out of the tree: Bevy gives every node
/// whose image changes a place in the tree, as an image, but changes only
/// its role, so the node stays hidden.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default, PartialEq)]
#[require(AccessibilityNode)]
#[component(on_insert = hide, on_remove = show)]
pub struct Decoration;

fn hide(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    if let Some(mut node) = world.get_mut::<AccessibilityNode>(entity) {
        node.set_hidden();
    }
}

fn show(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    if let Some(mut node) = world.get_mut::<AccessibilityNode>(entity) {
        node.clear_hidden();
    }
}

/// Hides an accessibility node put on a decoration after its mark: one a
/// game gives it, or one Bevy queued before the mark went on.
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

    /// A node marked as decoration is hidden, whether it is made so or
    /// marked after it was read, and read again once the mark is taken
    /// off, keeping what it was.
    ///
    /// Wrong answer: hiding only a node the mark brings into the tree,
    /// which leaves one Bevy already made an image read (ruled out by the
    /// node marked after).
    #[test]
    fn decoration_is_hidden_while_marked() {
        let mut world = World::new();
        let made = world.spawn(Decoration).id();
        assert!(world.get::<AccessibilityNode>(made).unwrap().is_hidden());
        let image = world
            .spawn(AccessibilityNode::from(accesskit::Node::new(Role::Image)))
            .id();
        let is_hidden = |world: &World| world.get::<AccessibilityNode>(image).unwrap().is_hidden();
        assert!(!is_hidden(&world), "read before it is marked");
        world.entity_mut(image).insert(Decoration);
        assert!(is_hidden(&world), "marked after");
        world.entity_mut(image).remove::<Decoration>();
        assert!(!is_hidden(&world), "unmarked");
        let node = world.get::<AccessibilityNode>(image).unwrap();
        assert_eq!(node.role(), Role::Image, "still what it was");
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
