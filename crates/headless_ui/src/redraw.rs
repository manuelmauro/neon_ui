//! Changing how an image is drawn without laying the screen out again.
//!
//! Bevy takes any change to an [`ImageNode`] for a change to its size. An
//! image sized to its texture ([`NodeImageMode::Auto`]) is measured again;
//! any other has its [`ContentSize`](bevy::ui::ContentSize) cleared, which
//! is a change too. Either way the screen is laid out again: for an image
//! whose colour eases, every frame of the ease. So [`ImageRedraw`] writes
//! what only changes how an image is drawn without marking its
//! [`ImageNode`] as changed, and marks its [`ImageNodeSize`] instead. Bevy's
//! renderer draws an image again for a mark on either, and its layout
//! doesn't look for one on the size. `Changed<ImageNode>` doesn't see these
//! writes.
//!
//! No test here draws, so look at these again when Bevy is upgraded:
//! `extract_uinode_changes`, `extract_ui_texture_slices` (for sliced and
//! tiled images) and `update_image_content_size_system`.

use std::ops::Deref;

use bevy::{ecs::query::QueryData, prelude::*, ui::widget::ImageNodeSize};

/// An image to be drawn otherwise without laying the screen out: query it
/// in place of its [`ImageNode`], read the image through it, and change it
/// with [`tint`](ImageRedrawItem::tint), [`crop`](ImageRedrawItem::crop)
/// and [`retexture`](ImageRedrawItem::retexture). The mark it writes is on
/// the image's own [`ImageNodeSize`].
#[derive(QueryData)]
#[query_data(mutable)]
pub struct ImageRedraw {
    image: &'static mut ImageNode,
    size: &'static mut ImageNodeSize,
}

impl ImageRedrawItem<'_, '_> {
    /// Gives the image another colour, to be drawn again but not laid out.
    /// An image that has the colour already is left alone.
    pub fn tint(&mut self, color: Color) {
        if self.image.color != color {
            self.image.bypass_change_detection().color = color;
            self.size.set_changed();
        }
    }

    /// Shows another part of the image's texture, `rect` in texture pixels
    /// (all of it for `None`), to be drawn again but not laid out. An image
    /// sized to its texture ([`NodeImageMode::Auto`]) is laid out again
    /// only if the part is another size: Bevy measures such an image from
    /// its rect every frame, and lays it out when that size changes. An
    /// image that shows that part already is left alone.
    pub fn crop(&mut self, rect: Option<Rect>) {
        if self.image.rect != rect {
            self.image.bypass_change_detection().rect = rect;
            self.size.set_changed();
        }
    }

    /// Draws the image from another texture. An image whose node gives it
    /// its size is drawn again but not laid out. One sized to its texture
    /// ([`NodeImageMode::Auto`]) is written as any change, so Bevy measures
    /// it again: it takes the image away from layout altogether when its
    /// texture is the transparent one, and only for an image marked as
    /// changed. An image drawn from that texture already is left alone.
    pub fn retexture(&mut self, texture: Handle<Image>) {
        if self.image.image == texture {
            return;
        }
        if matches!(self.image.image_mode, NodeImageMode::Auto) {
            self.image.image = texture;
        } else {
            self.image.bypass_change_detection().image = texture;
            self.size.set_changed();
        }
    }
}

impl Deref for ImageRedrawItem<'_, '_> {
    type Target = ImageNode;

    fn deref(&self) -> &ImageNode {
        &self.image
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        asset::uuid_handle,
        ecs::{change_detection::ComponentTicks, system::RunSystemOnce},
    };
    use bevy::{image::TRANSPARENT_IMAGE_HANDLE, ui::ContentSize};
    use ui_testkit::{frames, layout_app};

    use super::*;

    /// A texture no test loads: an image measured from its `rect` needs
    /// none.
    const TEXTURE: Handle<Image> = uuid_handle!("8f1d2a6e-2c4b-4d61-9b3a-5e0c7f9d1a22");
    const OTHER_TEXTURE: Handle<Image> = uuid_handle!("3b7e9c41-6a0d-4f25-8e13-c2d94f0a7b58");

