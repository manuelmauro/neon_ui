//! Keeps the UI inside the part of the screen that is safe to draw on.
//!
//! On phones the game draws edge to edge: under Android's display cutout and
//! rounded corners, and under the iPhone's notch or Dynamic Island and home
//! indicator. Each platform measures the safe area into [`SafeAreaPx`], and
//! every [`SafeAreaRoot`] is laid out inside it. Elsewhere the whole window
//! is safe and roots are left as they are.
//!
//! On Android the activity measures the insets and reports them through a
//! JNI function, which the game exports with [`export_android_safe_area!`].

use bevy::{input_focus::tab_navigation::TabGroup, prelude::*};

/// A full-screen UI root that should stay inside the safe area.
///
/// Only phones have one, so only there is its [`Node`] changed, to be pinned
/// by its edges. Elsewhere it keeps the layout it was given, and a root
/// `percent(100)` tall in the flow grows with its content past the window,
/// where nothing in it scrolls: lay it out as [`screen_root`] does.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct SafeAreaRoot;

/// The root of a full-screen UI: a column with its own keyboard tab order.
/// Patch in the alignment and padding, and despawn it with the screen's
/// state.
///
/// It covers its parent, padding included, or the window as a UI root (on
/// a phone, the safe area), and takes no room in the parent's layout.
///
/// It is never larger than that, so put content that may not fit in a
/// [`Scroll`](crate::scroll::Scroll) with `flex_grow: 1.` and
/// `min_height: px(0)`. Content that is too tall without one runs out of
/// the screen: at the bottom, or at both ends if it is centred.
pub fn screen_root() -> impl Scene {
    bsn! {
        SafeAreaRoot
        TabGroup
        Node {
            // Pinned by its edges, as `fit_roots` pins it on phones. In the
            // flow, 100% would be the window's size at least, since Bevy lays
            // roots out in a grid whose tracks grow with them. Absolute and
            // 100% large, a parent's padding or a margin would push it out of
            // the window.
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top: px(0),
            bottom: px(0),
            flex_direction: FlexDirection::Column,
        }
    }
}

pub(crate) struct SafeAreaPlugin;

impl Plugin for SafeAreaPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<SafeAreaRoot>();
        #[cfg(any(target_os = "android", target_os = "ios"))]
        app.init_resource::<SafeAreaPx>()
            .init_resource::<AppliedInsets>()
            .add_systems(
                PostUpdate,
                // The roots are fitted to the insets just measured.
                (platform::measure, fit_roots)
                    .chain()
                    .in_set(crate::schedule::UiPhase::Structure),
            );
    }
}

/// The distance from each edge of the window (left, top, right, bottom) to
/// the safe area, in physical pixels.
#[cfg_attr(
    not(any(target_os = "android", target_os = "ios", test)),
    expect(dead_code, reason = "only phones have a safe area")
)]
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
struct SafeAreaPx([f32; 4]);

/// The safe area as last applied to the roots, in UI pixels.
#[cfg_attr(
    not(any(target_os = "android", target_os = "ios", test)),
    expect(dead_code, reason = "only phones have a safe area")
)]
#[derive(Resource, Default, Clone, Copy, PartialEq)]
struct AppliedInsets([f32; 4]);

/// Lays every [`SafeAreaRoot`] out inside the safe area.
#[cfg_attr(
    not(any(target_os = "android", target_os = "ios", test)),
    expect(dead_code, reason = "only phones have a safe area")
)]
fn fit_roots(
    safe_area: Res<SafeAreaPx>,
    mut applied: ResMut<AppliedInsets>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    ui_scale: Res<bevy::ui::UiScale>,
    mut roots: Query<(Ref<SafeAreaRoot>, &mut Node)>,
) {
    // `Val::Px` is scaled by the window's scale factor and by `UiScale`.
    let pixels_per_unit = window.scale_factor() * ui_scale.0;
    if pixels_per_unit <= 0. {
        return;
    }
    let insets = AppliedInsets(safe_area.0.map(|px| px.max(0.) / pixels_per_unit));
    let changed = insets != *applied;
    if changed {
        info!(
            "safe area insets (left, top, right, bottom): {:?}",
            insets.0
        );
    }
    *applied = insets;

    let [left, top, right, bottom] = insets.0;
    for (root, mut node) in &mut roots {
        if !changed && !root.is_added() {
            continue;
        }
        node.position_type = PositionType::Absolute;
        node.left = px(left);
        node.top = px(top);
        node.right = px(right);
        node.bottom = px(bottom);
        node.width = Val::Auto;
        node.height = Val::Auto;
    }
}

