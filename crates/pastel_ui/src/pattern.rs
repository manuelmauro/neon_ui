//! Patterns: the 2D textures pastel paper is printed with.
//!
//! A [`Pattern`] is a seamless tile drawn analytically at start-up (no
//! image files), as a white mask that any colour tints: polka dots,
//! gingham, candy stripes, graph paper, waves, interlocking rings,
//! sprinkles and paper grain. A [`PatternFill`] puts one on a widget's
//! look, over its fill and inside its rounded corners, in an ink that eases
//! with the look; [`patterned`] puts one on any node.
//!
//! Bevy's tiled images ([`NodeImageMode::Tiled`]) ignore rounded corners,
//! so a pattern is drawn instead as one image stretched over the node whose
//! texture coordinates run past the tile and wrap: a repeating sampler and
//! an [`ImageNode::rect`] the size of the node, kept in step with its
//! layout. It draws in the same pass as any image, on a layer inside the
//! node's border cut with the corners of the border's inside.

use std::{f32::consts::TAU, marker::PhantomData};

use bevy::{
    asset::{RenderAssetUsages, uuid::Uuid},
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    picking::Pickable,
    prelude::*,
};
use headless_ui::{a11y::HiddenFromScreenReaders, redraw::ImageRedraw, schedule::UiPhase};

use wgpu_types::{Extent3d, TextureDimension, TextureFormat};

use crate::theme::{Tint, tinted};

/// A tile's side, in texture pixels: four to a dp at the default
/// [`PatternFill::scale`] of 16 dp, crisp on the densest phones.
pub const TILE_PX: u32 = 64;

/// A seamless pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[reflect(Clone, PartialEq, Hash)]
pub enum Pattern {
    /// Staggered polka dots.
    Dots,
    /// Two crossing bands, darker where they cross: a picnic cloth.
    Gingham,
    /// Diagonal candy stripes.
    Stripes,
    /// Graph paper: a line every tile and a fainter one between.
    Grid,
    /// A ribbon of gentle waves.
    Waves,
    /// Interlocking rings.
    Rings,
    /// Scattered sprinkles.
    Sprinkles,
    /// The fibres of handmade paper: a texture rather than a motif.
    Grain,
}

impl Pattern {
    pub const ALL: [Pattern; 8] = [
        Pattern::Dots,
        Pattern::Gingham,
        Pattern::Stripes,
        Pattern::Grid,
        Pattern::Waves,
        Pattern::Rings,
        Pattern::Sprinkles,
        Pattern::Grain,
    ];

    fn index(self) -> usize {
        Pattern::ALL.iter().position(|&p| p == self).unwrap_or(0)
    }

    /// The tile's image: a handle fixed at compile time, filled in when the
    /// kit starts.
    pub fn handle(self) -> Handle<Image> {
        const BASE: u128 = 0x005a_57e1_0000_4000_8000_0000_0000_0000;
        Handle::Uuid(Uuid::from_u128(BASE + self.index() as u128), PhantomData)
    }

    /// How much of the tile point `(u, v)` covers, from 0 to 1, with edges
    /// smoothed over `aa` (the size of a pixel, in tiles). The tile is the
    /// unit square, and every pattern repeats with period 1 both ways.
    pub fn coverage(self, u: f32, v: f32, aa: f32) -> f32 {
        let (u, v) = (u.rem_euclid(1.0), v.rem_euclid(1.0));
        // Coverage of a shape at signed distance `d` (in tiles).
        let edge = |d: f32| (0.5 - d / aa).clamp(0.0, 1.0);
        match self {
            Pattern::Dots => {
                let d = [(0.25, 0.25), (0.75, 0.75)]
                    .into_iter()
                    .map(|c| wrapped(u, v, c).length())
                    .fold(f32::INFINITY, f32::min);
                edge(d - 0.1)
            }
            Pattern::Gingham => {
                // Bands of half the tile: half ink each, full where they cross.
                let band = |x: f32| edge((x - 0.25).abs() - 0.25);
                0.5 * band(u) + 0.5 * band(v)
            }
            Pattern::Stripes => {
                // One stripe across the tile's diagonal, period 1 in u + v.
                let s = (u + v).rem_euclid(1.0);
                let d = (s - 0.5).abs() * std::f32::consts::FRAC_1_SQRT_2;
                edge(d - 0.16)
            }
            Pattern::Grid => {
                let line = |x: f32| (x - x.round()).abs();
                let major = edge(line(u).min(line(v)) - 0.02);
                let minor = edge(line(u + 0.5).min(line(v + 0.5)) - 0.012);
                major.max(0.45 * minor)
            }
            Pattern::Waves => {
                let y = 0.5 + 0.12 * (TAU * u).sin();
                let slope = 0.12 * TAU * (TAU * u).cos();
                let d = (v - y).abs() / (1.0 + slope * slope).sqrt();
                edge(d - 0.04)
            }
            Pattern::Rings => {
                let d = [(0.0, 0.0), (0.5, 0.5)]
                    .into_iter()
                    .map(|c| (wrapped(u, v, c).length() - 0.5).abs())
                    .fold(f32::INFINITY, f32::min);
                edge(d - 0.03)
            }
            Pattern::Sprinkles => SPRINKLES
                .iter()
                .map(|&(cx, cy, angle)| {
                    let p = wrapped(u, v, (cx, cy));
                    let along = Vec2::from_angle(angle);
                    // A capsule 0.12 long and 0.05 thick.
                    let t = p.dot(along).clamp(-0.06, 0.06);
                    edge((p - along * t).length() - 0.025)
                })
                .fold(0.0, f32::max),
            Pattern::Grain => {
                // Fibres: noise stretched along one direction, faint.
                let fine = periodic_noise(u, v, 16);
                let fibre = periodic_noise(u * 1.0, v * 1.0, 4);
                (0.6 * fine + 0.4 * fibre - 0.35).clamp(0.0, 1.0) * 0.9
            }
        }
    }

