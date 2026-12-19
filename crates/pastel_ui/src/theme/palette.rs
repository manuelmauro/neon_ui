//! The colours: the [`Palette`] of [`Role`]s the kit draws with, the
//! [`Tint`]s widgets are given, the [`pastel`] colours of
//! [`Palette::PASTEL`], and scenes worked out from the palette as they
//! spawn.
//!
//! The roles mirror neon_ui's, so a game thinks of both kits alike: the
//! interface's own **chrome**, what the **pointer** (or the keyboard) is
//! on, and the way **forward**. Each comes as a deep ink, strong enough for
//! lines and text on paper, and a soft wash to fill with.

use bevy::{ecs::template::template, prelude::*};
pub use headless_ui::color::{rgb, rgba};

/// The colours of [`Palette::PASTEL`], by name: lavender chrome, mint
/// under the pointer, rose forward, in plum ink on cream paper.
pub mod pastel {
    use super::{rgb, rgba};
    use bevy::color::Color;

    /// The paper behind everything, and cards laid on it.
    pub const CREAM: Color = rgb(251, 246, 236);
    pub const CARD: Color = rgb(255, 253, 248);
    pub const CARD_DEEP: Color = rgb(245, 237, 225);

    /// Plum ink: text, and the ink of lines.
    pub const PLUM: Color = rgb(61, 44, 70);
    pub const PLUM_MUTED: Color = rgb(106, 86, 117);
    /// The least important text, still 4.5:1 on every paper.
    pub const PLUM_FAINT: Color = rgb(112, 93, 122);

    /// Lavender, its deep ink and a pressed wash.
    pub const LAVENDER: Color = rgb(233, 223, 247);
    pub const LAVENDER_INK: Color = rgb(123, 94, 167);
    /// Mint.
    pub const MINT: Color = rgb(212, 241, 228);
    pub const MINT_PRESS: Color = rgb(184, 230, 208);
    pub const MINT_INK: Color = rgb(47, 125, 98);
    /// Rose.
    pub const ROSE: Color = rgb(251, 220, 214);
    pub const ROSE_INK: Color = rgb(176, 78, 93);
    /// Two more washes for patterns and a game's own use.
    pub const BUTTER: Color = rgb(251, 240, 196);
    pub const SKY: Color = rgb(217, 233, 248);

    /// Frames: 3:1 against the papers, as the edge of a control must be.
    pub const EDGE: Color = rgb(146, 124, 160);
    pub const EDGE_FAINT: Color = rgba(61, 44, 70, 0.12);
    /// A soft plum shadow: paper lifting off paper.
    pub const SHADOW: Color = rgba(61, 44, 70, 0.16);
    /// A milky veil behind a modal card.
    pub const BACKDROP: Color = rgba(61, 44, 70, 0.32);
}

/// What a colour of the [`Palette`] is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[reflect(Clone, PartialEq, Hash)]
pub enum Role {
    /// The interface's own ink: headings' flourishes, frames that matter.
    Chrome,
    /// A wash of [`Role::Chrome`]: a calm fill.
    ChromeWash,
    /// What the pointer or the keyboard is on, as ink.
    Pointer,
    /// What the pointer is on, as a fill.
    PointerWash,
    /// [`Role::PointerWash`] pressed.
    PointerPress,
    /// The way forward: the action a screen leads to, a chosen option.
    Forward,
    ForwardWash,
    /// The paper behind everything.
    Paper,
    /// Cards on the paper, and widgets' fills at rest.
    Card,
    /// Cards deeper down, wells and tracks.
    CardDeep,
    /// Veils what is behind a modal.
    Backdrop,
    /// Frames around controls.
    Edge,
    /// Lines that should barely show.
    EdgeFaint,
    /// Shadows under what lifts off the page.
    Shadow,
    Text,
    TextMuted,
    TextFaint,
}

/// The game's colours, one per [`Role`]. The kit draws with this resource;
/// insert your own to restyle every widget.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct Palette {
    pub chrome: Color,
    pub chrome_wash: Color,
    pub pointer: Color,
    pub pointer_wash: Color,
    pub pointer_press: Color,
    pub forward: Color,
    pub forward_wash: Color,
    pub paper: Color,
    pub card: Color,
    pub card_deep: Color,
    pub backdrop: Color,
    pub edge: Color,
    pub edge_faint: Color,
    pub shadow: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_faint: Color,
}

impl Palette {
    /// Plum ink on cream paper, washed in lavender, mint and rose.
    pub const PASTEL: Palette = Palette {
        chrome: pastel::LAVENDER_INK,
        chrome_wash: pastel::LAVENDER,
        pointer: pastel::MINT_INK,
        pointer_wash: pastel::MINT,
        pointer_press: pastel::MINT_PRESS,
        forward: pastel::ROSE_INK,
        forward_wash: pastel::ROSE,
        paper: pastel::CREAM,
        card: pastel::CARD,
        card_deep: pastel::CARD_DEEP,
        backdrop: pastel::BACKDROP,
        edge: pastel::EDGE,
        edge_faint: pastel::EDGE_FAINT,
        shadow: pastel::SHADOW,
        text: pastel::PLUM,
        text_muted: pastel::PLUM_MUTED,
        text_faint: pastel::PLUM_FAINT,
    };

    pub const fn get(&self, role: Role) -> Color {
        match role {
            Role::Chrome => self.chrome,
            Role::ChromeWash => self.chrome_wash,
            Role::Pointer => self.pointer,
            Role::PointerWash => self.pointer_wash,
            Role::PointerPress => self.pointer_press,
            Role::Forward => self.forward,
            Role::ForwardWash => self.forward_wash,
            Role::Paper => self.paper,
            Role::Card => self.card,
            Role::CardDeep => self.card_deep,
            Role::Backdrop => self.backdrop,
            Role::Edge => self.edge,
            Role::EdgeFaint => self.edge_faint,
            Role::Shadow => self.shadow,
            Role::Text => self.text,
            Role::TextMuted => self.text_muted,
            Role::TextFaint => self.text_faint,
        }
    }

