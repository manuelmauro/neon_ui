//! Design tokens, typography and the animated look of interactive widgets.
//!
//! The look is neon over deep space, in three neons with a job each: the
//! interface's own chrome, what the pointer (or the keyboard) is on, and
//! the way forward. Square corners, hairline frames with a thick accent
//! stripe, a condensed face, and glows instead of drop shadows. Surfaces
//! are translucent, so a scene drawn behind the UI shows through.
//!
//! Which colours those are is the game's: the kit draws with the
//! [`Palette`] resource, [`Palette::NEON`] unless the game inserts its own,
//! and with the faces of the [`Fonts`] resource. Colours given to the kit
//! are [`Tint`]s: a role of the palette, or a fixed colour. Set both
//! resources before spawning: widgets read them when they spawn, and only
//! skins and the kit's own updates follow a later change.

use std::borrow::Cow;

use bevy::{
    color::Mix,
    ecs::{system::SystemParam, template::template},
    input::touch::{TouchInput, TouchPhase},
    input_focus::{InputFocus, InputFocusVisible, tab_navigation::TabIndex},
    picking::{cursor::EntityCursor, events::PointerPress, hover::Hovered, pointer::PointerId},
    prelude::*,
    text::{FontSource, LetterSpacing},
    ui::{InteractionDisabled, Pressed},
    ui_widgets::Button,
    window::SystemCursorIcon,
};

use crate::{anim::FadeSystems, focus::FocusIndicator};

/// Body face embedded by [`crate::NeonUiPlugin`]: the default
/// [`Fonts::body`].
pub const FONT: &str = "embedded://neon_ui/fonts/Rajdhani-SemiBold.ttf";
/// Display face embedded by [`crate::NeonUiPlugin`], for titles and numbers
/// that matter: the default [`Fonts::display`].
pub const FONT_DISPLAY: &str = "embedded://neon_ui/fonts/Rajdhani-Bold.ttf";

/// A colour from 8-bit sRGB components.
pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::srgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

/// A colour from 8-bit sRGB components and an alpha.
pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::srgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

// ── palette ─────────────────────────────────────────────────────────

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

    /// Frames.
    pub const EDGE: Color = rgba(157, 123, 255, 0.35);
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
    pub const TEXT_FAINT: Color = rgba(150, 142, 200, 0.5);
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

/// The faces the kit writes in. Insert your own before spawning to change
/// them; each is an asset path.
#[derive(Resource, Clone, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default)]
pub struct Fonts {
    /// Body text: [`text`], and the text of tables and charts.
    pub body: Cow<'static, str>,
    /// Display text: [`display`], [`caption`], buttons' labels and values.
    pub display: Cow<'static, str>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            body: Cow::Borrowed(FONT),
            display: Cow::Borrowed(FONT_DISPLAY),
        }
    }
}

/// One of the [`Fonts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Body,
    Display,
}

impl Fonts {
    /// The asset path of `face`.
    pub fn path(&self, face: Face) -> &str {
        match face {
            Face::Body => &self.body,
            Face::Display => &self.display,
        }
    }
}

/// A `TextFont` in `face` at `size`, its handle loaded as the scene spawns.
pub fn font(face: Face, size: FontSize) -> impl Scene {
    template(move |context| {
        let world = context.entity.world();
        let font = match (
            world.get_resource::<Fonts>(),
            world.get_resource::<AssetServer>(),
        ) {
            (Some(fonts), Some(server)) => {
                FontSource::Handle(server.load(fonts.path(face).to_owned()))
            }
            (None, Some(server)) => {
                FontSource::Handle(server.load(Fonts::default().path(face).to_owned()))
            }
            _ => FontSource::default(),
        };
        Ok(TextFont {
            font,
            font_size: size,
            ..default()
        })
    })
}

// ── typography and spacing ──────────────────────────────────────────

pub const FONT_XS: FontSize = FontSize::Px(16.0);
pub const FONT_SM: FontSize = FontSize::Px(20.0);
pub const FONT_MD: FontSize = FontSize::Px(24.0);
pub const FONT_LG: FontSize = FontSize::Px(28.0);
pub const FONT_XL: FontSize = FontSize::Px(34.0);
pub const FONT_2XL: FontSize = FontSize::Px(44.0);
pub const FONT_3XL: FontSize = FontSize::Px(64.0);

pub const SP_XS: Val = Val::Px(4.0);
pub const SP_SM: Val = Val::Px(8.0);
pub const SP_MD: Val = Val::Px(16.0);
pub const SP_LG: Val = Val::Px(24.0);
pub const SP_XL: Val = Val::Px(32.0);

