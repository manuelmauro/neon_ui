//! Design tokens, typography and the animated look of interactive widgets.
//!
//! The look is neon over deep space: violet is the interface's own chrome,
//! mint is what the pointer (or the keyboard) is on, magenta is the way
//! forward. Square corners, hairline frames with a thick accent stripe, a
//! condensed face, and glows instead of drop shadows. Surfaces are
//! translucent, so a scene drawn behind the UI shows through.

use bevy::{
    color::Mix,
    ecs::system::SystemParam,
    input::touch::{TouchInput, TouchPhase},
    input_focus::{InputFocus, InputFocusVisible, tab_navigation::TabIndex},
    picking::{cursor::EntityCursor, events::PointerPress, hover::Hovered, pointer::PointerId},
    prelude::*,
    text::{FontSourceTemplate, LetterSpacing},
    ui::{InteractionDisabled, Pressed},
    ui_widgets::Button,
    window::SystemCursorIcon,
};

use crate::focus::FocusIndicator;

/// Body face. Embedded by [`crate::NeonUiPlugin`].
pub const FONT: &str = "embedded://neon_ui/fonts/Rajdhani-SemiBold.ttf";
/// Display face, for titles and numbers that matter.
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

/// The three neons, and the violet's dim twin for resting frames.
pub const VIOLET: Color = rgb(157, 123, 255);
pub const VIOLET_DIM: Color = rgb(92, 72, 170);
pub const MINT: Color = rgb(94, 255, 196);
pub const MAGENTA: Color = rgb(255, 79, 196);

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

/// Widget fills at rest, under the pointer and pressed. Opaque: bevy_ui
/// blends in linear light, where faint translucent tints come out brighter
/// than they read here. These are the neons faintly over black.
pub const FILL_IDLE: Color = rgb(17, 13, 36);
pub const FILL_HOVER: Color = rgb(10, 40, 36);
pub const FILL_PRESS: Color = rgb(16, 70, 56);

/// Glows: a neon's light spilling onto what is around it.
pub const GLOW_VIOLET: Color = rgba(157, 123, 255, 0.30);
pub const GLOW_MINT: Color = rgba(94, 255, 196, 0.45);
pub const GLOW_MAGENTA: Color = rgba(255, 79, 196, 0.40);
/// A transparent glow, for looks that don't shine.
pub const NO_GLOW: Color = rgba(157, 123, 255, 0.0);

pub const TEXT: Color = rgb(234, 231, 255);
pub const TEXT_MUTED: Color = rgb(150, 142, 200);
pub const TEXT_FAINT: Color = rgba(150, 142, 200, 0.5);
/// Text on a neon fill.
pub const INK: Color = rgb(8, 5, 20);

pub const FOCUS_RING: Color = MINT;

/// The empty part of a bar or meter.
pub const TRACK: Color = rgba(157, 123, 255, 0.12);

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
pub fn text(content: impl Into<String>, size: FontSize, color: Color) -> impl Scene {
    styled_text(content.into(), FONT, size, LetterSpacing::Px(0.5), color)
}

/// A text node in the display face, spaced out like a label on a console.
pub fn display(content: impl Into<String>, size: FontSize, color: Color) -> impl Scene {
    styled_text(
        content.into(),
        FONT_DISPLAY,
        size,
        tracking(size, 0.08),
        color,
    )
}

/// A small spaced-out caption above a group of controls.
pub fn caption(content: impl Into<String>) -> impl Scene {
    styled_text(
        content.into(),
        FONT_DISPLAY,
        FONT_XS,
        LetterSpacing::Px(3.0),
        TEXT_MUTED,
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
    font: &'static str,
    size: FontSize,
    spacing: LetterSpacing,
    color: Color,
) -> impl Scene {
    bsn! {
        Text(content)
        TextFont {
            font: FontSourceTemplate::Handle(font),
            font_size: size,
        }
        spacing
        TextColor(color)
    }
}

/// A framed translucent panel: hairline edges, a thick violet top and a
/// faint glow, like the screens of a ship's console.
pub fn panel() -> impl Scene {
    bsn! {
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            padding: UiRect::new(px(28), px(28), px(24), px(24)),
            row_gap: px(14),
            border: UiRect::new(px(1), px(1), px(3), px(1)),
        }
        BackgroundGradient::from(LinearGradient::to_bottom(vec![
            ColorStop::auto(SURFACE),
            ColorStop::auto(SURFACE_DEEP),
        ]))
        BorderColor { top: VIOLET, right: EDGE, bottom: EDGE, left: EDGE }
        BoxShadow::new(GLOW_VIOLET.with_alpha(0.06), px(0), px(0), px(0), px(40))
    }
}

