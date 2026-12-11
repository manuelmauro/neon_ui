//! The colours: the [`Palette`] of [`Role`]s the kit draws with, the
//! [`Tint`]s widgets are given, the [`neon`] colours of [`Palette::NEON`],
//! and scenes worked out from the palette as they spawn.

use bevy::{ecs::template::template, prelude::*};

/// A colour from 8-bit sRGB components.
pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::srgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

/// A colour from 8-bit sRGB components and an alpha.
pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::srgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

/// The colours of [`Palette::NEON`], by name: violet chrome, mint under the
/// pointer, magenta forward.
pub mod neon {
    use super::{rgb, rgba};
    use bevy::color::Color;

    /// The three neons, and the violet's dim twin for resting frames.
    pub const VIOLET: Color = rgb(157, 123, 255);
    pub const VIOLET_DIM: Color = rgb(92, 72, 170);
    pub const MINT: Color = rgb(94, 255, 196);
    pub const MINT_SOFT: Color = rgb(12, 34, 34);
    pub const MINT_PRESS: Color = rgb(60, 200, 150);
    pub const MAGENTA: Color = rgb(255, 79, 196);
    pub const MAGENTA_SOFT: Color = rgb(44, 10, 34);

    /// The colour of space; also the clear colour behind the 3D scene.
    pub const VOID: Color = rgb(3, 2, 9);
    /// Panels, translucent so the scene shows through.
    pub const SURFACE: Color = rgba(10, 8, 24, 0.80);
    pub const SURFACE_DEEP: Color = rgba(5, 4, 14, 0.90);
    /// Dims the game behind a modal panel.
    pub const BACKDROP: Color = rgba(2, 1, 8, 0.70);

    /// Frames: 3:1 against the surfaces, as the edge of a control must be.
    pub const EDGE: Color = rgba(157, 123, 255, 0.65);
    pub const EDGE_FAINT: Color = rgba(157, 123, 255, 0.14);

    /// Widget fills at rest, under the pointer and pressed: the neons
    /// faintly over black.
    pub const FILL_IDLE: Color = rgb(17, 13, 36);
    pub const FILL_HOVER: Color = rgb(10, 40, 36);
    pub const FILL_PRESS: Color = rgb(16, 70, 56);

    /// Glows: a neon's light spilling onto what is around it.
    pub const GLOW_VIOLET: Color = rgba(157, 123, 255, 0.30);
    pub const GLOW_MINT: Color = rgba(94, 255, 196, 0.45);
    pub const GLOW_MAGENTA: Color = rgba(255, 79, 196, 0.40);

    pub const TEXT: Color = rgb(234, 231, 255);
    pub const TEXT_MUTED: Color = rgb(150, 142, 200);
    /// The least important text, still 4.5:1 against the surfaces.
    pub const TEXT_FAINT: Color = rgb(128, 121, 175);
    /// Text on a neon fill.
    pub const INK: Color = rgb(8, 5, 20);
}

/// What a colour of the [`Palette`] is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[reflect(Clone, PartialEq, Hash)]
pub enum Role {
    /// The interface's own chrome: frames' stripes, panels' tops, labels.
    Chrome,
    /// Chrome at rest or faded, as on a disabled widget.
    ChromeDim,
    /// What the pointer or the keyboard is on.
    Pointer,
    /// A faint wash of [`Role::Pointer`] over black: a fill that is on.
    PointerSoft,
    /// [`Role::Pointer`] pressed, as a fill.
    PointerPress,
    /// The way forward: the action a screen leads to, a chosen option.
    Forward,
    /// A faint wash of [`Role::Forward`] over black.
    ForwardSoft,
    /// The colour of space, behind everything.
    Void,
    /// Panels, translucent.
    Surface,
    /// Panels deeper down, and their gradients' far end.
    SurfaceDeep,
    /// Dims what is behind a modal.
    Backdrop,
    /// Hairline frames.
    Edge,
    /// Frames that should barely show.
    EdgeFaint,
    /// A widget's fill at rest, under the pointer and pressed. Opaque:
    /// bevy_ui blends in linear light, where faint translucent tints come
    /// out brighter than they read.
    FillIdle,
    FillHover,
    FillPress,
    /// The light each neon spills.
    GlowChrome,
    GlowPointer,
    GlowForward,
    Text,
    TextMuted,
    TextFaint,
    /// Text on a neon fill.
    Ink,
}