/// A text node in the body face.
pub fn text(content: impl Into<String>, size: FontSize, color: impl Into<Tint>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Body,
        size,
        LetterSpacing::Px(0.5),
        color.into(),
    )
}

/// A text node in the display face, spaced out like a label on a console.
pub fn display(content: impl Into<String>, size: FontSize, color: impl Into<Tint>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Display,
        size,
        tracking(size, 0.08),
        color.into(),
    )
}

/// A small spaced-out caption above a group of controls.
pub fn caption(content: impl Into<String>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Display,
        FONT_XS,
        LetterSpacing::Px(3.0),
        Tint::TEXT_MUTED,
    )
}

/// Letter spacing of `em` times the font size. Only pixel and rem sizes
/// can be followed; viewport-relative sizes get no extra spacing.
fn tracking(size: FontSize, em: f32) -> LetterSpacing {
    match size {
        FontSize::Px(px) => LetterSpacing::Px(px * em),
        FontSize::Rem(rem) => LetterSpacing::Rem(rem * em),
        _ => LetterSpacing::Px(0.0),
    }
}

fn styled_text(
    content: String,
    face: Face,
    size: FontSize,
    spacing: LetterSpacing,
    color: Tint,
) -> impl Scene {
    let font = font(face, size);
    let color = tinted(color, TextColor);
    bsn! {
        Text(content)
        @{font}
        spacing
        @{color}
    }
}

/// A framed translucent panel: hairline edges, a thick chrome top and a
/// faint glow, like the screens of a ship's console.
pub fn panel() -> impl Scene {
    let background = themed(|p| {
        BackgroundGradient::from(LinearGradient::to_bottom(vec![
            ColorStop::auto(p.surface),
            ColorStop::auto(p.surface_deep),
        ]))
    });
    let border = themed(|p| BorderColor {
        top: p.chrome,
        right: p.edge,
        bottom: p.edge,
        left: p.edge,
    });
    let glow =
        themed(|p| BoxShadow::new(p.glow_chrome.with_alpha(0.06), px(0), px(0), px(0), px(40)));
    bsn! {
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            padding: UiRect::new(px(28), px(28), px(24), px(24)),
            row_gap: px(14),
            border: UiRect::new(px(1), px(1), px(3), px(1)),
        }
        @{background}
        @{border}
        @{glow}
    }
}

// ── skins: the animated look of interactive widgets ─────────────────

/// How a widget looks in one interaction state.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Look {
    pub fill: Tint,
    /// Fills with a two-stop gradient from [`Look::fill`] instead of with
    /// it alone. A skin with a gradient in any of its looks draws every
    /// look with one ([`BackgroundGradient`], over a clear
    /// [`BackgroundColor`]): a look without is a gradient from its fill to
    /// itself. A widget given another skin later gains or loses its
    /// gradient with it, so a game may swap flat and gradient skins freely.
    pub fill_gradient: Option<FillGradient>,
    /// The hairline frame.
    pub edge: Tint,
    /// The thick stripe on the left edge.
    pub stripe: Tint,
    /// Text anywhere inside the widget, except under [`OwnTextColor`] or
    /// another skinned widget.
    pub text: Tint,
    pub glow: Tint,
    /// How far the glow spills around the widget, blurred, in logical
    /// pixels (a CSS `box-shadow`'s blur radius); the kit's looks use
    /// [`GLOW_RADIUS`].
    pub glow_radius: f32,
    /// How far the glow reaches out before it starts to blur, in logical
    /// pixels (a CSS `box-shadow`'s spread radius); 0 in the kit's looks.
    pub glow_spread: f32,
    /// How far the widget slides, in logical pixels: right and down.
    pub nudge: Vec2,
}

/// A fill that runs from a [`Look::fill`] to another colour, across the
/// widget.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct FillGradient {
    /// The colour the fill runs to.
    pub end: Tint,
    /// Which way it runs, as a [`LinearGradient::angle`]: clockwise from
    /// up, in radians.
    pub angle: f32,
}

impl FillGradient {
    /// From the fill at the top to `end` at the bottom.
    pub const fn to_bottom(end: Tint) -> FillGradient {
        FillGradient {
            end,
            angle: LinearGradient::TO_BOTTOM,
        }
    }

    /// From the fill on the left to `end` on the right.
    pub const fn to_right(end: Tint) -> FillGradient {
        FillGradient {
            end,
            angle: LinearGradient::TO_RIGHT,
        }
    }
}

