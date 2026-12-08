//! Colouring what is inside a skinned widget: its text, [`SkinIcon`]s and
//! [`SkinStripe`]s take the skin's colours, down to nested widgets and
//! [`OwnTextColor`].

use bevy::{ecs::system::SystemParam, prelude::*};

use super::{Skin, SkinState};

/// Keeps the text colour of this entity and everything under it, instead of
/// taking the text colour of the [`Skin`] around it.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct OwnTextColor;

type PaintStop = Or<(With<Skin>, With<OwnTextColor>)>;

/// Tints an image inside a skinned widget in the skin's text colour: a
/// white glyph drawn as an icon takes the colour its label would.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct SkinIcon;

/// Draws the border of a node inside a skinned widget in the skin's stripe
/// colour: a mark made of edges, such as a chevron, lights with its widget.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct SkinStripe;

/// The text inside skinned widgets.
#[derive(SystemParam)]
pub(super) struct SkinTexts<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    colors: Query<'w, 's, &'static mut TextColor>,
    icons: Query<'w, 's, &'static mut ImageNode, With<SkinIcon>>,
    marks: Query<'w, 's, &'static mut BorderColor, (With<SkinStripe>, Without<Skin>)>,
    /// Where painting stops: nested widgets paint their own text.
    stops: Query<'w, 's, (), PaintStop>,
    stack: Local<'s, Vec<Entity>>,
}

impl SkinTexts<'_, '_> {
    /// Colours the text and [`SkinIcon`]s under `widget` `color`, and its
    /// [`SkinStripe`]s `stripe`, down to nested skinned widgets and
    /// [`OwnTextColor`].
    pub(super) fn paint(&mut self, widget: Entity, color: Color, stripe: Color) {
        self.stack.clear();
        self.stack
            .extend(self.children.get(widget).into_iter().flatten());
        self.paint_stack(color, stripe);
    }

    /// Colours `part`, inside a skinned widget, and what is under it as
    /// [`SkinTexts::paint`] would.
    fn paint_part(&mut self, part: Entity, color: Color, stripe: Color) {
        self.stack.clear();
        self.stack.push(part);
        self.paint_stack(color, stripe);
    }

    fn paint_stack(&mut self, color: Color, stripe: Color) {
        let stack = &mut *self.stack;
        while let Some(entity) = stack.pop() {
            if self.stops.contains(entity) {
                continue;
            }
            if let Ok(mut text) = self.colors.get_mut(entity) {
                text.0 = color;
            }
            if let Ok(mut icon) = self.icons.get_mut(entity) {
                icon.color = color;
            }
            if let Ok(mut mark) = self.marks.get_mut(entity) {
                *mark = BorderColor::all(stripe);
            }
            stack.extend(self.children.get(entity).into_iter().flatten());
        }
    }
}

type Newcomers = Or<(
    Changed<ChildOf>,
    Added<Text>,
    Added<SkinIcon>,
    Added<SkinStripe>,
)>;

/// Colours what has just come or moved into a skinned widget (text,
/// [`SkinIcon`]s, [`SkinStripe`]s) as the widget is now: one that has settled on its look
/// isn't painted again until its look changes.
pub(super) fn paint_newcomers(
    newcomers: Query<Entity, Newcomers>,
    parents: Query<&ChildOf>,
    widgets: Query<&SkinState>,
    mut texts: SkinTexts,
) {
    for entity in &newcomers {
        if texts.stops.contains(entity) {
            continue;
        }
        // The nearest skinned widget above, unless a stop comes first.
        let mut shade = None;
        for above in parents.iter_ancestors(entity) {
            if let Ok(state) = widgets.get(above) {
                shade = state.0;
                break;
            }
            if texts.stops.contains(above) {
                break;
            }
        }
        if let Some(shade) = shade {
            texts.paint_part(entity, shade.text, shade.stripe);
        }
    }
}
