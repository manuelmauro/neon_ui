//! The same screen, in neon over deep space.

use bevy::{prelude::*, ui::InteractionDisabled};
use neon_ui::{
    NeonUiPlugins,
    containers::{rule, screen_root},
    controls::{Choice, NeonCheckbox, NeonChoice, NeonPager, NeonStepper, NeonTextButton},
    headless::{Pager, Stepper},
    scroll::NeonScroll,
    skin,
    theme::{self, Tint},
};

pub fn add(app: &mut App) {
    app.add_plugins(NeonUiPlugins)
        .insert_resource(ClearColor(theme::neon::VOID))
        .add_systems(Startup, spawn);
}

fn spawn(mut commands: Commands) {
    commands.spawn_scene(bsn! {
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
    });
}