    /// An image showing a 40 × 30 px part of its texture, in `mode`, in a
    /// 100 × 100 dp box, laid out.
    fn app(mode: NodeImageMode) -> (App, Entity) {
        let mut app = layout_app(400, 400, ());
        let image = app
            .world_mut()
            .spawn((
                Node {
                    width: px(100),
                    height: px(100),
                    ..default()
                },
                ImageNode {
                    image: TEXTURE,
                    image_mode: mode,
                    rect: Some(Rect::new(0.0, 0.0, 40.0, 30.0)),
                    ..default()
                },
            ))
            .id();
        let mut parent = app.world_mut().spawn(Node {
            align_items: AlignItems::Start,
            ..default()
        });
        parent.add_child(image);
        frames(&mut app, 3);
        (app, image)
    }

    /// Runs `redraw` on `image` and a frame, and says whether that frame
    /// marked it to be drawn again, measured it, and laid it out.
    fn redraw(
        app: &mut App,
        image: Entity,
        redraw: impl Fn(&mut ImageRedrawItem) + Send + Sync + 'static,
    ) -> [bool; 3] {
        let before = app.world_mut().increment_change_tick();
        app.world_mut()
            .run_system_once(move |mut images: Query<ImageRedraw>| {
                redraw(&mut images.get_mut(image).unwrap());
            })
            .unwrap();
        app.update();
        let after = app.world_mut().change_tick();
        let entity = app.world().entity(image);
        let written = |ticks: Option<ComponentTicks>| ticks.unwrap().is_changed(before, after);
        [
            written(entity.get_change_ticks::<ImageNodeSize>()),
            written(entity.get_change_ticks::<ContentSize>()),
            written(entity.get_change_ticks::<ComputedNode>()),
        ]
    }

    fn crop(app: &mut App, image: Entity, rect: Rect) -> [bool; 3] {
        redraw(app, image, move |image| image.crop(Some(rect)))
    }

    fn retexture(app: &mut App, image: Entity, texture: Handle<Image>) -> [bool; 3] {
        redraw(app, image, move |image| image.retexture(texture.clone()))
    }

    /// Drawn again, not measured, not laid out.
    const DRAWN_ALONE: [bool; 3] = [true, false, false];

    fn size(app: &App, image: Entity) -> Vec2 {
        let node = app.world().get::<ComputedNode>(image).unwrap();
        node.size() * node.inverse_scale_factor
    }

    /// The ways an image can take its size from its node.
    fn sized_by_their_nodes() -> [NodeImageMode; 3] {
        [
            NodeImageMode::Stretch,
            NodeImageMode::Sliced(TextureSlicer::default()),
            NodeImageMode::Tiled {
                tile_x: true,
                tile_y: false,
                stretch_value: 1.0,
            },
        ]
    }

    /// An image its node sizes, stretched, sliced or tiled, is drawn again
    /// for a new crop, and not measured or laid out.
    ///
    /// Wrong answers: the crop written as any change to the `ImageNode`,
    /// after which Bevy clears its measure and lays the screen out again;
    /// and that for any image not stretched.
    #[test]
    fn an_image_its_node_sizes_is_cropped_without_layout() {
        for mode in sized_by_their_nodes() {
            let (mut app, image) = app(mode.clone());
            assert_eq!(
                crop(&mut app, image, Rect::new(0.0, 0.0, 64.0, 16.0)),
                DRAWN_ALONE,
                "{mode:?}"
            );
            assert_eq!(
                app.world().get::<ImageNode>(image).unwrap().rect,
                Some(Rect::new(0.0, 0.0, 64.0, 16.0))
            );
        }
    }

