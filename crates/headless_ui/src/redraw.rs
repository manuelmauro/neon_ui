//! Changing how an image is drawn without laying the screen out again.
//!
//! Bevy takes any change to an [`ImageNode`] for one of its size: it
//! measures the image again and lays the screen out, even for an image whose
//! size doesn't come from its texture. For an image whose colour eases, that
//! is every frame of the ease. So what only changes how an image is drawn is
//! written without marking its [`ImageNode`] as changed, and its
//! [`ImageNodeSize`] is marked instead. Bevy's renderer draws an image again
//! for a mark on either, and its layout doesn't look for one on the size.
//! `Changed<ImageNode>` doesn't see these writes.
//!
//! No test here draws, so look at these again when Bevy is upgraded:
//! `extract_uinode_changes`, `extract_ui_texture_slices` (for sliced and
//! tiled images) and `update_image_content_size_system`.

use bevy::{prelude::*, ui::widget::ImageNodeSize};

/// Gives an image another colour, to be drawn again but not laid out. An
/// image that has the colour already is left alone.
pub fn tint_image(image: &mut Mut<ImageNode>, size: &mut Mut<ImageNodeSize>, color: Color) {
    if image.color != color {
        image.bypass_change_detection().color = color;
        size.set_changed();
    }
}

/// Shows another part of an image's texture, `rect` in texture pixels (all
/// of it for `None`). An image whose node gives it its size is drawn again
/// but not laid out. One sized to its texture ([`NodeImageMode::Auto`]) is
/// measured from that part, and is laid out again at its new size. An image
/// that shows that part already is left alone.
pub fn crop_image(image: &mut Mut<ImageNode>, size: &mut Mut<ImageNodeSize>, rect: Option<Rect>) {
    if image.rect == rect {
        return;
    }
    if matches!(image.image_mode, NodeImageMode::Auto) {
        image.rect = rect;
    } else {
        image.bypass_change_detection().rect = rect;
        size.set_changed();
    }
}

#[cfg(test)]
mod tests {
    use bevy::ui::ContentSize;
    use bevy::{
        asset::uuid_handle,
        ecs::{change_detection::ComponentTicks, system::RunSystemOnce},
    };
    use ui_testkit::{frames, layout_app};

    use super::*;

    /// A texture no test loads: an image measured from its `rect` needs
    /// none.
    const TEXTURE: Handle<Image> = uuid_handle!("8f1d2a6e-2c4b-4d61-9b3a-5e0c7f9d1a22");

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

    fn crop(app: &mut App, image: Entity, rect: Rect) {
        app.world_mut()
            .run_system_once(
                move |mut images: Query<(&mut ImageNode, &mut ImageNodeSize)>| {
                    let (mut node, mut size) = images.get_mut(image).unwrap();
                    crop_image(&mut node, &mut size, Some(rect));
                },
            )
            .unwrap();
    }

    fn size(app: &App, image: Entity) -> Vec2 {
        let node = app.world().get::<ComputedNode>(image).unwrap();
        node.size() * node.inverse_scale_factor
    }

    /// An image its node sizes is drawn again for a new crop, and not
    /// measured or laid out.
    ///
    /// Wrong answer: the crop written as any change to the `ImageNode`,
    /// which Bevy measures again.
    #[test]
    fn a_stretched_image_is_cropped_without_layout() {
        let (mut app, image) = app(NodeImageMode::Stretch);
        let before = app.world_mut().increment_change_tick();
        crop(&mut app, image, Rect::new(0.0, 0.0, 64.0, 16.0));
        app.update();
        let after = app.world_mut().change_tick();
        let entity = app.world().entity(image);
        let written = |ticks: Option<ComponentTicks>| ticks.unwrap().is_changed(before, after);
        assert!(
            written(entity.get_change_ticks::<ImageNodeSize>()),
            "drawn again"
        );
        assert!(
            !written(entity.get_change_ticks::<ContentSize>()),
            "measured"
        );
        assert!(
            !written(entity.get_change_ticks::<ComputedNode>()),
            "laid out"
        );
        assert_eq!(
            app.world().get::<ImageNode>(image).unwrap().rect,
            Some(Rect::new(0.0, 0.0, 64.0, 16.0))
        );
    }

    /// An image sized to its texture takes the size of the part it shows
    /// in the frame it is cropped.
    ///
    /// Wrong answer: every crop written past change detection, which leaves
    /// such an image at its old size.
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
        app.update();
        assert_eq!(size(&app, image), Vec2::new(64.0, 16.0));
    }
}