/// The game's colours, one per [`Role`]. The kit draws with this resource;
/// insert your own to restyle every widget.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct Palette {
    pub chrome: Color,
    pub chrome_dim: Color,
    pub pointer: Color,
    pub pointer_soft: Color,
    pub pointer_press: Color,
    pub forward: Color,
    pub forward_soft: Color,
    pub void: Color,
    pub surface: Color,
    pub surface_deep: Color,
    pub backdrop: Color,
    pub edge: Color,
    pub edge_faint: Color,
    pub fill_idle: Color,
    pub fill_hover: Color,
    pub fill_press: Color,
    pub glow_chrome: Color,
    pub glow_pointer: Color,
    pub glow_forward: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_faint: Color,
    pub ink: Color,
}

impl Palette {
    /// Neon over deep space: violet chrome, mint under the pointer, magenta
    /// forward ([`neon`]).
    pub const NEON: Palette = Palette {
        chrome: neon::VIOLET,
        chrome_dim: neon::VIOLET_DIM,
        pointer: neon::MINT,
        pointer_soft: neon::MINT_SOFT,
        pointer_press: neon::MINT_PRESS,
        forward: neon::MAGENTA,
        forward_soft: neon::MAGENTA_SOFT,
        void: neon::VOID,
        surface: neon::SURFACE,
        surface_deep: neon::SURFACE_DEEP,
        backdrop: neon::BACKDROP,
        edge: neon::EDGE,
        edge_faint: neon::EDGE_FAINT,
        fill_idle: neon::FILL_IDLE,
        fill_hover: neon::FILL_HOVER,
        fill_press: neon::FILL_PRESS,
        glow_chrome: neon::GLOW_VIOLET,
        glow_pointer: neon::GLOW_MINT,
        glow_forward: neon::GLOW_MAGENTA,
        text: neon::TEXT,
        text_muted: neon::TEXT_MUTED,
        text_faint: neon::TEXT_FAINT,
        ink: neon::INK,
    };

    /// The colour playing `role`.
    pub const fn get(&self, role: Role) -> Color {
        match role {
            Role::Chrome => self.chrome,
            Role::ChromeDim => self.chrome_dim,
            Role::Pointer => self.pointer,
            Role::PointerSoft => self.pointer_soft,
            Role::PointerPress => self.pointer_press,
            Role::Forward => self.forward,
            Role::ForwardSoft => self.forward_soft,
            Role::Void => self.void,
            Role::Surface => self.surface,
            Role::SurfaceDeep => self.surface_deep,
            Role::Backdrop => self.backdrop,
            Role::Edge => self.edge,
            Role::EdgeFaint => self.edge_faint,
            Role::FillIdle => self.fill_idle,
            Role::FillHover => self.fill_hover,
            Role::FillPress => self.fill_press,
            Role::GlowChrome => self.glow_chrome,
            Role::GlowPointer => self.glow_pointer,
            Role::GlowForward => self.glow_forward,
            Role::Text => self.text,
            Role::TextMuted => self.text_muted,
            Role::TextFaint => self.text_faint,
            Role::Ink => self.ink,
        }
    }

    /// The palette of `world`, or [`Palette::NEON`] if it has none.
    pub fn of(world: &World) -> &Palette {
        world.get_resource::<Palette>().unwrap_or(&Palette::NEON)
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::NEON
    }
}