/// Exports the JNI function through which an Android activity reports the
/// safe area: a `static native void setSafeArea(int left, int top, int
/// right, int bottom)` on the activity, in physical pixels from each edge,
/// called whenever the window's insets change.
///
/// JNI finds the function by a name made of the activity's package and
/// class, so the game gives it: `Java_<package, dots as _>_<Activity>_setSafeArea`.
/// Call it once, in the game's crate (the `cdylib` the activity loads); it
/// expands to nothing on other platforms.
///
/// ```ignore
/// neon_ui::export_android_safe_area!(Java_com_example_game_MainActivity_setSafeArea);
/// ```
#[macro_export]
macro_rules! export_android_safe_area {
    ($symbol:ident) => {
        #[cfg(target_os = "android")]
        #[unsafe(no_mangle)]
        pub extern "system" fn $symbol(
            _env: *mut ::core::ffi::c_void,
            _class: *mut ::core::ffi::c_void,
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        ) {
            $crate::safe_area::set_android_safe_area([left, top, right, bottom]);
        }
    };
}

/// Stores the safe area reported by the activity (left, top, right,
/// bottom); called from the function [`export_android_safe_area!`] exports.
#[cfg(target_os = "android")]
#[doc(hidden)]
pub fn set_android_safe_area(insets: [i32; 4]) {
    platform::store(insets);
}

/// Android: the activity measures the display cutout and the rounded
/// corners, and hands them over through JNI (see
/// [`export_android_safe_area!`]).
#[cfg(target_os = "android")]
mod platform {
    use std::sync::atomic::{AtomicI32, Ordering};

    use bevy::prelude::*;

    use super::SafeAreaPx;

    /// The latest safe area from Java: left, top, right, bottom, in physical
    /// pixels from each edge.
    static SAFE_AREA: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];

    /// Called on the Android UI thread.
    pub fn store(insets: [i32; 4]) {
        for (slot, value) in SAFE_AREA.iter().zip(insets) {
            slot.store(value.max(0), Ordering::Relaxed);
        }
    }

    pub fn measure(mut safe_area: ResMut<SafeAreaPx>) {
        let measured = SafeAreaPx(
            SAFE_AREA
                .each_ref()
                .map(|slot| slot.load(Ordering::Relaxed) as f32),
        );
        safe_area.set_if_neq(measured);
    }
}

/// iOS: winit reports the window's safe area (`safeAreaInsets`) as its
/// "inner" rectangle, and the whole screen as its "outer" one.
#[cfg(target_os = "ios")]
mod platform {
    use bevy::{
        ecs::system::NonSendMarker, prelude::*, window::PrimaryWindow, winit::WINIT_WINDOWS,
    };

    use super::SafeAreaPx;