/// A one-pixel line fading out to the right, between groups of controls.
pub fn rule() -> impl Scene {
    bsn! {
        Node { width: percent(100), height: px(1) }
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::auto(VIOLET.with_alpha(0.7)),
            ColorStop::auto(VIOLET.with_alpha(0.0)),
        ]))
    }
}

// ── skins: the animated look of interactive widgets ─────────────────

/// How a widget looks in one interaction state.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Look {
    pub fill: Color,
    /// The hairline frame.
    pub edge: Color,
    /// The thick stripe on the left edge.
    pub stripe: Color,
    /// Text anywhere inside the widget, except under [`OwnTextColor`] or
    /// another skinned widget.
    pub text: Color,
    pub glow: Color,
    /// How far the widget slides right, in logical pixels.
    pub nudge: f32,
}

impl Look {
    fn mix(&self, other: &Look, t: f32) -> Look {
        Look {
            fill: self.fill.mix(&other.fill, t),
            edge: self.edge.mix(&other.edge, t),
            stripe: self.stripe.mix(&other.stripe, t),
            text: self.text.mix(&other.text, t),
            glow: self.glow.mix(&other.glow, t),
            nudge: self.nudge + (other.nudge - self.nudge) * t,
        }
    }

    fn distance(&self, other: &Look) -> f32 {
        let color = |a: Color, b: Color| {
            let (a, b) = (a.to_linear().to_vec4(), b.to_linear().to_vec4());
            (a - b).abs().max_element()
        };
        color(self.fill, other.fill)
            .max(color(self.edge, other.edge))
            .max(color(self.stripe, other.stripe))
            .max(color(self.text, other.text))
            .max(color(self.glow, other.glow))
            .max((self.nudge - other.nudge).abs() / 100.0)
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

/// The look currently on screen, between two [`Skin`] looks while easing.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct SkinState(Option<Look>);

/// Keeps the text colour of this entity and everything under it, instead of
/// taking the text colour of the [`Skin`] around it.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct OwnTextColor;

/// A widget that can't be used right now: faded, flat and still.
pub const DISABLED: Look = Look {
    fill: FILL_IDLE,
    edge: EDGE_FAINT,
    stripe: VIOLET_DIM,
    text: TEXT_FAINT,
    glow: NO_GLOW,
    nudge: 0.0,
};

const ROW_HOVER: Look = Look {
    fill: FILL_HOVER,
    edge: MINT,
    stripe: MINT,
    text: MINT,
    glow: GLOW_MINT,
    nudge: 10.0,
};

/// A menu entry: a violet outline, lit mint and nudged right under the
/// pointer.
pub const ROW: Skin = Skin {
    idle: Look {
        fill: FILL_IDLE,
        edge: EDGE,
        stripe: VIOLET,
        text: VIOLET,
        glow: NO_GLOW,
        nudge: 0.0,
    },
    hover: ROW_HOVER,
    press: Look {
        fill: FILL_PRESS,
        ..ROW_HOVER
    },
    disabled: DISABLED,
};

/// The action a screen leads to: a magenta slab.
pub const ROW_ACCENT: Skin = Skin {
    idle: Look {
        fill: MAGENTA,
        edge: MAGENTA,
        stripe: MAGENTA,
        text: INK,
        glow: GLOW_MAGENTA,
        nudge: 0.0,
    },
    hover: Look {
        fill: MINT,
        edge: MINT,
        stripe: MINT,
        text: INK,
        glow: GLOW_MINT,
        nudge: 10.0,
    },
    press: Look {
        fill: rgb(60, 200, 150),
        edge: MINT,
        stripe: MINT,
        text: INK,
        glow: GLOW_MINT,
        nudge: 10.0,
    },
    disabled: DISABLED,
};

/// A small square control (steppers, pagination): lights up, doesn't move.
pub const KEY: Skin = Skin {
    idle: ROW.idle,
    hover: Look {
        nudge: 0.0,
        ..ROW.hover
    },
    press: Look {
        nudge: 0.0,
        ..ROW.press
    },
    disabled: DISABLED,
};

/// A checked checkbox.
pub const TOGGLE_ON: Skin = Skin {
    idle: Look {
        fill: rgb(12, 34, 34),
        edge: rgba(94, 255, 196, 0.35),
        stripe: MINT,
        text: TEXT,
        glow: NO_GLOW,
        nudge: 0.0,
    },
    hover: KEY.hover,
    press: KEY.press,
    disabled: DISABLED,
};

/// An unchecked checkbox.
pub const TOGGLE_OFF: Skin = Skin {
    idle: Look {
        fill: FILL_IDLE,
        edge: EDGE_FAINT,
        stripe: VIOLET_DIM,
        text: TEXT_MUTED,
        glow: NO_GLOW,
        nudge: 0.0,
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
    bsn! {
        skin
        Node { border: { STRIPE_BORDER } }
        BackgroundColor({ idle.fill })
        BorderColor { top: { idle.edge }, right: { idle.edge }, bottom: { idle.edge }, left: { idle.stripe } }
        BoxShadow::new(idle.glow, px(0), px(0), px(0), px(22))
        UiTransform
    }
}

/// Registers skin easing, the disabled cursor and the fix for quick taps.
pub(crate) struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<Skin>()
            .register_type::<SkinState>()
            .register_type::<OwnTextColor>()
            .register_type::<Interactive>()
            .add_observer(track_touch_presses)
            .add_observer(show_disabled_cursor)
            .add_observer(show_enabled_cursor)
            .add_systems(Update, (release_touch_presses, animate_skins).chain());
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
            .insert(EntityCursor::System(SystemCursorIcon::NotAllowed));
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
        commands.entity(press.entity).insert(TouchPress(id));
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
                commands.entity(entity).remove::<(Pressed, TouchPress)>();
            }
        }
    }
}

