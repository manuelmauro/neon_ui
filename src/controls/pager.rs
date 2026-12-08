//! [`NeonPager`]: previous and next buttons around a "page / pages" label.

use bevy::{prelude::*, ui_widgets::Activate};

use super::NeonTextButton;
use crate::{
    skin,
    theme::{self, Tint},
};

/// Previous and next buttons around a "page / pages" label, for a list too
/// long for one screen. Pages count from 0; the label from 1.
///
/// The page lives on the component. The buttons move it within
/// `0..pages` and trigger a [`PageChanged`] on the pager; the game's
/// observer shows that page. Setting `page` from code moves the label but
/// triggers nothing.
///
/// ```ignore
/// bsn! { @NeonPager { pages: 3 } on(show_page) }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonPagerProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonPager {
    pub page: usize,
    pub pages: usize,
}

/// Props of a [`NeonPager`]; it has none of its own.
#[derive(Default)]
pub struct NeonPagerProps {}

impl NeonPager {
    fn scene(_: NeonPagerProps) -> impl Scene {
        bsn! {
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: theme::SP_SM,
            }
            Children [
                @NeonTextButton { @label: "‹", @skin: skin::KEY }
                PagerStep::Previous
                on(step_pager)
                Node { width: px(36), height: px(32) }
                --
                @theme::text("", theme::FONT_SM, Tint::TEXT_MUTED)
                PagerLabel
                Node { min_width: px(56), justify_content: JustifyContent::Center }
                --
                @NeonTextButton { @label: "›", @skin: skin::KEY }
                PagerStep::Next
                on(step_pager)
                Node { width: px(36), height: px(32) }
            ]
        }
    }

    /// The label, as "page / pages" counted from 1.
    pub fn label(&self) -> String {
        format!("{} / {}", self.page + 1, self.pages.max(1))
    }
}

/// Which way a [`NeonPager`]'s button turns the page.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub enum PagerStep {
    #[default]
    Previous,
    Next,
}

/// The "page / pages" text of a [`NeonPager`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct PagerLabel;

/// Triggered on a [`NeonPager`] when its buttons turn it to a new page.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct PageChanged {
    pub entity: Entity,
    pub page: usize,
}

fn step_pager(
    activate: On<Activate>,
    steps: Query<&PagerStep>,
    parents: Query<&ChildOf>,
    mut pagers: Query<&mut NeonPager>,
    mut commands: Commands,
) {
    let Ok(step) = steps.get(activate.entity) else {
        return;
    };
    let Some(entity) = parents
        .iter_ancestors(activate.entity)
        .find(|&entity| pagers.contains(entity))
    else {
        return;
    };
    let Ok(mut pager) = pagers.get_mut(entity) else {
        return;
    };
    let last = pager.pages.saturating_sub(1);
    let page = match step {
        PagerStep::Previous => pager.page.saturating_sub(1),
        PagerStep::Next => (pager.page + 1).min(last),
    };
    if page != pager.page {
        pager.page = page;
        commands.trigger(PageChanged { entity, page });
    }
}

/// Writes each new or changed pager's label.
pub(super) fn label_pagers(
    pagers: Query<(Entity, &NeonPager), Changed<NeonPager>>,
    children: Query<&Children>,
    mut labels: Query<&mut Text, With<PagerLabel>>,
) {
    for (entity, pager) in &pagers {
        for part in children.iter_descendants(entity) {
            if let Ok(mut text) = labels.get_mut(part) {
                text.0 = pager.label();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pager_label_counts_from_one() {
        assert_eq!(NeonPager { page: 0, pages: 3 }.label(), "1 / 3");
        assert_eq!(NeonPager { page: 2, pages: 3 }.label(), "3 / 3");
        assert_eq!(NeonPager { page: 0, pages: 0 }.label(), "1 / 1");
    }
}
