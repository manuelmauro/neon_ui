//! [`PastelPager`]: quiet arrows around "page of pages".

use bevy::prelude::*;

use super::PastelTextButton;
use crate::{
    headless::{Pager, PagerStep},
    skin,
    theme::{self, Face, Tint},
};

/// Previous and next arrows, in ink until the pointer comes, around the
/// page in the handwriting face, over the headless [`Pager`] it comes with,
/// which you patch: `@PastelPager Pager { pages: 4 }`.
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(PastelPagerProps)]
#[reflect(Component, Clone, Default)]
pub struct PastelPager;

/// Props of a [`PastelPager`]; it has none of its own.
#[derive(Default)]
pub struct PastelPagerProps {}

impl PastelPager {
    fn scene(_: PastelPagerProps) -> impl Scene {
        bsn! {
            Pager
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
            }
            Children [
                @PastelTextButton { @label: "‹", @skin: skin::QUIET, @font_size: theme::FONT_3XL, @face: Face::Body }
                PagerStep::Previous
                Node { width: px(theme::TARGET_MIN), height: px(theme::TARGET_MIN), padding: UiRect::ZERO }
                --
                @theme::hand("", theme::FONT_LG, Tint::TEXT_MUTED)
                PagerLabel
                TextLayout { justify: Justify::Center }
                Node { min_width: px(64), justify_content: JustifyContent::Center }
                --
                @PastelTextButton { @label: "›", @skin: skin::QUIET, @font_size: theme::FONT_3XL, @face: Face::Body }
                PagerStep::Next
                Node { width: px(theme::TARGET_MIN), height: px(theme::TARGET_MIN), padding: UiRect::ZERO }
            ]
        }
    }

    /// What a pager shows for its page.
    pub fn label(pager: &Pager) -> String {
        format!("{} of {}", pager.page + 1, pager.pages.max(1))
    }
}

/// The text a [`PastelPager`] writes its page in.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct PagerLabel;

type ChangedPagers<'w, 's> =
    Query<'w, 's, (Entity, &'static Pager), (With<PastelPager>, Changed<Pager>)>;

pub(super) fn label_pagers(
    pagers: ChangedPagers,
    children: Query<&Children>,
    mut labels: Query<&mut Text, With<PagerLabel>>,
) {
    for (entity, pager) in &pagers {
        for part in children.iter_descendants(entity) {
            if let Ok(mut text) = labels.get_mut(part) {
                text.0 = PastelPager::label(pager);
            }
        }
    }
}