/// A colour given to the kit: a [`Role`] of the [`Palette`], or a fixed
/// colour, either with its alpha replaced.
///
/// ```ignore
/// theme::text("READY", theme::FONT_MD, Tint::POINTER);
/// theme::text("READY", theme::FONT_MD, Color::WHITE);
/// BackgroundColor(Tint::CHROME.with_alpha(0.12).resolve(&palette));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, Default, PartialEq)]
pub struct Tint {
    source: TintSource,
    alpha: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
enum TintSource {
    Color(Color),
    Role(Role),
}

impl Tint {
    pub const CHROME: Tint = Tint::role(Role::Chrome);
    pub const CHROME_DIM: Tint = Tint::role(Role::ChromeDim);
    pub const POINTER: Tint = Tint::role(Role::Pointer);
    pub const POINTER_SOFT: Tint = Tint::role(Role::PointerSoft);
    pub const POINTER_PRESS: Tint = Tint::role(Role::PointerPress);
    pub const FORWARD: Tint = Tint::role(Role::Forward);
    pub const FORWARD_SOFT: Tint = Tint::role(Role::ForwardSoft);
    pub const VOID: Tint = Tint::role(Role::Void);
    pub const SURFACE: Tint = Tint::role(Role::Surface);
    pub const SURFACE_DEEP: Tint = Tint::role(Role::SurfaceDeep);
    pub const BACKDROP: Tint = Tint::role(Role::Backdrop);
    pub const EDGE: Tint = Tint::role(Role::Edge);
    pub const EDGE_FAINT: Tint = Tint::role(Role::EdgeFaint);
    pub const FILL_IDLE: Tint = Tint::role(Role::FillIdle);
    pub const FILL_HOVER: Tint = Tint::role(Role::FillHover);
    pub const FILL_PRESS: Tint = Tint::role(Role::FillPress);
    pub const GLOW_CHROME: Tint = Tint::role(Role::GlowChrome);
    pub const GLOW_POINTER: Tint = Tint::role(Role::GlowPointer);
    pub const GLOW_FORWARD: Tint = Tint::role(Role::GlowForward);
    pub const TEXT: Tint = Tint::role(Role::Text);
    pub const TEXT_MUTED: Tint = Tint::role(Role::TextMuted);
    pub const TEXT_FAINT: Tint = Tint::role(Role::TextFaint);
    pub const INK: Tint = Tint::role(Role::Ink);
    /// Nothing at all.
    pub const NONE: Tint = Tint::color(Color::NONE);
    /// A glow that doesn't shine: the chrome's, fully transparent, so a
    /// widget easing to or from it fades rather than greys.
    pub const NO_GLOW: Tint = Tint::CHROME.with_alpha(0.0);
    /// The empty part of a bar or meter.
    pub const TRACK: Tint = Tint::CHROME.with_alpha(0.12);

    /// The palette's colour for `role`.
    pub const fn role(role: Role) -> Tint {
        Tint {
            source: TintSource::Role(role),
            alpha: None,
        }
    }

    /// A fixed colour, whatever the palette.
    pub const fn color(color: Color) -> Tint {
        Tint {
            source: TintSource::Color(color),
            alpha: None,
        }
    }

    /// The same colour with its alpha replaced by `alpha`.
    pub const fn with_alpha(self, alpha: f32) -> Tint {
        Tint {
            alpha: Some(alpha),
            ..self
        }
    }

