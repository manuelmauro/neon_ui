//! Calligraphic ornaments, drawn as a broad-edged pen draws them.
//!
//! A broad nib is a flat edge held at a fixed angle: moving across the
//! edge it lays a wide stroke, moving along it a hairline. [`Nib`] draws a
//! path that way, so the [`Swash`]es (a divider with a bow at its heart,
//! a brushed underline, a curl to close a heading) swell and thin as
//! written ones do. They are drawn once at start-up into white masks that
//! any colour tints, like the [patterns](crate::pattern).
//!
//! [`swash`] puts one in a layout: [`Swash::Divider`] between groups,
//! [`Swash::Underline`] under a heading, behind its text.

use std::marker::PhantomData;

use bevy::{
    asset::{RenderAssetUsages, uuid::Uuid},
    image::ImageSampler,
    picking::Pickable,
    prelude::*,
};
use headless_ui::a11y::HiddenFromScreenReaders;
use wgpu_types::{Extent3d, TextureDimension, TextureFormat};

use crate::theme::{Tint, tinted};

/// A broad-edged pen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nib {
    /// The edge's width, in pixels: the widest stroke it lays.
    pub width: f32,
    /// The edge's angle, in radians from the horizontal: 30° to 45° in
    /// most hands.
    pub angle: f32,
    /// The thinnest stroke, in pixels: the hairline drawn along the edge.
    pub hairline: f32,
}

/// A cubic Bézier: start, two controls, end.
pub type Cubic = [Vec2; 4];

fn bezier([a, b, c, d]: Cubic, t: f32) -> Vec2 {
    let s = 1.0 - t;
    a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + d * (t * t * t)
}

impl Nib {
    /// The coverage, from 0 to 1, of the `path` (cubics end to end) drawn
    /// with this nib on a `size` canvas, row by row. The nib narrows to
    /// its hairline at both ends of the path when `taper` is set, as a
    /// stroke begins and lifts.
    pub fn draw(&self, path: &[Cubic], size: UVec2, taper: bool) -> Vec<f32> {
        let mut coverage = vec![0.0f32; (size.x * size.y) as usize];
        let edge = Vec2::from_angle(self.angle);
        let segments = path.len().max(1) as f32;
        for (k, &cubic) in path.iter().enumerate() {
            // Steps of under half a pixel, so the stamps make one stroke.
            let length: f32 = (0..16)
                .map(|i| {
                    bezier(cubic, i as f32 / 16.0).distance(bezier(cubic, (i + 1) as f32 / 16.0))
                })
                .sum();
            let steps = (length * 2.5).ceil().max(1.0) as usize;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let along = (k as f32 + t) / segments;
                let swell = if taper {
                    (std::f32::consts::PI * along).sin().max(0.0).powf(0.6)
                } else {
                    1.0
                };
                let half = edge * (self.width * swell / 2.0);
                let centre = bezier(cubic, t);
                self.stamp(&mut coverage, size, centre - half, centre + half);
            }
        }
        coverage
    }

    /// Lays the nib's edge from `a` to `b`, a hairline thick.
    fn stamp(&self, coverage: &mut [f32], size: UVec2, a: Vec2, b: Vec2) {
        let r = self.hairline / 2.0;
        let lo = (a.min(b) - Vec2::splat(r + 1.0)).max(Vec2::ZERO);
        let hi = (a.max(b) + Vec2::splat(r + 1.0)).min(size.as_vec2() - 1.0);
        if lo.x > hi.x || lo.y > hi.y {
            return;
        }
        let ab = b - a;
        let len2 = ab.length_squared().max(1e-6);
        for y in lo.y as u32..=hi.y as u32 {
            for x in lo.x as u32..=hi.x as u32 {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
                let d = p.distance(a + ab * t) - r;
                let c = (0.5 - d).clamp(0.0, 1.0);
                let cell = &mut coverage[(y * size.x + x) as usize];
                *cell = cell.max(c);
            }
        }
    }
}

/// A calligraphic ornament.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[reflect(Clone, PartialEq, Hash)]
pub enum Swash {
    /// A divider: two waves meeting in a bow, for between groups.
    Divider,
    /// A brushed underline, swelling in the middle, for under a heading.
    Underline,
    /// A small curl, for the end of a heading or a list.
    Curl,
}

impl Swash {
    pub const ALL: [Swash; 3] = [Swash::Divider, Swash::Underline, Swash::Curl];

