//! Naming controls to assistive technology by what they say.
//!
//! A kit marks the text of a control with [`Names`]: a button's caption, a
//! check box's or an option's label names it, and a dropdown's chosen
//! option is its value. As the text is spawned and changed, the nearest
//! control around it (the nearest with an `AccessibilityNode`) takes it. A
//! control with a caption of its own, or a glyph for a label, can be named
//! by the game with an `AccessibleLabel`.

use bevy::{a11y::AccessibilityNode, prelude::*};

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