    /// Runs on the main thread, where UIKit's window lives.
    pub fn measure(
        _: NonSendMarker,
        window: Single<Entity, With<PrimaryWindow>>,
        mut safe_area: ResMut<SafeAreaPx>,
    ) {
        let measured = WINIT_WINDOWS.with_borrow(|windows| {
            let window = windows.get_window(*window)?;
            let inner = window.inner_position().ok()?;
            let outer = window.outer_position().ok()?;
            let (inner_size, outer_size) = (window.inner_size(), window.outer_size());
            let left = (inner.x - outer.x) as f32;
            let top = (inner.y - outer.y) as f32;
            let right = outer_size.width as f32 - inner_size.width as f32 - left;
            let bottom = outer_size.height as f32 - inner_size.height as f32 - top;
            Some(SafeAreaPx([left, top, right, bottom]))
        });
        if let Some(measured) = measured {
            safe_area.set_if_neq(measured);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        ui::UiScale,
        window::{PrimaryWindow, WindowResolution},
    };

    use ui_testkit::{frames, layout_app, one, rect};

    use super::*;
    use crate::{HeadlessUiPlugin, scroll::Scroll};

    /// An app running only [`fit_roots`], on a window at `scale_factor`.
    fn app(scale_factor: f32, ui_scale: f32, safe_area: [f32; 4]) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SafeAreaPx(safe_area))
            .init_resource::<AppliedInsets>()
            .insert_resource(UiScale(ui_scale))
            .add_systems(Update, fit_roots);
        app.world_mut().spawn((
            Window {
                resolution: WindowResolution::new(400, 800)
                    .with_scale_factor_override(scale_factor),
                ..default()
            },
            PrimaryWindow,
        ));
        app
    }

    fn insets(app: &App, root: Entity) -> [Val; 4] {
        let node = app.world().get::<Node>(root).unwrap();
        [node.left, node.top, node.right, node.bottom]
    }

    /// A root is pinned inside the safe area, measured in physical pixels
    /// and laid out in UI pixels (divided by the scale factor and `UiScale`).
    #[test]
    fn a_root_is_laid_out_inside_the_safe_area_in_ui_pixels() {
        let mut app = app(2.0, 1.5, [30., 60., 90., 120.]);
        let root = app.world_mut().spawn((SafeAreaRoot, Node::default())).id();
        app.update();

        assert_eq!(insets(&app, root), [px(10), px(20), px(30), px(40)]);
        let node = app.world().get::<Node>(root).unwrap();
        assert_eq!(node.position_type, PositionType::Absolute);
        assert_eq!((node.width, node.height), (Val::Auto, Val::Auto));
    }

    /// When the safe area changes (a rotation), roots already laid out move.
    #[test]
    fn roots_follow_a_new_safe_area() {
        let mut app = app(1.0, 1.0, [0.; 4]);
        let root = app.world_mut().spawn((SafeAreaRoot, Node::default())).id();
        app.update();
        app.world_mut().resource_mut::<SafeAreaPx>().0 = [40., 0., 8., 16.];
        app.update();

        assert_eq!(insets(&app, root), [px(40), px(0), px(8), px(16)]);
    }

    /// A root spawned after the safe area settled is laid out too.
    #[test]
    fn a_root_spawned_later_is_laid_out() {
        let mut app = app(1.0, 1.0, [4., 8., 12., 16.]);
        app.update();
        let root = app.world_mut().spawn((SafeAreaRoot, Node::default())).id();
        app.update();

        assert_eq!(insets(&app, root), [px(4), px(8), px(12), px(16)]);
    }

    /// With no pixels per UI unit (a `UiScale` of 0) nothing is divided by
    /// zero: roots are left as they are.
    #[test]
    fn a_zero_scale_leaves_roots_alone() {
        let mut app = app(1.0, 0.0, [4., 8., 12., 16.]);
        let root = app.world_mut().spawn((SafeAreaRoot, Node::default())).id();
        app.update();

        assert_eq!(insets(&app, root), [Val::Auto; 4]);
    }

    /// Spawns a screen inside `parent` (as a UI root without one), a margin
    /// of `margin` dp around it, and in it a scroll over content larger than
    /// the window both ways. Returns where the screen and the scroll are.
    fn screen_rects(parent: Option<Node>, margin: f32) -> (Rect, Rect) {
        let mut app = layout_app(400, 800, HeadlessUiPlugin);
        let screen = app
            .world_mut()
            .spawn_scene(bsn! {
                @screen_root()
                Node { margin: UiRect::all(px(margin)) }
                Children [
                    @Scroll
                    Node { flex_grow: 1., min_height: px(0) }
                    Children [ Node { width: px(1000), height: px(1000), flex_shrink: 0. } ]
                ]
            })
            .unwrap()
            .id();
        if let Some(parent) = parent {
            let parent = app.world_mut().spawn(parent).id();
            app.world_mut().entity_mut(screen).insert(ChildOf(parent));
        }
        frames(&mut app, 3);
        let scroll = one::<Scroll>(&mut app);
        let node = app.world().get::<ComputedNode>(scroll).unwrap();
        assert_eq!(node.content_size.y * node.inverse_scale_factor, 1000.0);
        (rect(&app, screen), rect(&app, scroll))
    }

    /// A screen is the window's size however large its content, so what
    /// overflows scrolls: on a desktop too, where no safe area pins the root.
    ///
    /// Wrong answer: a root `percent(100)` large in the flow. Bevy lays
    /// roots out in a grid whose tracks grow with them, so that is the
    /// window's size at least, and the scroll in it never overflows. The wide
    /// content rules out one held to the window's height alone.
    #[test]
    fn a_screen_larger_than_the_window_scrolls() {
        let window = Rect::new(0.0, 0.0, 400.0, 800.0);
        assert_eq!(screen_rects(None, 0.0), (window, window));
    }

    /// A screen covers its parent whole, padding included, as it does on
    /// phones, where [`fit_roots`] pins it.
    ///
    /// Wrong answers: a screen in the flow, which the padding pushes in, and
    /// an absolute one `percent(100)` large with no insets, which starts
    /// where the flow would put it and runs 20 dp past the window.
    #[test]
    fn a_screen_covers_a_padded_parent() {
        let parent = Node {
            width: percent(100),
            height: percent(100),
            padding: UiRect::all(px(20)),
            ..default()
        };
        let window = Rect::new(0.0, 0.0, 400.0, 800.0);
        assert_eq!(screen_rects(Some(parent), 0.0), (window, window));
    }

    /// A margin patched on a screen comes off its size.
    ///
    /// Wrong answer: a screen `percent(100)` large, which the margin pushes
    /// out of the window.
    #[test]
    fn a_margin_insets_a_screen() {
        let inset = Rect::new(20.0, 20.0, 380.0, 780.0);
        assert_eq!(screen_rects(None, 20.0), (inset, inset));
    }
}