    /// The tile as an image: white, its alpha the [`coverage`](Self::coverage)
    /// at each pixel's centre, sampled to repeat.
    pub fn image(self) -> Image {
        let px = TILE_PX;
        let aa = 1.0 / px as f32;
        let mut data = Vec::with_capacity((px * px * 4) as usize);
        for y in 0..px {
            for x in 0..px {
                let (u, v) = ((x as f32 + 0.5) * aa, (y as f32 + 0.5) * aa);
                let alpha = (self.coverage(u, v, aa) * 255.0).round() as u8;
                data.extend_from_slice(&[255, 255, 255, alpha]);
            }
        }
        let mut image = Image::new(
            Extent3d {
                width: px,
                height: px,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            ..default()
        });
        image
    }
}

/// Sprinkles in a tile: centre and angle, placed by hand to look scattered.
const SPRINKLES: [(f32, f32, f32); 7] = [
    (0.12, 0.18, 0.6),
    (0.46, 0.08, -0.9),
    (0.80, 0.26, 0.2),
    (0.30, 0.52, 1.9),
    (0.64, 0.60, -0.4),
    (0.10, 0.84, -1.3),
    (0.56, 0.90, 1.1),
];

/// The vector from the nearest copy of `centre` to `(u, v)`, the tile
/// repeating both ways.
fn wrapped(u: f32, v: f32, (cx, cy): (f32, f32)) -> Vec2 {
    let d = Vec2::new(u - cx, v - cy);
    d - d.round()
}

/// Smooth value noise in 0..1 on a `cells` × `cells` lattice that wraps
/// around the tile.
fn periodic_noise(u: f32, v: f32, cells: u32) -> f32 {
    let n = cells as f32;
    let (x, y) = (u.rem_euclid(1.0) * n, v.rem_euclid(1.0) * n);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let hash = |i: f32, j: f32| {
        let (i, j) = (i.rem_euclid(n) as u32, j.rem_euclid(n) as u32);
        let mut h = i.wrapping_mul(0x9E37_79B1) ^ j.wrapping_mul(0x85EB_CA77) ^ cells;
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        (h & 0xFFFF) as f32 / 65535.0
    };
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (smooth(fx), smooth(fy));
    let top = hash(x0, y0) * (1.0 - sx) + hash(x0 + 1.0, y0) * sx;
    let bottom = hash(x0, y0 + 1.0) * (1.0 - sx) + hash(x0 + 1.0, y0 + 1.0) * sx;
    top * (1.0 - sy) + bottom * sy
}

/// A pattern printed over a look's fill.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct PatternFill {
    pub pattern: Pattern,
    /// The ink it is printed in: keep it faint, a texture behind text.
    pub ink: Tint,
    /// A tile's side, in dp.
    pub scale: f32,
}

impl PatternFill {
    /// `pattern` in `ink`, a tile every 16 dp.
    pub const fn new(pattern: Pattern, ink: Tint) -> PatternFill {
        PatternFill {
            pattern,
            ink,
            scale: 16.0,
        }
    }

    /// The same, a tile every `scale` dp.
    pub const fn scaled(self, scale: f32) -> PatternFill {
        PatternFill { scale, ..self }
    }
}

