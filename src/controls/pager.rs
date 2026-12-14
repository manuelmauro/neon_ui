//! [`NeonPager`]: the neon look of a headless [`Pager`].

use bevy::prelude::*;

use super::NeonTextButton;
use crate::{
    headless::{Pager, PagerStep},
    skin,
    theme::{self, Tint},
};

/// Previous and next arrows around a "page / pages" label, for a list too
/// long for one screen. Pages count from 0; the label from 1. The arrows
/// are light, frameless until touched, but each a full touch target; put
/// a [`PageSwipe`](crate::headless::PageSwipe) around the list and the
/// pager for a swipe to turn the page too.
///
/// The page and the number of pages are on the headless [`Pager`] it comes
/// with: patch it to set them. The buttons move the page within `0..pages`
/// and trigger a [`PageChanged`](crate::headless::PageChanged) on the
/// pager; the game's observer shows that page. An arrow with nowhere to
/// go (back on the first page, on on the last) is disabled, as a
/// stepper's key at the end of its range. Setting the page from code
/// moves the label and the arrows' state but triggers nothing.
///
/// ```ignore
/// bsn! { @NeonPager Pager { pages: 3 } on(show_page) }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonPagerProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonPager;

/// Props of a [`NeonPager`]; it has none of its own.
#[derive(Default)]
pub struct NeonPagerProps {}

impl NeonPager {
    fn scene(_: NeonPagerProps) -> impl Scene {
        bsn! {
            Pager
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: px(0),
            }
            Children [
                @NeonTextButton { @label: "‹", @skin: skin::KEY_QUIET, @font_size: theme::FONT_XL }
                PagerStep::Previous
                Node { width: px(theme::TARGET_MIN), height: px(theme::TARGET_MIN) }
                --
                @theme::text("", theme::FONT_SM, Tint::TEXT_MUTED)
                PagerLabel
                // Centred between the arrows, however wide the number.
                TextLayout { justify: Justify::Center }
                Node { min_width: px(48), justify_content: JustifyContent::Center }
                --
                @NeonTextButton { @label: "›", @skin: skin::KEY_QUIET, @font_size: theme::FONT_XL }
                PagerStep::Next
                Node { width: px(theme::TARGET_MIN), height: px(theme::TARGET_MIN) }
            ]
        }
    }

    /// The label for `pager`, as "page / pages" counted from 1.
    pub fn label(pager: &Pager) -> String {
        format!("{} / {}", pager.page + 1, pager.pages.max(1))
    }
}

/// The "page / pages" text of a [`NeonPager`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct PagerLabel;

/// Neon pagers whose page or pages changed.
type ChangedPagers<'w, 's> =
    Query<'w, 's, (Entity, &'static Pager), (With<NeonPager>, Changed<Pager>)>;

/// Writes each new or changed neon pager's label.
pub(super) fn label_pagers(
    pagers: ChangedPagers,
    children: Query<&Children>,
    mut labels: Query<&mut Text, With<PagerLabel>>,
) {
    for (entity, pager) in &pagers {
        for part in children.iter_descendants(entity) {
            if let Ok(mut text) = labels.get_mut(part) {
                text.0 = NeonPager::label(pager);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pager_label_counts_from_one() {
        assert_eq!(NeonPager::label(&Pager { page: 0, pages: 3 }), "1 / 3");
        assert_eq!(NeonPager::label(&Pager { page: 2, pages: 3 }), "3 / 3");
        assert_eq!(NeonPager::label(&Pager { page: 0, pages: 0 }), "1 / 1");
    }
}
