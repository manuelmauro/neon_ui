//! Replacing a widget's children without a frame in between, for kits
//! whose widgets redraw their content (a chart, a table).

use bevy::prelude::*;

/// Commands to replace an entity's children with new scenes.
pub trait ReplaceChildrenExt {
    /// Despawns the entity's children and spawns `scenes` in their place,
    /// in one command: the old children go and the new ones arrive in the
    /// same frame, so the widget is never drawn empty and never collapses
    /// in between. A queued scene list (`queue_spawn_related_scenes`)
    /// arrives a frame late, so it can't do this. The scenes'
    /// dependencies, such as the kit's fonts, must already be loaded.
    fn replace_children(&mut self, entity: Entity, scenes: Vec<Box<dyn Scene>>);
}

impl ReplaceChildrenExt for Commands<'_, '_> {
    fn replace_children(&mut self, entity: Entity, scenes: Vec<Box<dyn Scene>>) {
        self.queue(move |world: &mut World| {
            let Ok(mut parent) = world.get_entity_mut(entity) else {
                return;
            };
            parent.despawn_related::<Children>();
            match world.spawn_scene_list(scenes) {
                Ok(children) => {
                    world.entity_mut(entity).add_children(&children);
                }
                Err(error) => error!("could not spawn the children of {entity}: {error}"),
            }
        });
    }
}