impl Look {
    /// The colours of this look under `palette`.
    pub fn resolve(&self, palette: &Palette) -> Shade {
        let fill = self.fill.resolve(palette);
        Shade {
            fill,
            fill_end: self
                .fill_gradient
                .map_or(fill, |gradient| gradient.end.resolve(palette)),
            fill_angle: self
                .fill_gradient
                .map_or(LinearGradient::TO_BOTTOM, |gradient| gradient.angle),
            edge: self.edge.resolve(palette),
            stripe: self.stripe.resolve(palette),
            text: self.text.resolve(palette),
            glow: self.glow.resolve(palette),
            glow_radius: self.glow_radius,
            glow_spread: self.glow_spread,
            nudge: self.nudge,
        }
    }
}

/// A [`Look`] under a [`Palette`]: the colours on screen.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Shade {
    pub fill: Color,
    /// Where the fill's gradient ends: [`Shade::fill`] for a flat fill.
    pub fill_end: Color,
    pub fill_angle: f32,
    pub edge: Color,
    pub stripe: Color,
    pub text: Color,
    pub glow: Color,
    pub glow_radius: f32,
    pub glow_spread: f32,
    pub nudge: Vec2,
}

impl Shade {
    /// `t` of the way to `other`, and its glow `glow_t` of the way.
    fn mix(&self, other: &Shade, t: f32, glow_t: f32) -> Shade {
        Shade {
            fill: self.fill.mix(&other.fill, t),
            fill_end: self.fill_end.mix(&other.fill_end, t),
            // Which way a gradient runs doesn't ease.
            fill_angle: other.fill_angle,
            edge: self.edge.mix(&other.edge, t),
            stripe: self.stripe.mix(&other.stripe, t),
            text: self.text.mix(&other.text, t),
            glow: self.glow.mix(&other.glow, glow_t),
            glow_radius: self.glow_radius.lerp(other.glow_radius, glow_t),
            glow_spread: self.glow_spread.lerp(other.glow_spread, glow_t),
            nudge: self.nudge + (other.nudge - self.nudge) * t,
        }
    }

    fn distance(&self, other: &Shade) -> f32 {
        let color = |a: Color, b: Color| {
            let (a, b) = (a.to_linear().to_vec4(), b.to_linear().to_vec4());
            (a - b).abs().max_element()
        };
        color(self.fill, other.fill)
            .max(color(self.fill_end, other.fill_end))
            .max((self.fill_angle - other.fill_angle).abs())
            .max(color(self.edge, other.edge))
            .max(color(self.stripe, other.stripe))
            .max(color(self.text, other.text))
            .max(color(self.glow, other.glow))
            .max((self.glow_radius - other.glow_radius).abs() / 100.0)
            .max((self.glow_spread - other.glow_spread).abs() / 100.0)
            .max((self.nudge - other.nudge).abs().max_element() / 100.0)
    }
}

/// The looks of a widget at rest, under the pointer, pressed, and while
/// [`InteractionDisabled`]. Widgets ease between them.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(SkinState)]
pub struct Skin {
    pub idle: Look,
    pub hover: Look,
    pub press: Look,
    pub disabled: Look,
}

impl Default for Skin {
    fn default() -> Self {
        ROW
    }
}

impl Skin {
    /// Whether any of its looks fills with a gradient.
    pub fn has_gradient(&self) -> bool {
        [self.idle, self.hover, self.press, self.disabled]
            .iter()
            .any(|look| look.fill_gradient.is_some())
    }

    /// A skin that looks the same whatever the pointer does: a frame drawn
    /// like a widget's that isn't one.
    pub const fn still(look: Look) -> Skin {
        Skin {
            idle: look,
            hover: look,
            press: look,
            disabled: look,
        }
    }

    fn pick(&self, disabled: bool, pressed: bool, hovered: bool) -> Look {
        if disabled {
            self.disabled
        } else if pressed {
            self.press
        } else if hovered {
            self.hover
        } else {
            self.idle
        }
    }
}

/// The colours currently on screen, between two [`Skin`] looks while
/// easing.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct SkinState(Option<Shade>);

/// Keeps the text colour of this entity and everything under it, instead of
/// taking the text colour of the [`Skin`] around it.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct OwnTextColor;

/// How far the kit's looks glow, in logical pixels: [`Look::glow_radius`].
pub const GLOW_RADIUS: f32 = 22.0;

/// A widget that can't be used right now: faded, flat and still.
pub const DISABLED: Look = Look {
    fill: Tint::FILL_IDLE,
    fill_gradient: None,
    edge: Tint::EDGE_FAINT,
    stripe: Tint::CHROME_DIM,
    text: Tint::TEXT_FAINT,
    glow: Tint::NO_GLOW,
    glow_radius: GLOW_RADIUS,
    glow_spread: 0.0,
    nudge: Vec2::new(0.0, 0.0),
};

