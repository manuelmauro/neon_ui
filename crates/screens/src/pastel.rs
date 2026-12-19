//! The settings screen of a tea party game, in pastel paper.

use bevy::{prelude::*, ui::InteractionDisabled};
use pastel_ui::{
    calligraphy::{Swash, swash},
    containers::{heading, rule, screen_root, tape},
    controls::{PastelCheckbox, PastelChoice, PastelPager, PastelStepper, PastelTextButton},
    headless::{Choice, Pager, Stepper},
    pattern::{Pattern, PatternFill, patterned},
    scroll::PastelScroll,
    skin,
    theme::{self, Tint},
};

/// The settings of a tea party game.
pub fn tea_party() -> impl Scene {
    bsn! {
        @theme::paper()
        Children [
            @screen_root()
            Children [
                @PastelScroll
                Node {
                    flex_grow: 1.,
                    min_height: px(0),
                    padding: UiRect::new(px(20), px(20), px(28), px(28)),
                    row_gap: px(22),
                }
                Children [
                    @title()
                    --
                    @table_card()
                    --
                    @pattern_card()
                    --
                    @PastelPager
                    Pager { pages: 3 }
                    --
                    @actions()
                ]
            ]
        ]
    }
}

/// A scrolling list of `rows` checkboxes.
pub fn list(rows: usize) -> impl Scene {
    let rows: Vec<_> = (0..rows)
        .map(|row| {
            let label = format!("Option {row}");
            bsn! { @PastelCheckbox { @label: label } }
        })
        .collect();
    bsn! {
        @screen_root()
        Children [
            @PastelScroll
            Node { flex_grow: 1., min_height: px(0) }
            Children [ {rows} ]
        ]
    }
}

fn title() -> impl Scene {
    bsn! {
        Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center }
        Children [
            @theme::flourish("Tea Party", FontSize::Rem(3.5), Tint::CHROME)
            --
            @theme::caption("SETTINGS FOR THE TABLE")
        ]
    }
}

fn table_card() -> impl Scene {
    bsn! {
        @theme::card()
        Node { margin: UiRect::top(px(8)) }
        Children [
            @tape(Tint::FORWARD_WASH, Pattern::Dots, Tint::FORWARD.with_alpha(0.35))
            --
            @heading("Your table", theme::FONT_2XL, Tint::POINTER_WASH)
            --
            @theme::text("Pour what you like; the kettle is always on.", theme::FONT_SM, Tint::TEXT_MUTED)
            --
            @PastelChoice { @options: vec!["Tea".into(), "Coffee".into(), "Cocoa".into()] }
            Choice { selected: 0 }
            --
            @rule()
            --
            @PastelCheckbox { @label: "Extra honey", @checked: true }
            --
            @PastelCheckbox { @label: "A slice of lemon" }
            --
            Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center }
            Children [
                @theme::hand("Cups", theme::FONT_XL, Tint::TEXT)
                --
                @PastelStepper
                Stepper { value: 2, min: 1, max: 6 }
            ]
        ]
    }
}

fn pattern_card() -> impl Scene {
    let swatches: Vec<_> = Pattern::ALL
        .into_iter()
        .enumerate()
        .map(|(i, pattern)| {
            let (wash, ink) = [
                (Tint::CHROME_WASH, Tint::CHROME),
                (Tint::POINTER_WASH, Tint::POINTER),
                (Tint::FORWARD_WASH, Tint::FORWARD),
                (Tint::color(theme::pastel::BUTTER), Tint::CHROME),
            ][i % 4];
            let fill = PatternFill::new(pattern, ink.with_alpha(0.3)).scaled(14.0);
            let label = format!("{pattern:?}");
            let background = theme::tinted(wash, BackgroundColor);
            bsn! {
                Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(4) }
                Children [
                    @patterned(fill)
                    Node { width: px(64), height: px(64), border_radius: BorderRadius::all(px(14)) }
                    @{background}
                    --
                    @theme::text(label, theme::FONT_XS, Tint::TEXT_MUTED)
                ]
            }
        })
        .collect();
    bsn! {
        @theme::card()
        Children [
            @heading("Pattern book", theme::FONT_2XL, Tint::CHROME_WASH)
            --
            Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(10),
                row_gap: px(10),
                justify_content: JustifyContent::SpaceBetween,
            }
            Children [ {swatches} ]
        ]
    }
}

fn actions() -> impl Scene {
    bsn! {
        Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(14) }
        Children [
            Node { column_gap: px(12), justify_content: JustifyContent::Center }
            Children [
                @PastelTextButton { @label: "Later" }
                Node { min_width: px(120) }
                --
                @PastelTextButton { @label: "Pour the tea", @skin: skin::BUTTON_FORWARD }
                Node { min_width: px(160) }
            ]
            --
            @PastelTextButton { @label: "Sold out" }
            InteractionDisabled
            --
            @swash(Swash::Curl, Tint::FORWARD)
            Node { width: px(56) }
        ]
    }
}