/// How fast widgets ease towards their target look (per second; the
/// remaining difference shrinks by `e^-rate` each second).
const SKIN_EASE_RATE: f32 = 24.0;

type SkinQuery<'w> = (
    Entity,
    &'w Skin,
    &'w mut SkinState,
    Option<&'w Hovered>,
    Has<Pressed>,
    Has<InteractionDisabled>,
    &'w mut BackgroundColor,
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
) {
    let focused = focus.get().filter(|_| focus_visible.0);
    let t = 1.0 - (-SKIN_EASE_RATE * time.delta_secs()).exp();
    for item in &mut widgets {
        let (
            entity,
            skin,
            mut state,
            hovered,
            pressed,
            disabled,
            mut bg,
            mut border,
            mut shadow,
            mut transform,
        ) = item;
        // Keyboard focus looks like hover, so the keyboard user sees where they are.
        let hovered = hovered.is_some_and(|h| h.get()) || focused == Some(entity);
        let target = skin.pick(disabled, pressed, hovered);
        let look = match state.0 {
            Some(current) if current == target => continue,
            Some(current) if current.distance(&target) > 0.002 => current.mix(&target, t),
            _ => target,
        };
        state.0 = Some(look);

        bg.0 = look.fill;
        *border = BorderColor {
            top: look.edge,
            right: look.edge,
            bottom: look.edge,
            left: look.stripe,
        };
        if let Some(style) = shadow.0.first_mut() {
            style.color = look.glow;
        }
        transform.translation.x = px(look.nudge);
        texts.paint(entity, look.text);
    }
}

type PaintStop = Or<(With<Skin>, With<OwnTextColor>)>;

/// The text inside skinned widgets.
#[derive(SystemParam)]
struct SkinTexts<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    colors: Query<'w, 's, &'static mut TextColor>,
    /// Where painting stops: nested widgets paint their own text.
    stops: Query<'w, 's, (), PaintStop>,
    stack: Local<'s, Vec<Entity>>,
}

impl SkinTexts<'_, '_> {
    /// Colours the text under `widget`, down to nested skinned widgets and
    /// [`OwnTextColor`].
    fn paint(&mut self, widget: Entity, color: Color) {
        let stack = &mut *self.stack;
        stack.clear();
        stack.extend(self.children.get(widget).into_iter().flatten());
        while let Some(entity) = stack.pop() {
            if self.stops.contains(entity) {
                continue;
            }
            if let Ok(mut text) = self.colors.get_mut(entity) {
                text.0 = color;
            }
            stack.extend(self.children.get(entity).into_iter().flatten());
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
    fn easing_runs_from_one_look_to_the_other() {
        let (from, to) = (ROW.idle, ROW.hover);
        assert_eq!(from.mix(&to, 0.0).distance(&from), 0.0);
        assert!(from.mix(&to, 1.0).distance(&to) < 1e-6);
        let halfway = from.mix(&to, 0.5);
        assert!(halfway.distance(&from) > 0.0 && halfway.distance(&to) > 0.0);
        assert_eq!(halfway.nudge, to.nudge / 2.0);
    }
}