/// The node a pattern is drawn on: an image filling its parent, under the
/// parent's other children, that takes no pointer and that screen readers
/// skip.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component, Clone, Default, PartialEq)]
#[require(HiddenFromScreenReaders)]
pub struct PatternLayer {
    /// A tile's side, in dp.
    pub scale: f32,
}

impl Default for PatternLayer {
    fn default() -> Self {
        Self { scale: 16.0 }
    }
}

/// A layer drawing `fill` over the whole of its parent inside any border,
/// cut with the corners of the inside of that border ([`round_layers`]).
/// Put it first among the children, so it lies under the rest.
pub fn pattern_layer(fill: PatternFill) -> impl Scene {
    let image = tinted(fill.ink, move |ink| ImageNode {
        image: fill.pattern.handle(),
        color: ink,
        // Its node gives it its size; the part of the texture it shows is
        // fitted to that size once it is laid out, before it is first
        // drawn.
        image_mode: NodeImageMode::Stretch,
        ..default()
    });
    bsn! {
        PatternLayer { scale: {fill.scale} }
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top: px(0),
            bottom: px(0),
        }
        @{image}
        Pickable::IGNORE
    }
}

/// A node printed with `fill` all over, inside its corners and any border:
/// a pattern layer as its first child. For a background, a card or a band
/// of washi tape.
///
/// ```ignore
/// bsn! {
///     @patterned(PatternFill::new(Pattern::Gingham, Tint::FORWARD.with_alpha(0.12)))
///     Node { padding: UiRect::all(px(16)), border_radius: BorderRadius::all(px(12)) }
/// }
/// ```
pub fn patterned(fill: PatternFill) -> impl Scene {
    bsn! {
        Children [ @pattern_layer(fill) ]
    }
}

/// Puts the tiles into `Assets<Image>` under their fixed handles. An app
/// without images (a headless test) has nothing to draw them with, and
/// gets none.
fn make_tiles(images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else {
        return;
    };
    for pattern in Pattern::ALL {
        let _ = images.insert(pattern.handle().id(), pattern.image());
    }
}

/// Layers laid out anew, or given another scale.
type RefitLayers<'w, 's> = Query<
    'w,
    's,
    (&'static PatternLayer, &'static ComputedNode, ImageRedraw),
    Or<(Changed<ComputedNode>, Changed<PatternLayer>)>,
>;

/// Stretches every layer's image over its node, wrapping the tile every
/// [`PatternLayer::scale`] dp from the top left. Laid out already, it is
/// drawn again in the same frame, and not laid out for it.
fn fit_layers(mut layers: RefitLayers) {
    for (layer, node, mut image) in &mut layers {
        let rect = layer_rect(node.size() * node.inverse_scale_factor, layer.scale);
        image.crop(Some(rect));
    }
}

/// The part of the endlessly tiled texture a node `size` dp large shows,
/// in texture pixels, with a tile every `scale` dp.
pub fn layer_rect(size: Vec2, scale: f32) -> Rect {
    let tiles = size / scale.max(1.0);
    Rect::from_corners(Vec2::ZERO, (tiles * TILE_PX as f32).max(Vec2::ONE))
}

/// Cuts every pattern layer with the corners of the inside of its
/// parent's border, as Bevy draws that edge (`sd_inset_rounded_box` in
/// `bevy_ui_render`'s `ui.wesl`): each of the parent's corners less the
/// border's width on either side of it, never below zero nor past half
/// the layer, along each axis apart. Taffy rounds a border's width on
/// each side to whole pixels, so the inside is only known once laid out:
/// a 1.5 dp frame is a pixel at scale 1, two at 1.5, and when its sides
/// round apart, the inside's corners are elliptical.
///
/// The corners are written where they are drawn from, the layer's
/// [`ComputedNode`], so a layer is cut right in the frame it is laid out
/// in; and to its [`Node`] as well, from which layout resolves them again
/// in every frame after, to the same corners, so they don't change. That
/// write skips change detection: in Bevy only layout looks for a change to
/// a `Node`, to hand its style to Taffy, which has no use for corners. A
/// change would lay the screen out again for nothing.
fn round_layers(
    parents: Query<&ComputedNode, Without<PatternLayer>>,
    mut layers: Query<(&ChildOf, &mut Node, &mut ComputedNode), With<PatternLayer>>,
) {
    for (child_of, mut style, mut layer) in &mut layers {
        let Ok(parent) = parents.get(child_of.parent()) else {
            continue;
        };
        let scale = layer.inverse_scale_factor.recip();
        let radius = inner_radius(parent, scale);
        if style.border_radius != radius {
            style.bypass_change_detection().border_radius = radius;
        }
        // As layout resolves it.
        let resolved = radius.resolve(scale, layer.size, Vec2::ZERO, layer.em_size, layer.rem_size);
        if layer.border_radius != resolved {
            layer.border_radius = resolved;
        }
    }
}