    /// The colour this tint is under `palette`.
    pub fn resolve(&self, palette: &Palette) -> Color {
        let color = match self.source {
            TintSource::Color(color) => color,
            TintSource::Role(role) => palette.get(role),
        };
        match self.alpha {
            Some(alpha) => color.with_alpha(alpha),
            None => color,
        }
    }
}

/// The palette's text colour.
impl Default for Tint {
    fn default() -> Self {
        Tint::TEXT
    }
}

impl From<Color> for Tint {
    fn from(color: Color) -> Self {
        Tint::color(color)
    }
}

impl From<Role> for Tint {
    fn from(role: Role) -> Self {
        Tint::role(role)
    }
}

/// A component worked out from the game's [`Palette`] as the scene spawns.
///
/// ```ignore
/// bsn! { Node @{theme::themed(|p| BackgroundColor(p.surface))} }
/// ```
pub fn themed<C: Component>(
    component: impl Fn(&Palette) -> C + Clone + Send + Sync + 'static,
) -> impl Scene {
    template(move |context| Ok(component(Palette::of(context.entity.world()))))
}

/// The colour of a tint, as a component, worked out as the scene spawns.
pub fn tinted<C: Component>(
    tint: impl Into<Tint>,
    component: impl Fn(Color) -> C + Clone + Send + Sync + 'static,
) -> impl Scene {
    let tint = tint.into();
    themed(move |palette| component(tint.resolve(palette)))
}

/// The WCAG contrast ratio of `color` over `background`, from 1 (none) to
/// 21 (black on white). A translucent colour is composited over the
/// background first; composite a translucent background over what is
/// behind it with [`composite`].
pub fn contrast(color: Color, background: Color) -> f32 {
    let over = composite(color, background).to_linear();
    let background = background.to_linear();
    let luminance = |c: LinearRgba| 0.2126 * c.red + 0.7152 * c.green + 0.0722 * c.blue;
    let (a, b) = (luminance(over), luminance(background));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `color` composited over `background`, opaque.
pub fn composite(color: Color, background: Color) -> Color {
    let alpha = color.alpha();
    let (color, background) = (color.to_linear(), background.to_linear());
    Color::LinearRgba(LinearRgba::rgb(
        color.red * alpha + background.red * (1.0 - alpha),
        color.green * alpha + background.green * (1.0 - alpha),
        color.blue * alpha + background.blue * (1.0 - alpha),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text reads at 4.5:1 and the chrome and frames that identify
    /// controls at 3:1 (WCAG 1.4.3 and 1.4.11), over space, panels and
    /// widgets' fills.
    #[test]
    fn the_neon_palette_meets_wcag_contrast() {
        let p = Palette::NEON;
        let backgrounds = [
            ("void", p.void),
            ("surface", composite(p.surface, p.void)),
            ("surface deep", composite(p.surface_deep, p.void)),
            ("fill", p.fill_idle),
        ];
        for (name, background) in backgrounds {
            for (role, color, least) in [
                ("text", p.text, 4.5),
                ("text muted", p.text_muted, 4.5),
                ("text faint", p.text_faint, 4.5),
                ("chrome", p.chrome, 3.0),
                ("edge", p.edge, 3.0),
                ("forward", p.forward, 3.0),
                ("pointer", p.pointer, 3.0),
            ] {
                let ratio = contrast(color, background);
                assert!(
                    ratio >= least,
                    "{role} over {name} is {ratio:.2}:1, under {least}:1"
                );
            }
        }
        // Text on a lit (neon) fill.
        for fill in [p.pointer, p.forward, p.chrome] {
            assert!(contrast(p.ink, fill) >= 4.5);
        }
    }

    #[test]
    fn a_translucent_colour_composites_in_linear_light() {
        let half_white = Color::WHITE.with_alpha(0.5);
        let over = composite(half_white, Color::BLACK).to_linear();
        assert_eq!(
            (over.red, over.green, over.blue, over.alpha),
            (0.5, 0.5, 0.5, 1.0)
        );
        let quarter = composite(Color::srgba(1.0, 0.0, 0.0, 0.25), Color::WHITE).to_linear();
        assert_eq!(
            (quarter.red, quarter.green, quarter.blue),
            (1.0, 0.75, 0.75)
        );
        assert_eq!(
            composite(Color::BLACK, Color::WHITE).to_linear(),
            LinearRgba::BLACK
        );
    }

    #[test]
    fn contrast_runs_from_1_to_21() {
        assert!((contrast(Color::WHITE, Color::BLACK) - 21.0).abs() < 0.01);
        assert!((contrast(Color::BLACK, Color::WHITE) - 21.0).abs() < 0.01);
        assert_eq!(contrast(Color::WHITE, Color::WHITE), 1.0);
        // Fully transparent text has no contrast at all.
        assert_eq!(contrast(Color::NONE, Color::BLACK), 1.0);
    }

    #[test]
    fn a_tint_is_a_role_of_the_palette_or_a_fixed_colour() {
        let palette = Palette {
            pointer: Color::srgb(1.0, 1.0, 0.0),
            ..Palette::NEON
        };
        assert_eq!(Tint::POINTER.resolve(&palette), palette.pointer);
        assert_eq!(Tint::POINTER.resolve(&Palette::NEON), neon::MINT);
        assert_eq!(Tint::from(Color::WHITE).resolve(&palette), Color::WHITE);
        assert_eq!(
            Tint::POINTER.with_alpha(0.5).resolve(&palette),
            palette.pointer.with_alpha(0.5)
        );
        assert_eq!(Tint::TRACK.resolve(&Palette::NEON).alpha(), 0.12);
        assert_eq!(Tint::from(Role::Pointer), Tint::POINTER);
        assert_eq!(Tint::from(Role::Pointer).resolve(&palette), palette.pointer);
    }

    /// A world's palette is the one the game inserted, and the neon one
    /// when it inserted none.
    #[test]
    fn the_palette_of_a_world_is_the_games_or_neon() {
        let mut world = World::new();
        assert_eq!(Palette::of(&world), &Palette::NEON);
        let ember = Palette {
            chrome: Color::srgb(1.0, 0.38, 0.32),
            ..Palette::NEON
        };
        world.insert_resource(ember);
        assert_eq!(Palette::of(&world), &ember);
    }
}
