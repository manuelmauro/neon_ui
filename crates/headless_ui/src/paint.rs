//! Colouring what is inside a widget as its look says: its text,
//! [`InkIcon`]s and [`InkMark`]s take the widget's [`ContentInk`], down to
//! nested painted widgets and [`OwnTextColor`].
//!
//! A kit puts [`ContentInk`] on its looked widgets (a required component
//! of its skin), and paints through [`ContentPainter`] as its look eases.
//! Text spawned into a widget later is painted as the widget is now, in
//! [`InteractionSystems::Newcomers`](crate::interaction::InteractionSystems::Newcomers).
//!
//! [`tint_image`] is for any image whose colour eases, in a widget or not.

use bevy::{ecs::system::SystemParam, prelude::*, ui::widget::ImageNodeSize};

/// The colours a widget paints what is inside it with.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Ink {
    /// Text and [`InkIcon`]s.
    pub text: Color,
    /// [`InkMark`]s: marks made of edges, such as a chevron.
    pub mark: Color,
}

/// The [`Ink`] a widget paints its content with, as its look is now: none
/// until the look is first drawn. Painting stops at an entity that has
/// one: nested widgets paint their own content.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default, PartialEq)]
pub struct ContentInk(pub Option<Ink>);

/// Keeps the text colour of this entity and everything under it, instead of
/// taking the text colour of the widget around it.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct OwnTextColor;

/// Tints an image inside a painted widget in its text colour: a white
/// glyph drawn as an icon takes the colour its label would.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct InkIcon;

/// Draws the border of a node inside a painted widget in its mark colour:
/// a mark made of edges, such as a chevron, lights with its widget.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct InkMark;

/// Gives an image another colour, to be drawn again but not laid out.
///
/// Bevy takes any change to an [`ImageNode`] for one of its size, and lays
/// the screen out again: for an image whose colour eases, every frame of
/// the ease. So the colour is written without marking the [`ImageNode`] as
/// changed, and its [`ImageNodeSize`] is marked instead. Bevy's renderer
/// draws an image again for a mark on either, and its layout doesn't look
/// for one on the size. `Changed<ImageNode>` doesn't see the new colour.
///
/// No test here draws, so look at these again when Bevy is upgraded:
/// `extract_uinode_changes`, `extract_ui_texture_slices` (for sliced and
/// tiled images) and `update_image_content_size_system`.
///
/// An image that has the colour already is left alone.
pub fn tint_image(image: &mut Mut<ImageNode>, size: &mut Mut<ImageNodeSize>, color: Color) {
    if image.color != color {
        image.bypass_change_detection().color = color;
        size.set_changed();
    }
}

type PaintStop = Or<(With<ContentInk>, With<OwnTextColor>)>;

/// Paints the content of widgets.
#[derive(SystemParam)]
pub struct ContentPainter<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    colors: Query<'w, 's, &'static mut TextColor>,
    icons: Query<'w, 's, (&'static mut ImageNode, &'static mut ImageNodeSize), With<InkIcon>>,
    marks: Query<'w, 's, &'static mut BorderColor, (With<InkMark>, Without<ContentInk>)>,
    /// Where painting stops: nested widgets paint their own content.
    stops: Query<'w, 's, (), PaintStop>,
    stack: Local<'s, Vec<Entity>>,
}

impl ContentPainter<'_, '_> {
    /// Colours the text, [`InkIcon`]s and [`InkMark`]s under `widget` with
    /// `ink`, down to nested painted widgets and [`OwnTextColor`].
    pub fn paint(&mut self, widget: Entity, ink: Ink) {
        self.stack.clear();
        self.stack
            .extend(self.children.get(widget).into_iter().flatten());
        self.paint_stack(ink);
    }

    /// Colours `part`, inside a painted widget, and what is under it as
    /// [`ContentPainter::paint`] would.
    fn paint_part(&mut self, part: Entity, ink: Ink) {
        self.stack.clear();
        self.stack.push(part);
        self.paint_stack(ink);
    }

    fn paint_stack(&mut self, ink: Ink) {
        let stack = &mut *self.stack;
        while let Some(entity) = stack.pop() {
            if self.stops.contains(entity) {
                continue;
            }
            if let Ok(mut text) = self.colors.get_mut(entity) {
                text.0 = ink.text;
            }
            if let Ok((mut icon, mut size)) = self.icons.get_mut(entity) {
                tint_image(&mut icon, &mut size, ink.text);
            }
            if let Ok(mut mark) = self.marks.get_mut(entity) {
                *mark = BorderColor::all(ink.mark);
            }
            stack.extend(self.children.get(entity).into_iter().flatten());
        }
    }
}

type Newcomers = Or<(
    Changed<ChildOf>,
    Added<Text>,
    Added<InkIcon>,
    Added<InkMark>,
)>;

/// Colours what has just come or moved into a painted widget (text,
/// [`InkIcon`]s, [`InkMark`]s) as the widget is now: one that has settled
/// on its look isn't painted again until its look changes.
pub(crate) fn paint_newcomers(
    newcomers: Query<Entity, Newcomers>,
    parents: Query<&ChildOf>,
    widgets: Query<&ContentInk>,
    mut painter: ContentPainter,
) {
    for entity in &newcomers {
        if painter.stops.contains(entity) {
            continue;
        }
        // The nearest painted widget above, unless a stop comes first.
        let mut ink = None;
        for above in parents.iter_ancestors(entity) {
            if let Ok(widget) = widgets.get(above) {
                ink = widget.0;
                break;
            }
            if painter.stops.contains(above) {
                break;
            }
        }
        if let Some(ink) = ink {
            painter.paint_part(entity, ink);
        }
    }
}