const ROW_HOVER: Look = Look {
    fill: Tint::FILL_HOVER,
    fill_gradient: None,
    edge: Tint::POINTER,
    stripe: Tint::POINTER,
    text: Tint::POINTER,
    glow: Tint::GLOW_POINTER,
    glow_radius: GLOW_RADIUS,
    glow_spread: 0.0,
    nudge: Vec2::new(10.0, 0.0),
};

/// A menu entry: a chrome outline, lit in the pointer's colour and nudged
/// right under the pointer.
pub const ROW: Skin = Skin {
    idle: Look {
        fill: Tint::FILL_IDLE,
        fill_gradient: None,
        edge: Tint::EDGE,
        stripe: Tint::CHROME,
        text: Tint::CHROME,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: ROW_HOVER,
    press: Look {
        fill: Tint::FILL_PRESS,
        ..ROW_HOVER
    },
    disabled: DISABLED,
};

/// The action a screen leads to: a slab in the forward colour.
pub const ROW_ACCENT: Skin = Skin {
    idle: Look {
        fill: Tint::FORWARD,
        fill_gradient: None,
        edge: Tint::FORWARD,
        stripe: Tint::FORWARD,
        text: Tint::INK,
        glow: Tint::GLOW_FORWARD,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: Look {
        fill: Tint::POINTER,
        fill_gradient: None,
        edge: Tint::POINTER,
        stripe: Tint::POINTER,
        text: Tint::INK,
        glow: Tint::GLOW_POINTER,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(10.0, 0.0),
    },
    press: Look {
        fill: Tint::POINTER_PRESS,
        fill_gradient: None,
        edge: Tint::POINTER,
        stripe: Tint::POINTER,
        text: Tint::INK,
        glow: Tint::GLOW_POINTER,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(10.0, 0.0),
    },
    disabled: DISABLED,
};

/// A menu entry that is the one chosen: in the forward colour, still lit
/// and nudged under the pointer.
pub const ROW_SELECTED: Skin = Skin {
    idle: Look {
        fill: Tint::FORWARD_SOFT,
        fill_gradient: None,
        edge: Tint::FORWARD,
        stripe: Tint::FORWARD,
        text: Tint::FORWARD,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: Look {
        fill: Tint::FORWARD_SOFT,
        fill_gradient: None,
        edge: Tint::FORWARD,
        stripe: Tint::FORWARD,
        text: Tint::FORWARD,
        glow: Tint::GLOW_POINTER,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(10.0, 0.0),
    },
    press: Look {
        fill: Tint::FILL_PRESS,
        fill_gradient: None,
        edge: Tint::FORWARD,
        stripe: Tint::FORWARD,
        text: Tint::FORWARD,
        glow: Tint::GLOW_POINTER,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(10.0, 0.0),
    },
    disabled: DISABLED,
};

/// A row drawn like a menu entry that isn't one, such as a choice with
/// nothing to choose: muted, and still under the pointer. Spawn it without
/// [`interactive`], so it takes no focus and shows no pointer cursor.
pub const ROW_INERT: Skin = Skin::still(Look {
    fill: Tint::FILL_IDLE,
    fill_gradient: None,
    edge: Tint::EDGE_FAINT,
    stripe: Tint::CHROME_DIM,
    text: Tint::TEXT_MUTED,
    glow: Tint::NO_GLOW,
    glow_radius: GLOW_RADIUS,
    glow_spread: 0.0,
    nudge: Vec2::new(0.0, 0.0),
});

/// A small square control (steppers, pagination): lights up, doesn't move.
pub const KEY: Skin = Skin {
    idle: ROW.idle,
    hover: Look {
        nudge: Vec2::new(0.0, 0.0),
        ..ROW.hover
    },
    press: Look {
        nudge: Vec2::new(0.0, 0.0),
        ..ROW.press
    },
    disabled: DISABLED,
};

/// A checked checkbox.
pub const TOGGLE_ON: Skin = Skin {
    idle: Look {
        fill: Tint::POINTER_SOFT,
        fill_gradient: None,
        edge: Tint::POINTER.with_alpha(0.35),
        stripe: Tint::POINTER,
        text: Tint::TEXT,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: KEY.hover,
    press: KEY.press,
    disabled: DISABLED,
};

/// An unchecked checkbox.
pub const TOGGLE_OFF: Skin = Skin {
    idle: Look {
        fill: Tint::FILL_IDLE,
        fill_gradient: None,
        edge: Tint::EDGE_FAINT,
        stripe: Tint::CHROME_DIM,
        text: Tint::TEXT_MUTED,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: KEY.hover,
    press: KEY.press,
    disabled: DISABLED,
};

/// Marks a widget made with [`interactive`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Interactive;

/// Pointer cursor (a "not allowed" one while [`InteractionDisabled`]),
/// keyboard focusability and focus ring shared by all interactive widgets.
pub fn interactive() -> impl Scene {
    bsn! {
        Interactive
        EntityCursor::System(SystemCursorIcon::Pointer)
        TabIndex(0)
        FocusIndicator
        Hovered
    }
}

/// Border widths of a skinned frame: hairlines, and the thick stripe on
/// the left.
pub const STRIPE_BORDER: UiRect =
    UiRect::new(Val::Px(3.0), Val::Px(1.0), Val::Px(1.0), Val::Px(1.0));

/// The frame every skinned widget is drawn with: hairlines and a thick
/// stripe on the left ([`STRIPE_BORDER`], which a widget may override).
/// Colours come from the [`Skin`].
pub fn skinned(skin: Skin) -> impl Scene {
    let idle = skin.idle;
    let gradient = skin.has_gradient();
    let fill = tinted(idle.fill, move |fill| {
        BackgroundColor(if gradient { Color::NONE } else { fill })
    });
    let fill_gradient = gradient.then(|| {
        themed(move |p| {
            let shade = idle.resolve(p);
            BackgroundGradient::from(LinearGradient::new(
                shade.fill_angle,
                vec![ColorStop::auto(shade.fill), ColorStop::auto(shade.fill_end)],
            ))
        })
    });
    let border = themed(move |p| {
        let (edge, stripe) = (idle.edge.resolve(p), idle.stripe.resolve(p));
        BorderColor {
            top: edge,
            right: edge,
            bottom: edge,
            left: stripe,
        }
    });
    let glow = tinted(idle.glow, move |color| {
        BoxShadow::new(
            color,
            px(0),
            px(0),
            px(idle.glow_spread),
            px(idle.glow_radius),
        )
    });
    bsn! {
        skin
        Node { border: { STRIPE_BORDER } }
        @{fill}
        @{fill_gradient}
        @{border}
        @{glow}
        UiTransform
    }
}

/// Registers skin easing, the disabled cursor and the fix for quick taps.
pub(crate) struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Palette>()
            .init_resource::<Fonts>()
            .init_resource::<SkinEasing>()
            .register_type::<Palette>()
            .register_type::<Fonts>()
            .register_type::<SkinEasing>()
            .register_type::<Skin>()
            .register_type::<SkinState>()
            .register_type::<OwnTextColor>()
            .register_type::<SkinIcon>()
            .register_type::<SkinStripe>()
            .register_type::<Interactive>()
            .add_observer(track_touch_presses)
            .add_observer(show_disabled_cursor)
            .add_observer(show_enabled_cursor)
            .add_systems(
                Update,
                (release_touch_presses, animate_skins, paint_newcomers)
                    .chain()
                    .before(FadeSystems),
            );
    }
}

fn show_disabled_cursor(
    add: On<Add<InteractionDisabled>>,
    widgets: Query<(), With<Interactive>>,
    mut commands: Commands,
) {
    if widgets.contains(add.entity) {
        commands
            .entity(add.entity)
            .try_insert(EntityCursor::System(SystemCursorIcon::NotAllowed));
    }
}

fn show_enabled_cursor(
    remove: On<Remove<InteractionDisabled>>,
    widgets: Query<(), With<Interactive>>,
    mut commands: Commands,
) {
    if widgets.contains(remove.entity) {
        // The widget may be on its way out.
        commands
            .entity(remove.entity)
            .try_insert(EntityCursor::System(SystemCursorIcon::Pointer));
    }
}

/// The touch that pressed a [`Button`], so the press can be undone when that
/// touch ends.
#[derive(Component)]
struct TouchPress(u64);

/// Remembers which touch pressed each button.
fn track_touch_presses(
    press: On<PointerPress>,
    buttons: Query<(), With<Button>>,
    mut commands: Commands,
) {
    if let PointerId::Touch(id) = press.pointer.id
        && buttons.contains(press.entity)
    {
        commands.entity(press.entity).try_insert(TouchPress(id));
    }
}

/// Releases buttons whose touch has ended.
///
/// Picking sends `Press` to what the pointer hovers now but `Release` to what
/// it hovered the frame before. A quick tap that starts and ends within one
/// frame has no previous frame, so the button never hears the release and
/// would stay [`Pressed`] for good.
fn release_touch_presses(
    mut touches: MessageReader<TouchInput>,
    pressed: Query<(Entity, &TouchPress)>,
    mut commands: Commands,
) {
    for touch in touches.read() {
        if !matches!(touch.phase, TouchPhase::Ended | TouchPhase::Canceled) {
            continue;
        }
        for (entity, press) in &pressed {
            if press.0 == touch.id {
                commands
                    .entity(entity)
                    .try_remove::<(Pressed, TouchPress)>();
            }
        }
    }
}

/// How fast skinned widgets ease towards a new look, as rates per second:
/// what is left to go shrinks by `e^-rate` each second. Insert your own to
/// change it; [`SkinEasing::DEFAULT`] unless you do.
///
/// ```ignore
/// // Like CSS transitions of 0.12s on the colours and 0.3s on the glow.
/// app.insert_resource(SkinEasing::from_seconds(0.12, 0.3));
/// ```
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct SkinEasing {
    /// The fill, frame, stripe and text colours, and the nudge.
    pub rate: f32,
    /// The glow: its colour, radius and spread.
    pub glow_rate: f32,
}

impl SkinEasing {
    /// Everything at 24 per second: most of the way (95%) in an eighth of a
    /// second.
    pub const DEFAULT: SkinEasing = SkinEasing {
        rate: 24.0,
        glow_rate: 24.0,
    };

    /// Easing that is most of the way (95%) there after `seconds` for the
    /// colours and `glow_seconds` for the glow, as a CSS transition of that
    /// duration would be. No time at all is no easing.
    pub fn from_seconds(seconds: f32, glow_seconds: f32) -> SkinEasing {
        // e^-3 is 5% left.
        let rate = |seconds: f32| {
            if seconds > 0.0 {
                3.0 / seconds
            } else {
                f32::INFINITY
            }
        };
        SkinEasing {
            rate: rate(seconds),
            glow_rate: rate(glow_seconds),
        }
    }

    /// How far to go towards the target this frame, at `rate`.
    fn step(rate: f32, delta: f32) -> f32 {
        if rate.is_infinite() {
            // No easing, even in a frame that takes no time.
            1.0
        } else {
            1.0 - (-rate * delta).exp()
        }
    }
}

impl Default for SkinEasing {
    fn default() -> Self {
        Self::DEFAULT
    }
}

type SkinQuery<'w> = (
    Entity,
    &'w Skin,
    &'w mut SkinState,
    Option<&'w Hovered>,
    Has<Pressed>,
    Has<InteractionDisabled>,
    &'w mut BackgroundColor,
    Option<&'w mut BackgroundGradient>,
    &'w mut BorderColor,
    &'w mut BoxShadow,
    &'w mut UiTransform,
);

/// Eases every skinned widget towards the look of its interaction state and
/// colours the text inside it to match.
fn animate_skins(
    time: Res<Time>,
    mut widgets: Query<SkinQuery>,
    mut texts: SkinTexts,
    focus: Res<InputFocus>,
    focus_visible: Res<InputFocusVisible>,
    (palette, easing): (Res<Palette>, Res<SkinEasing>),
    mut commands: Commands,
) {
    let focused = focus.get().filter(|_| focus_visible.0);
    let t = SkinEasing::step(easing.rate, time.delta_secs());
    let glow_t = SkinEasing::step(easing.glow_rate, time.delta_secs());
    for item in &mut widgets {
        let (
            entity,
            skin,
            mut state,
            hovered,
            pressed,
            disabled,
            mut bg,
            gradient,
            mut border,
            mut shadow,
            mut transform,
        ) = item;
        // Keyboard focus looks like hover, so the keyboard user sees where they are.
        let hovered = hovered.is_some_and(|h| h.get()) || focused == Some(entity);
        let target = skin.pick(disabled, pressed, hovered).resolve(&palette);
        // A skin swapped for one with a gradient, or without, takes or
        // drops the widget's gradient, even when the looks match.
        let gradient_matches = gradient.is_some() == skin.has_gradient();
        let look = match state.0 {
            Some(current) if current == target && gradient_matches => continue,
            Some(current) if current.distance(&target) > 0.002 => current.mix(&target, t, glow_t),
            _ => target,
        };
        state.0 = Some(look);

        match (gradient, skin.has_gradient()) {
            (Some(mut gradient), true) => {
                paint_gradient(&mut gradient, &look);
                bg.0 = Color::NONE;
            }
            (None, true) => {
                commands.entity(entity).try_insert(gradient_of(&look));
                bg.0 = Color::NONE;
            }
            (Some(_), false) => {
                commands.entity(entity).try_remove::<BackgroundGradient>();
                bg.0 = look.fill;
            }
            (None, false) => bg.0 = look.fill,
        }
        *border = BorderColor {
            top: look.edge,
            right: look.edge,
            bottom: look.edge,
            left: look.stripe,
        };
        if let Some(style) = shadow.0.first_mut() {
            style.color = look.glow;
            style.blur_radius = px(look.glow_radius);
            style.spread_radius = px(look.glow_spread);
        }
        transform.translation = Val2::px(look.nudge.x, look.nudge.y);
        texts.paint(entity, look.text, look.stripe);
    }
}

/// Draws `look`'s fill as the widget's gradient.
fn paint_gradient(gradient: &mut BackgroundGradient, look: &Shade) {
    if let [Gradient::Linear(linear)] = gradient.0.as_mut_slice()
        && let [from, to] = linear.stops.as_mut_slice()
    {
        linear.angle = look.fill_angle;
        from.color = look.fill;
        to.color = look.fill_end;
    } else {
        *gradient = gradient_of(look);
    }
}

/// `look`'s fill as a gradient.
fn gradient_of(look: &Shade) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::new(
        look.fill_angle,
        vec![ColorStop::auto(look.fill), ColorStop::auto(look.fill_end)],
    ))
}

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
struct SkinTexts<'w, 's> {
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
    fn paint(&mut self, widget: Entity, color: Color, stripe: Color) {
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
fn paint_newcomers(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_beats_pressed_beats_hovered_beats_idle() {
        assert_eq!(ROW.pick(true, true, true), ROW.disabled);
        assert_eq!(ROW.pick(false, true, true), ROW.press);
        assert_eq!(ROW.pick(false, true, false), ROW.press);
        assert_eq!(ROW.pick(false, false, true), ROW.hover);
        assert_eq!(ROW.pick(false, false, false), ROW.idle);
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

    /// Display text is spaced out in proportion to its size, in the unit
    /// the size is given in; a size relative to the viewport gets none.
    #[test]
    fn display_spacing_follows_the_font_size() {
        assert_eq!(
            tracking(FontSize::Px(20.0), 0.08),
            LetterSpacing::Px(20.0 * 0.08)
        );
        assert_eq!(
            tracking(FontSize::Rem(2.0), 0.08),
            LetterSpacing::Rem(2.0 * 0.08)
        );
        assert_eq!(tracking(FontSize::Vh(5.0), 0.08), LetterSpacing::Px(0.0));
    }

    /// A look nudged away eases back towards where the other look sits,
    /// not further out.
    #[test]
    fn a_nudge_eases_back_as_well_as_out() {
        let palette = Palette::NEON;
        let (out, home) = (ROW.hover.resolve(&palette), ROW.idle.resolve(&palette));
        assert_eq!(out.nudge, Vec2::new(10.0, 0.0));
        assert_eq!(out.mix(&home, 0.5, 0.5).nudge, Vec2::new(5.0, 0.0));
        assert_eq!(out.mix(&home, 1.0, 1.0).nudge, home.nudge);
    }

    /// How far apart two looks are is their largest difference: a colour
    /// channel as it is, the glow's radius and spread and the nudge per
    /// 100px.
    #[test]
    fn looks_are_as_far_apart_as_their_largest_difference() {
        let base = Shade {
            glow_radius: 10.0,
            glow_spread: 10.0,
            nudge: Vec2::new(10.0, 10.0),
            ..ROW.idle.resolve(&Palette::NEON)
        };
        let apart = |a: &Shade, b: &Shade, by: f32| {
            let distance = a.distance(b);
            assert!((distance - by).abs() < 1e-6, "{distance} is not {by}");
        };
        apart(
            &base,
            &Shade {
                glow_radius: 60.0,
                ..base
            },
            0.5,
        );
        apart(
            &base,
            &Shade {
                glow_spread: 60.0,
                ..base
            },
            0.5,
        );
        apart(
            &base,
            &Shade {
                nudge: Vec2::new(60.0, 10.0),
                ..base
            },
            0.5,
        );
        let black = Shade {
            fill: Color::linear_rgb(0.0, 0.0, 0.0),
            ..base
        };
        let red = Shade {
            fill: Color::linear_rgb(0.25, 0.0, 0.0),
            ..base
        };
        apart(&black, &red, 0.25);
    }

    /// Easing set in seconds is 95% of the way there after those seconds,
    /// as a CSS transition of that duration would be; no time at all,
    /// however it is written, is no easing.
    #[test]
    fn easing_in_seconds_is_most_of_the_way_there_in_time() {
        let easing = SkinEasing::from_seconds(0.12, 0.3);
        let there = SkinEasing::step(easing.rate, 0.12);
        assert!((there - 0.95).abs() < 1e-3, "{there}");
        let glow_there = SkinEasing::step(easing.glow_rate, 0.3);
        assert!((glow_there - 0.95).abs() < 1e-3, "{glow_there}");
        assert_eq!(SkinEasing::step(easing.rate, 0.0), 0.0);
        for none in [0.0, -0.0, -1.0] {
            let easing = SkinEasing::from_seconds(none, none);
            assert_eq!(easing.rate, f32::INFINITY, "{none}");
            assert_eq!(easing.glow_rate, f32::INFINITY, "{none}");
        }
    }

    #[test]
    fn a_still_skin_looks_the_same_whatever_the_pointer_does() {
        for (disabled, pressed, hovered) in [
            (false, false, false),
            (false, false, true),
            (false, true, true),
            (true, false, false),
        ] {
            assert_eq!(ROW_INERT.pick(disabled, pressed, hovered), ROW_INERT.idle);
        }
    }

    /// The neon palette draws the kit's skins in the colours they had as
    /// constants, before the palette: nback looks as it did.
    #[test]
    fn the_neon_palette_keeps_the_skins_colours() {
        use neon::*;
        let look = |fill, edge, stripe, text, glow, nudge: f32| Shade {
            fill,
            fill_end: fill,
            fill_angle: LinearGradient::TO_BOTTOM,
            edge,
            stripe,
            text,
            glow,
            glow_radius: 22.0,
            glow_spread: 0.0,
            nudge: Vec2::new(nudge, 0.0),
        };
        let no_glow = rgba(157, 123, 255, 0.0);
        let row_hover = look(FILL_HOVER, MINT, MINT, MINT, GLOW_MINT, 10.0);
        let disabled = look(FILL_IDLE, EDGE_FAINT, VIOLET_DIM, TEXT_FAINT, no_glow, 0.0);
        let cases = [
            (
                ROW.idle,
                look(FILL_IDLE, EDGE, VIOLET, VIOLET, no_glow, 0.0),
            ),
            (ROW.hover, row_hover),
            (
                ROW.press,
                Shade {
                    fill: FILL_PRESS,
                    fill_end: FILL_PRESS,
                    ..row_hover
                },
            ),
            (ROW.disabled, disabled),
            (
                ROW_ACCENT.idle,
                look(MAGENTA, MAGENTA, MAGENTA, INK, GLOW_MAGENTA, 0.0),
            ),
            (
                ROW_ACCENT.hover,
                look(MINT, MINT, MINT, INK, GLOW_MINT, 10.0),
            ),
            (
                ROW_ACCENT.press,
                look(rgb(60, 200, 150), MINT, MINT, INK, GLOW_MINT, 10.0),
            ),
            (
                KEY.hover,
                Shade {
                    nudge: Vec2::new(0.0, 0.0),
                    ..row_hover
                },
            ),
            (
                KEY.press,
                Shade {
                    fill: FILL_PRESS,
                    fill_end: FILL_PRESS,
                    nudge: Vec2::new(0.0, 0.0),
                    ..row_hover
                },
            ),
            (
                TOGGLE_ON.idle,
                look(
                    rgb(12, 34, 34),
                    rgba(94, 255, 196, 0.35),
                    MINT,
                    TEXT,
                    no_glow,
                    0.0,
                ),
            ),
            (
                TOGGLE_OFF.idle,
                look(FILL_IDLE, EDGE_FAINT, VIOLET_DIM, TEXT_MUTED, no_glow, 0.0),
            ),
        ];
        for (i, (skin, was)) in cases.into_iter().enumerate() {
            assert_eq!(skin.resolve(&Palette::NEON), was, "case {i}");
        }
    }

    #[test]
    fn easing_runs_from_one_look_to_the_other() {
        let palette = Palette::NEON;
        let (from, to) = (ROW.idle.resolve(&palette), ROW.hover.resolve(&palette));
        assert_eq!(from.mix(&to, 0.0, 0.0).distance(&from), 0.0);
        assert!(from.mix(&to, 1.0, 1.0).distance(&to) < 1e-6);
        let halfway = from.mix(&to, 0.5, 0.5);
        assert!(halfway.distance(&from) > 0.0 && halfway.distance(&to) > 0.0);
        assert_eq!(halfway.nudge, to.nudge / 2.0);
        assert_eq!(SkinEasing::step(f32::INFINITY, 0.0), 1.0);
        let glow_behind = from.mix(&to, 1.0, 0.0);
        assert_eq!(glow_behind.fill, to.fill);
        assert_eq!(glow_behind.glow, from.glow);
    }
}