    /// An image sized to its texture, cropped to another part as large, is
    /// drawn again, and not measured or laid out: its size is the same.
    ///
    /// Wrong answer: a crop of such an image written as any change to its
    /// `ImageNode`, which Bevy measures again and lays out for.
    #[test]
    fn an_image_sized_to_its_texture_cropped_as_large_is_not_laid_out() {
        let (mut app, image) = app(NodeImageMode::Auto);
        let mut node = app.world_mut().get_mut::<Node>(image).unwrap();
        node.width = Val::Auto;
        node.height = Val::Auto;
        frames(&mut app, 2);
        assert_eq!(
            crop(&mut app, image, Rect::new(8.0, 4.0, 48.0, 34.0)),
            DRAWN_ALONE
        );
        assert_eq!(size(&app, image), Vec2::new(40.0, 30.0));
    }

    /// An image cropped to the part it shows already, or given the texture
    /// it is drawn from already, is left alone: not drawn again, measured
    /// or laid out.
    ///
    /// Wrong answer: either written all the same, which marks the image to
    /// be drawn again (or, sized to its texture, measured and laid out).
    #[test]
    fn an_image_redrawn_as_it_is_is_left_alone() {
        let shown = Rect::new(0.0, 0.0, 40.0, 30.0);
        for mode in [NodeImageMode::Auto, NodeImageMode::Stretch] {
            let (mut app, image) = app(mode.clone());
            assert_eq!(crop(&mut app, image, shown), [false; 3], "{mode:?}");
            assert_eq!(retexture(&mut app, image, TEXTURE), [false; 3], "{mode:?}");
        }
    }

    /// An image sized to its texture takes the size of the part it shows
    /// in the frame it is cropped.
    ///
    /// Wrong answer: a crop Bevy is not told of, if it measured only images
    /// marked as changed: such an image would stay at its old size. This is
    /// what to look at in `update_image_content_size_system` when Bevy is
    /// upgraded.
    #[test]
    fn an_image_sized_to_its_texture_takes_its_new_crops_size() {
        let (mut app, image) = app(NodeImageMode::Auto);
        let mut node = app.world_mut().get_mut::<Node>(image).unwrap();
        node.width = Val::Auto;
        node.height = Val::Auto;
        frames(&mut app, 2);
        // A texture pixel to a dp.
        assert_eq!(size(&app, image), Vec2::new(40.0, 30.0));
        crop(&mut app, image, Rect::new(0.0, 0.0, 64.0, 16.0));
        assert_eq!(size(&app, image), Vec2::new(64.0, 16.0));
    }

    /// An image its node sizes, stretched, sliced or tiled, is drawn again
    /// from a new texture, and not measured or laid out.
    ///
    /// Wrong answers: the texture written as any change to the `ImageNode`,
    /// after which Bevy clears its measure and lays the screen out again;
    /// and that for any image not stretched.
    #[test]
    fn an_image_its_node_sizes_is_retextured_without_layout() {
        for mode in sized_by_their_nodes() {
            let (mut app, image) = app(mode.clone());
            assert_eq!(
                retexture(&mut app, image, OTHER_TEXTURE),
                DRAWN_ALONE,
                "{mode:?}"
            );
            assert_eq!(
                app.world().get::<ImageNode>(image).unwrap().image,
                OTHER_TEXTURE
            );
        }
    }

    /// An image sized to its texture, given the transparent texture, takes
    /// no room: Bevy takes its measure away.
    ///
    /// Wrong answer: every texture written past change detection, which
    /// Bevy, finding the transparent texture, measures no more and leaves
    /// at its old size.
    #[test]
    fn an_image_sized_to_its_texture_given_none_takes_no_room() {
        let (mut app, image) = app(NodeImageMode::Auto);
        let mut node = app.world_mut().get_mut::<Node>(image).unwrap();
        node.width = Val::Auto;
        node.height = Val::Auto;
        frames(&mut app, 2);
        assert_eq!(size(&app, image), Vec2::new(40.0, 30.0));
        retexture(&mut app, image, TRANSPARENT_IMAGE_HANDLE);
        assert_eq!(size(&app, image), Vec2::ZERO);
    }
}
