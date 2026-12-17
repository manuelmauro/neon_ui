//! Screens and what groups controls on them: [`screen_root`], headings
//! with a brushed underline ([`heading`]), calligraphic dividers
//! ([`rule`]), strips of washi [`tape`], and [`PastelModal`] cards.

use bevy::{
    input_focus::tab_navigation::TabGroup,
    picking::Pickable,
    prelude::*,
    ui::{FixedNode, OverrideClip},
    ui_widgets::{ModalDialog, ModalDialogBarrier},
};
use headless_ui::safe_area::SafeAreaRoot;

use crate::{
    calligraphy::{Swash, swash},
    pattern::{Pattern, PatternFill, pattern_layer},
    theme::{self, Tint, tinted},
};

/// A screen's root: the whole window, inside the safe area, a tab group
/// for keyboard navigation. Patch in a `Node` for its layout, give it a
/// [`paper`](theme::paper) to lie on, and despawn it with the screen's
/// state.
pub fn screen_root() -> impl Scene {
    bsn! {
        SafeAreaRoot
        TabGroup
        Node {
            // Bevy lays roots out in a grid whose row grows with them: in the
            // flow, 100% would be the window's height at least.
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
        }
    }
}

/// A heading in the handwriting face, a brushed stroke of `wash` under it
/// as though underlined with a highlighter.
pub fn heading(title: impl Into<String>, size: FontSize, wash: impl Into<Tint>) -> impl Scene {
    let title = title.into();
    let wash = wash.into();
    bsn! {
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Start,
        }
        Children [
            @theme::hand(title, size, Tint::TEXT)
            ZIndex(1)
            --
            // Under the words' baseline, behind their tails.
            @swash(Swash::Underline, wash)
            Node {
                width: px(180),
                margin: UiRect::top(px(-18)),
            }
        ]
    }
}

/// A divider: an ornament written with a broad nib, two waves meeting in a
/// bow, centred between groups of controls.
pub fn rule() -> impl Scene {
    bsn! {
        Node {
            width: percent(100),
            justify_content: JustifyContent::Center,
            margin: UiRect::vertical(px(4)),
        }
        Children [
            @swash(Swash::Divider, Tint::CHROME)
            Node { width: px(220) }
        ]
    }
}

/// A strip of washi tape, as though holding its card to the page:
/// translucent paper in `wash`, printed with `pattern` in `ink`, turned a
/// little. It lies over the top edge of its parent, in the middle; patch
/// its `Node` to move it.
pub fn tape(wash: impl Into<Tint>, pattern: Pattern, ink: impl Into<Tint>) -> impl Scene {
    let fill = tinted(wash, |c: Color| BackgroundColor(c.with_alpha(0.85)));
    let print = PatternFill::new(pattern, ink.into()).scaled(10.0);
    bsn! {
        Node {
            position_type: PositionType::Absolute,
            width: px(84),
            height: px(24),
            top: px(-12),
            left: percent(50),
            margin: UiRect::left(px(-42)),
            border_radius: BorderRadius::all(px(2)),
        }
        UiTransform { rotation: Rot2::degrees(-4.0) }
        @{fill}
        Pickable::IGNORE
        ZIndex(2)
        Children [ @pattern_layer(print, BorderRadius::all(px(2))) ]
    }
}

/// How high modals are drawn over the rest of the UI.
pub const MODAL_Z: i32 = 10;

/// A [`card`](theme::card) over a veil on everything behind it, built on
/// Bevy's headless [`ModalDialog`]: keyboard focus stays inside the card
/// and moves into it when it opens. Esc, or a press on the veil, triggers
/// `RequestClose` on the modal: close it from an observer there.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(PastelModalProps)]
#[reflect(Component, Clone, Default)]
pub struct PastelModal;

/// Props of a [`PastelModal`].
pub struct PastelModalProps {
    /// What the card holds.
    pub contents: Box<dyn SceneList>,
    /// The card's width; it never grows past the screen.
    pub width: Val,
}

impl Default for PastelModalProps {
    fn default() -> Self {
        Self {
            contents: Box::new(bsn_list! {}),
            width: Val::Auto,
        }
    }
}

impl PastelModal {
    fn scene(props: PastelModalProps) -> impl Scene {
        let backdrop = tinted(Tint::BACKDROP, BackgroundColor);
        bsn! {
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(theme::SP_LG),
            }
            ModalDialogBarrier
            FixedNode
            OverrideClip
            @{backdrop}
            GlobalZIndex(MODAL_Z)
            Children [
                @theme::card()
                ModalDialog
                Node { width: {props.width}, max_width: percent(100) }
                Children [ {props.contents} ]
            ]
        }
    }
}