    /// The palette of `world`, or [`Palette::PASTEL`] if it has none.
    pub fn of(world: &World) -> &Palette {
        world.get_resource::<Palette>().unwrap_or(&Palette::PASTEL)
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::PASTEL
    }
}

/// A colour given to the kit: a [`Role`] of the [`Palette`], or a fixed
/// colour, either with its alpha replaced.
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
    pub const CHROME_WASH: Tint = Tint::role(Role::ChromeWash);
    pub const POINTER: Tint = Tint::role(Role::Pointer);
    pub const POINTER_WASH: Tint = Tint::role(Role::PointerWash);
    pub const POINTER_PRESS: Tint = Tint::role(Role::PointerPress);
    pub const FORWARD: Tint = Tint::role(Role::Forward);
    pub const FORWARD_WASH: Tint = Tint::role(Role::ForwardWash);
    pub const PAPER: Tint = Tint::role(Role::Paper);
    pub const CARD: Tint = Tint::role(Role::Card);
    pub const CARD_DEEP: Tint = Tint::role(Role::CardDeep);
    pub const BACKDROP: Tint = Tint::role(Role::Backdrop);
    pub const EDGE: Tint = Tint::role(Role::Edge);
    pub const EDGE_FAINT: Tint = Tint::role(Role::EdgeFaint);
    pub const SHADOW: Tint = Tint::role(Role::Shadow);
    pub const TEXT: Tint = Tint::role(Role::Text);
    pub const TEXT_MUTED: Tint = Tint::role(Role::TextMuted);
    pub const TEXT_FAINT: Tint = Tint::role(Role::TextFaint);
    /// Nothing at all.
    pub const NONE: Tint = Tint::color(Color::NONE);
    /// A shadow that isn't there: the shadow's colour, fully transparent,
    /// so a widget easing to or from it fades rather than greys.
    pub const NO_SHADOW: Tint = Tint::SHADOW.with_alpha(0.0);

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

/// Keeps the shared parts that draw something in the palette: focus rings
/// in the pointer's ink, as keyboard focus looks like hover, and the
/// overscroll glow in the chrome's.
pub(super) fn light_shared_parts(
    palette: Res<Palette>,
    mut ring: ResMut<headless_ui::focus::FocusRing>,
    mut glow: ResMut<headless_ui::overscroll::OverscrollGlow>,
) {
    // Only on a real change: a ring written is put on its node again,
    // and laid out.
    if ring.color != palette.pointer {
        ring.color = palette.pointer;
    }
    glow.set_if_neq(headless_ui::overscroll::OverscrollGlow(palette.chrome));
}

#[cfg(test)]
mod tests {
    use headless_ui::color::{composite, contrast};

    use super::*;

    /// Text reads at 4.5:1 and the inks and frames that identify controls
    /// at 3:1 (WCAG 1.4.3 and 1.4.11), on every paper and every wash a
    /// widget is filled with.
    #[test]
    fn the_pastel_palette_meets_wcag_contrast() {
        let p = Palette::PASTEL;
        let papers = [
            ("paper", p.paper),
            ("card", p.card),
            ("card deep", p.card_deep),
            ("chrome wash", p.chrome_wash),
            ("pointer wash", p.pointer_wash),
            ("pointer press", p.pointer_press),
            ("forward wash", p.forward_wash),
        ];
        for (name, background) in papers {
            for (role, color, least) in [
                ("text", p.text, 4.5),
                ("text muted", p.text_muted, 4.5),
                ("chrome", p.chrome, 3.0),
                ("pointer", p.pointer, 3.0),
                ("forward", p.forward, 3.0),
            ] {
                let ratio = contrast(color, background);
                assert!(
                    ratio >= least,
                    "{role} over {name} is {ratio:.2}:1, under {least}:1"
                );
            }
        }
        // The faintest text, and frames, on the papers.
        for (name, background) in &papers[..3] {
            for (role, color, least) in [("text faint", p.text_faint, 4.5), ("edge", p.edge, 3.0)] {
                let ratio = contrast(color, *background);
                assert!(
                    ratio >= least,
                    "{role} over {name} is {ratio:.2}:1, under {least}:1"
                );
            }
        }
        // Text on a card behind the backdrop's veil.
        let veiled = composite(p.backdrop, p.paper);
        assert!(contrast(p.text, p.card) >= 4.5 && contrast(p.card, veiled) > 1.0);
        // Card-coloured text on a deep ink fill.
        for ink in [p.chrome, p.pointer, p.forward] {
            assert!(contrast(p.card, ink) >= 4.5, "{ink:?}");
        }
    }

    #[test]
    fn a_tint_is_a_role_of_the_palette_or_a_fixed_colour() {
        let palette = Palette {
            pointer: Color::srgb(0.0, 0.5, 0.5),
            ..Palette::PASTEL
        };
        assert_eq!(Tint::POINTER.resolve(&palette), palette.pointer);
        assert_eq!(Tint::POINTER.resolve(&Palette::PASTEL), pastel::MINT_INK);
        assert_eq!(Tint::from(Color::WHITE).resolve(&palette), Color::WHITE);
        assert_eq!(
            Tint::SHADOW.with_alpha(0.0).resolve(&palette),
            palette.shadow.with_alpha(0.0)
        );
    }
}
