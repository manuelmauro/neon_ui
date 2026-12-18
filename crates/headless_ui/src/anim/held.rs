//! What a fade holds back of a node besides its colours, by the rule of
//! [`crate::hold`]: how it takes the pointer, where it is in the tab
//! order, whether it is on the arrows; and whether screen readers see it,
//! a field of a component, held by a rule of its own ([`Hidden`]).

use bevy::{
    a11y::AccessibilityNode, input_focus::tab_navigation::TabIndex, picking::Pickable, prelude::*,
    ui::auto_directional_navigation::AutoDirectionalNavigation,
};

use super::Faded;
use crate::a11y::Decoration;
use crate::hold::{Holder, Holds};

impl Holds<Pickable> for Faded {
    fn holder(&mut self) -> &mut Holder<Pickable> {
        &mut self.pickable
    }
}

impl Holds<TabIndex> for Faded {
    fn holder(&mut self) -> &mut Holder<TabIndex> {
        &mut self.tab_index
    }
}

impl Holds<AutoDirectionalNavigation> for Faded {
    fn holder(&mut self) -> &mut Holder<AutoDirectionalNavigation> {
        &mut self.directional
    }
}

/// Whether screen readers see a node under a fade: the fade holds its
/// `AccessibilityNode`, whenever it has one, hidden, and records whether
/// the node would be hidden without the fade.
///
/// The flag is a field, and a write to the component can't be told from
/// a write to its label by change tick, so a write is known by its value:
/// a node found shown under the fade was shown by someone else, and one
/// put on it is as it was put. A node hidden by someone else under the
/// fade, in place, looks as the fade holds it, so is shown again when
/// the fade goes, if it was shown before. A [`Decoration`] holds the
/// flag too, and the node is shown only when neither holds it: the fade
/// takes no decoration's hiding for the node's own.
#[derive(Debug, Default)]
pub(super) struct Hidden {
    /// Whether the node would be hidden without the fade, by its own
    /// wish or Bevy's: the decorations' aside.
    without: bool,
}

impl Hidden {
    /// Takes `node` over, as a fade comes to cover it.
    pub(super) fn seize(node: &mut EntityWorldMut) -> Self {
        let decorated = node.contains::<Decoration>();
        let Some(mut a11y) = node.get_mut::<AccessibilityNode>() else {
            return Hidden::default();
        };
        Hidden {
            without: Self::hide(&mut a11y, decorated),
        }
    }

    /// Hides `a11y` and says whether it was hidden by its own wish.
    fn hide(a11y: &mut AccessibilityNode, decorated: bool) -> bool {
        if a11y.is_hidden() {
            return !decorated;
        }
        a11y.set_hidden();
        false
    }

    /// Shows `node`, which no fade covers any more, if it was shown
    /// without the fade and no decoration hides it.
    pub(super) fn put_back(self, node: &mut EntityWorldMut) {
        if self.without || node.contains::<Decoration>() {
            return;
        }
        if let Some(mut a11y) = node.get_mut::<AccessibilityNode>()
            && a11y.is_hidden()
        {
            a11y.clear_hidden();
        }
    }
}

/// Hides an accessibility node put on a node under a fade, as it is put
/// there, recording whether it came hidden.
pub(super) fn hide_new_node(
    insert: On<Insert<AccessibilityNode>>,
    mut nodes: Query<(&mut Faded, &mut AccessibilityNode, Has<Decoration>)>,
) {
    if let Ok((mut faded, mut a11y, decorated)) = nodes.get_mut(insert.entity) {
        faded.hidden.without = Hidden::hide(&mut a11y, decorated);
    }
}

/// Hides again each node under a fade that someone showed to screen
/// readers, before Bevy builds the accessibility tree. Visits only the
/// nodes whose accessibility node was written since it last ran.
pub(super) fn hide_again(
    mut written: Query<(&mut Faded, &mut AccessibilityNode), Changed<AccessibilityNode>>,
) {
    for (mut faded, mut a11y) in &mut written {
        if !a11y.is_hidden() {
            faded.hidden.without = false;
            a11y.set_hidden();
        }
    }
}