/// The corners of the inside of `parent`'s border, in dp at `scale`
/// pixels to the dp, each axis apart.
fn inner_radius(parent: &ComputedNode, scale: f32) -> BorderRadius {
    let (outer, border) = (parent.border_radius, parent.border);
    let (min, max) = (border.min_inset, border.max_inset);
    let corner = |radius: Vec2, inset: Vec2| {
        let inner = (radius - inset).max(Vec2::ZERO) / scale;
        CornerRadius::new(px(inner.x), px(inner.y))
    };
    BorderRadius {
        top_left: corner(outer.top_left, min),
        top_right: corner(outer.top_right, Vec2::new(max.x, min.y)),
        bottom_right: corner(outer.bottom_right, max),
        bottom_left: corner(outer.bottom_left, Vec2::new(min.x, max.y)),
    }
}

pub(crate) struct PatternPlugin;

impl Plugin for PatternPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<PatternLayer>()
            .add_systems(Startup, make_tiles)
            .add_systems(
                PostUpdate,
                (round_layers, fit_layers).in_set(UiPhase::AfterLayout),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pattern repeats exactly at the tile's edges, so tiles meet
    /// without a seam.
    #[test]
    fn every_pattern_is_seamless() {
        let aa = 1.0 / TILE_PX as f32;
        for pattern in Pattern::ALL {
            for i in 0..64 {
                let t = i as f32 / 64.0 + 0.003;
                for (u, v) in [(t, 0.001), (0.001, t)] {
                    let here = pattern.coverage(u, v, aa);
                    for (du, dv) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (3.0, -2.0)] {
                        let there = pattern.coverage(u + du, v + dv, aa);
                        assert!(
                            (here - there).abs() < 1e-3,
                            "{pattern:?} at ({u}, {v}): {here} vs {there}"
                        );
                    }
                }
                // Across the seam the coverage moves no more than it does
                // between neighbouring pixels anywhere along the row.
                let at = |x: f32| pattern.coverage(x, t, aa);
                let seam = (at(1.0 - aa / 2.0) - at(aa / 2.0)).abs();
                let inside = (0..TILE_PX - 1)
                    .map(|x| {
                        let x = (x as f32 + 0.5) * aa;
                        (at(x) - at(x + aa)).abs()
                    })
                    .fold(0.0, f32::max);
                assert!(
                    seam <= inside * 1.1 + 0.02,
                    "{pattern:?} has a seam at v {t}: {seam} vs {inside}"
                );
            }
        }
    }

    /// A pattern is a texture, not a fill: each covers some of its tile
    /// and leaves some of it bare.
    #[test]
    fn every_pattern_leaves_paper_showing() {
        for pattern in Pattern::ALL {
            let image = pattern.image();
            let data = image.data.as_ref().unwrap();
            let alphas: Vec<u8> = data.chunks(4).map(|px| px[3]).collect();
            let covered =
                alphas.iter().map(|&a| a as f32 / 255.0).sum::<f32>() / alphas.len() as f32;
            assert!(
                (0.03..0.7).contains(&covered),
                "{pattern:?} covers {covered:.2} of its tile"
            );
            assert!(alphas.contains(&0) || pattern == Pattern::Grain);
        }
    }

    /// Each pattern has its own image, sampled to repeat.
    #[test]
    fn patterns_have_their_own_repeating_tiles() {
        let mut handles: Vec<_> = Pattern::ALL.iter().map(|p| p.handle()).collect();
        handles.dedup();
        assert_eq!(handles.len(), Pattern::ALL.len());
        let ImageSampler::Descriptor(sampler) = Pattern::Dots.image().sampler else {
            panic!("a pattern's tile repeats");
        };
        assert_eq!(sampler.address_mode_u, ImageAddressMode::Repeat);
        assert_eq!(sampler.address_mode_v, ImageAddressMode::Repeat);
    }

    /// A node shows as many tiles as fit its size at the pattern's scale.
    #[test]
    fn a_layer_shows_a_tile_every_scale_dp() {
        let rect = layer_rect(Vec2::new(160.0, 48.0), 16.0);
        assert_eq!(rect.max, Vec2::new(10.0, 3.0) * TILE_PX as f32);
        assert_eq!(rect.min, Vec2::ZERO);
        // Never an empty rect, which would divide by zero.
        assert_eq!(layer_rect(Vec2::ZERO, 16.0).max, Vec2::ONE);
    }
}
