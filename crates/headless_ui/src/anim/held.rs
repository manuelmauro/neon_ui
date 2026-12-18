//! What a fade holds back of a node besides its colours, by the rule of
//! [`crate::hold`], of its own policy: how it takes the pointer. Where it
//! is in the tab order, whether it is on the arrows, and whether screen
//! readers see it are held as the kit holds them for every holder.

use bevy::picking::Pickable;

use crate::hold::{HeldAs, Holdable};

/// How a node takes the pointer: off it, held by a fade.
impl Holdable for Pickable {
    const HELD: HeldAs<Self> = HeldAs::At(Pickable::IGNORE);
}