    /// The canvas the ornament is drawn on, in pixels; laid out at a
    /// quarter of that in dp.
    pub const fn size(self) -> UVec2 {
        match self {
            Swash::Divider => UVec2::new(1024, 128),
            Swash::Underline => UVec2::new(1024, 96),
            Swash::Curl => UVec2::new(256, 128),
        }
    }

    /// Its size in dp, as laid out: four pixels to a dp.
    pub fn size_dp(self) -> Vec2 {
        self.size().as_vec2() / 4.0
    }

    fn nib(self) -> Nib {
        match self {
            Swash::Divider | Swash::Curl => Nib {
                width: 13.0,
                angle: 35f32.to_radians(),
                hairline: 2.5,
            },
            Swash::Underline => Nib {
                width: 30.0,
                angle: 75f32.to_radians(),
                hairline: 3.0,
            },
        }
    }

    /// The path the pen follows, in canvas pixels.
    pub fn path(self) -> Vec<Cubic> {
        let v = |x: f32, y: f32| Vec2::new(x, y);
        match self {
            Swash::Divider => {
                // The left half, from its tail to the bow at the centre; the
                // right half is its mirror image, written on from the bow.
                let left = [
                    [
                        v(40.0, 76.0),
                        v(160.0, 48.0),
                        v(290.0, 104.0),
                        v(400.0, 70.0),
                    ],
                    [
                        v(400.0, 70.0),
                        v(470.0, 50.0),
                        v(500.0, 14.0),
                        v(458.0, 14.0),
                    ],
                    [
                        v(458.0, 14.0),
                        v(414.0, 14.0),
                        v(430.0, 70.0),
                        v(512.0, 70.0),
                    ],
                ];
                let mirror = |p: Vec2| v(1024.0 - p.x, p.y);
                let right = left
                    .iter()
                    .rev()
                    .map(|&[a, b, c, d]| [mirror(d), mirror(c), mirror(b), mirror(a)]);
                left.into_iter().chain(right).collect()
            }
            Swash::Underline => vec![[
                v(32.0, 62.0),
                v(300.0, 36.0),
                v(700.0, 58.0),
                v(992.0, 30.0),
            ]],
            Swash::Curl => vec![
                [
                    v(16.0, 100.0),
                    v(70.0, 108.0),
                    v(150.0, 96.0),
                    v(180.0, 64.0),
                ],
                [
                    v(180.0, 64.0),
                    v(206.0, 34.0),
                    v(178.0, 10.0),
                    v(150.0, 30.0),
                ],
                [
                    v(150.0, 30.0),
                    v(126.0, 50.0),
                    v(176.0, 92.0),
                    v(240.0, 56.0),
                ],
            ],
        }
    }

    /// The ornament's coverage, row by row on its [`size`](Self::size).
    pub fn coverage(self) -> Vec<f32> {
        let taper = !matches!(self, Swash::Divider);
        let mut coverage = self.nib().draw(&self.path(), self.size(), taper);
        if self == Swash::Divider {
            // A dot of ink beyond each tail.
            let dot = Nib {
                width: 0.0,
                angle: 0.0,
                hairline: 10.0,
            };
            for x in [16.0, 1008.0] {
                dot.stamp(
                    &mut coverage,
                    self.size(),
                    Vec2::new(x, 76.0),
                    Vec2::new(x, 76.0),
                );
            }
        }
        coverage
    }

