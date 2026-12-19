//! Neon over deep space: the tea party's settings, as pastel has them, and
//! a gallery of what they leave out: the display widgets and the dropdown,
//! which only this kit has, and a carousel of the shared headless parts.

use bevy::{math::DVec2, prelude::*, ui::InteractionDisabled};
use neon_ui::{
    chart::{Axis, Format, NeonChart, Scale, Series, Ticks},
    containers::{rule, screen_root},
    controls::{
        Choice, NeonCheckbox, NeonChoice, NeonDropdown, NeonPager, NeonStepper, NeonTextButton,
    },
    display::{Column, NeonDots, NeonMeter, NeonStat, NeonTable},
    headless::{Carousel, CarouselPage, PageSwipe, Pager, Stepper},
    scroll::NeonScroll,
    skin,
    theme::{self, Tint},
};

/// The settings of a tea party game.
pub fn tea_party() -> impl Scene {
    bsn! {
        @screen_root()
        Children [
            @NeonScroll
            Node {
                flex_grow: 1.,
                min_height: px(0),
                padding: UiRect::new(px(20), px(20), px(28), px(28)),
                row_gap: px(22),
            }
            Children [
                @theme::display("TEA PARTY", theme::FONT_3XL, Tint::CHROME)
                --
                @theme::panel()
                Children [
                    @theme::caption("YOUR TABLE")
                    --
                    @NeonChoice { @options: vec!["TEA".into(), "COFFEE".into(), "COCOA".into()] }
                    Choice { selected: 0 }
                    --
                    @rule()
                    --
                    @NeonCheckbox { @label: "EXTRA HONEY", @checked: true }
                    --
                    @NeonCheckbox { @label: "A SLICE OF LEMON" }
                    --
                    @NeonStepper { @suffix: " CUPS" }
                    Stepper { value: 2, min: 1, max: 6 }
                ]
                --
                @NeonPager
                Pager { pages: 3 }
                --
                @NeonTextButton { @label: "LATER" }
                Node { height: px(56) }
                --
                @NeonTextButton { @label: "POUR THE TEA", @skin: skin::ROW_ACCENT }
                Node { height: px(56) }
                --
                @NeonTextButton { @label: "SOLD OUT" }
                InteractionDisabled
            ]
        ]
    }
}

/// A scrolling list of `rows` checkboxes.
pub fn list(rows: usize) -> impl Scene {
    let rows: Vec<_> = (0..rows)
        .map(|row| {
            let label = format!("OPTION {row}");
            bsn! { @NeonCheckbox { @label: label } }
        })
        .collect();
    bsn! {
        @screen_root()
        Children [
            @NeonScroll
            Node { flex_grow: 1., min_height: px(0) }
            Children [ {rows} ]
        ]
    }
}

/// Games in the gallery's chart and table.
const GAMES: usize = 9;

/// A progress screen: every display widget, a dropdown and a carousel.
pub fn gallery() -> impl Scene {
    let table = NeonTable::new([Column::new("GAME", 40.0), Column::new("SCORE", 60.0)]);
    let rows = table.rows(
        (0..GAMES)
            .map(|game| {
                vec![
                    NeonTable::cell(format!("{}", game + 1), Tint::TEXT_MUTED),
                    NeonTable::cell(format!("{}%", score(game)), Tint::TEXT),
                ]
            })
            .collect(),
    );
    let table = bsn! {
        table
        Node { width: percent(100) }
        Children [ {rows} ]
    };
    let chart = scores(0);
    let chart = bsn! {
        chart
        // Its axis labels sit outside it, on the left.
        Node { align_self: AlignSelf::Stretch, height: px(160), margin: UiRect::left(px(30)) }
    };
    bsn! {
        @screen_root()
        Children [
            @NeonScroll
            Node {
                flex_grow: 1.,
                min_height: px(0),
                padding: UiRect::new(px(20), px(20), px(28), px(28)),
                row_gap: px(22),
            }
            Children [
                @NeonStat { value: {"3-BACK".to_string()}, @caption: "BEST LEVEL" }
                --
                @NeonMeter { @label: "POSITION", value: { Some(0.8) } }
                --
                @NeonDropdown { @options: vec!["ENGLISH".into(), "ITALIANO".into(), "FRANÇAIS".into()] }
                --
                @{chart}
                --
                Carousel
                Pager { pages: 3 }
                PageSwipe
                Node { width: percent(100) }
                Children [
                    CarouselPage(0)
                    Children [ @NeonTextButton { @label: "FIRST" } ]
                    --
                    CarouselPage(1)
                    Children [ @NeonTextButton { @label: "SECOND" } ]
                    --
                    CarouselPage(2)
                    Children [ @NeonTextButton { @label: "THIRD" } ]
                ]
                --
                @NeonDots { @count: 3, current: 0 }
                --
                @{table}
            ]
        ]
    }
}

/// The score, in percent, of a game of the gallery.
fn score(game: usize) -> usize {
    40 + game * 37 % 50
}

/// The gallery's chart, its scores moved on by `games`.
pub fn scores(games: usize) -> NeonChart {
    let data: Vec<DVec2> = (0..GAMES)
        .map(|game| DVec2::new(game as f64, score(game + games) as f64))
        .collect();
    NeonChart::new(Scale::linear(0.0, (GAMES - 1) as f64))
        .axis(
            Axis::left(Scale::linear(0.0, 100.0))
                .ticks(Ticks::Nice(5))
                .format(Format::percent())
                .grid(Tint::CHROME.with_alpha(0.2)),
        )
        .series(Series::line(data.clone()).color(Tint::CHROME))
        .series(Series::points(data).color(Tint::POINTER))
}