    /// The ornament as a white mask.
    pub fn image(self) -> Image {
        let size = self.size();
        let data = self
            .coverage()
            .into_iter()
            .flat_map(|c| [255, 255, 255, (c * 255.0).round() as u8])
            .collect();
        let mut image = Image::new(
            Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::linear();
        image
    }

    /// The ornament's image: a handle fixed at compile time, filled in when
    /// the kit starts.
    pub fn handle(self) -> Handle<Image> {
        const BASE: u128 = 0x005a_57e1_0000_4000_8000_0000_0001_0000;
        let index = Swash::ALL.iter().position(|&s| s == self).unwrap_or(0);
        Handle::Uuid(Uuid::from_u128(BASE + index as u128), PhantomData)
    }
}

/// An ornament in `ink`, at its natural size, shrinking to fit a narrow
/// parent and keeping its shape. Takes no pointer, and screen readers skip
/// it.
pub fn swash(swash: Swash, ink: impl Into<Tint>) -> impl Scene {
    let size = swash.size_dp();
    let image = tinted(ink, move |color| ImageNode {
        image: swash.handle(),
        color,
        image_mode: NodeImageMode::Stretch,
        ..default()
    });
    bsn! {
        Node {
            width: px(size.x),
            max_width: percent(100),
            aspect_ratio: {Some(size.x / size.y)},
            flex_shrink: 1.,
        }
        @{image}
        Pickable::IGNORE
        HiddenFromScreenReaders
    }
}

fn make_swashes(images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else {
        return;
    };
    for swash in Swash::ALL {
        let _ = images.insert(swash.handle().id(), swash.image());
    }
}

pub(crate) struct CalligraphyPlugin;

impl Plugin for CalligraphyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_swashes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A broad nib lays a wide stroke moving across its edge and a hairline
    /// moving along it: the contrast of written letters.
    #[test]
    fn a_broad_nib_swells_across_its_edge_and_thins_along_it() {
        let nib = Nib {
            width: 20.0,
            angle: 0.0,
            hairline: 2.0,
        };
        let size = UVec2::new(64, 64);
        let line = |a: Vec2, b: Vec2| [a, a.lerp(b, 1.0 / 3.0), a.lerp(b, 2.0 / 3.0), b];
        // Down the page, across a horizontal edge: as wide as the nib.
        let down = nib.draw(
            &[line(Vec2::new(32.0, 8.0), Vec2::new(32.0, 56.0))],
            size,
            false,
        );
        // Along the page, along the edge: a hairline.
        let across = nib.draw(
            &[line(Vec2::new(8.0, 32.0), Vec2::new(56.0, 32.0))],
            size,
            false,
        );
        let row_width = |coverage: &[f32]| coverage[32 * 64..33 * 64].iter().sum::<f32>();
        let column_width = |coverage: &[f32]| (0..64).map(|y| coverage[y * 64 + 32]).sum::<f32>();
        assert!(
            (row_width(&down) - 22.0).abs() < 1.5,
            "{}",
            row_width(&down)
        );
        assert!(
            (column_width(&across) - 2.0).abs() < 1.0,
            "{}",
            column_width(&across)
        );
    }

    /// Every ornament fits its canvas, inked but mostly bare paper, and
    /// none of its ink touches the canvas's edge, where it would be cut.
    #[test]
    fn every_swash_fits_its_canvas() {
        for swash in Swash::ALL {
            let size = swash.size();
            let coverage = swash.coverage();
            let inked = coverage.iter().sum::<f32>() / coverage.len() as f32;
            assert!((0.01..0.4).contains(&inked), "{swash:?} inks {inked:.3}");
            let (w, h) = (size.x as usize, size.y as usize);
            for x in 0..w {
                assert!(
                    coverage[x] < 0.05 && coverage[(h - 1) * w + x] < 0.05,
                    "{swash:?} at x {x}"
                );
            }
            for y in 0..h {
                assert!(
                    coverage[y * w] < 0.05 && coverage[y * w + w - 1] < 0.05,
                    "{swash:?} at y {y}"
                );
            }
        }
    }

    /// The divider is symmetric about its bow, as a written ornament's two
    /// halves are, give or take the nib's slant.
    #[test]
    fn the_divider_is_balanced() {
        let coverage = Swash::Divider.coverage();
        let w = Swash::Divider.size().x as usize;
        let (mut left, mut right) = (0.0, 0.0);
        for (i, c) in coverage.iter().enumerate() {
            if i % w < w / 2 {
                left += c;
            } else {
                right += c;
            }
        }
        assert!(
            (left - right).abs() / (left + right) < 0.1,
            "{left} vs {right}"
        );
    }

    /// Set `PASTEL_DUMP` to a folder to write each ornament and pattern
    /// there as a PGM, to look at.
    #[test]
    fn dump_art_when_asked() {
        let Ok(dir) = std::env::var("PASTEL_DUMP") else {
            return;
        };
        let write = |name: &str, size: UVec2, coverage: &[f32]| {
            let mut out = format!("P5 {} {} 255\n", size.x, size.y).into_bytes();
            out.extend(coverage.iter().map(|c| 255 - (c * 255.0).round() as u8));
            std::fs::write(format!("{dir}/{name}.pgm"), out).unwrap();
        };
        for swash in Swash::ALL {
            write(&format!("swash-{swash:?}"), swash.size(), &swash.coverage());
        }
        for pattern in crate::pattern::Pattern::ALL {
            let n = 256u32;
            let aa = 4.0 / n as f32;
            let coverage: Vec<f32> = (0..n * n)
                .map(|i| {
                    let (x, y) = ((i % n) as f32 + 0.5, (i / n) as f32 + 0.5);
                    pattern.coverage(x * 4.0 / n as f32, y * 4.0 / n as f32, aa)
                })
                .collect();
            write(&format!("pattern-{pattern:?}"), UVec2::splat(n), &coverage);
        }
    }
}
