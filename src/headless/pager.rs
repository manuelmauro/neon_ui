//! [`Pager`]: a page among a number of pages, turned by buttons.

use bevy::{prelude::*, ui_widgets::Activate};

/// A page among `pages`, for a list too long for one screen, turned by the
/// [`PagerStep`] buttons among its descendants. Pages count from 0.
///
/// The steps move `page` within `0..pages` and trigger a [`PageChanged`]
/// on the pager; an observer shows that page. Setting `page` from code
/// triggers nothing.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Pager {
    pub page: usize,
    pub pages: usize,
}

impl Pager {
    /// The page one step `step`'s way, kept within `0..pages`.
    pub fn turned(&self, step: PagerStep) -> usize {
        match step {
            PagerStep::Previous => self.page.saturating_sub(1),
            PagerStep::Next => self
                .page
                .saturating_add(1)
                .min(self.pages.saturating_sub(1)),
        }
    }
}

/// Which way a [`Pager`]'s step turns the page.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub enum PagerStep {
    #[default]
    Previous,
    Next,
}

/// Triggered on a [`Pager`] when its steps turn it to a new page.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct PageChanged {
    pub entity: Entity,
    pub page: usize,
}

pub(super) fn turn_pager(
    activate: On<Activate>,
    steps: Query<&PagerStep>,
    parents: Query<&ChildOf>,
    mut pagers: Query<&mut Pager>,
    mut commands: Commands,
) {
    let Ok(&step) = steps.get(activate.entity) else {
        return;
    };
    let Some(entity) = parents
        .iter_ancestors(activate.entity)
        .find(|&ancestor| pagers.contains(ancestor))
    else {
        return;
    };
    let Ok(mut pager) = pagers.get_mut(entity) else {
        return;
    };
    let page = pager.turned(step);
    if page != pager.page {
        pager.page = page;
        commands.trigger(PageChanged { entity, page });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_turns_within_the_pages() {
        let pager = Pager { page: 0, pages: 2 };
        assert_eq!(pager.turned(PagerStep::Previous), 0);
        assert_eq!(pager.turned(PagerStep::Next), 1);
        let last = Pager { page: 1, pages: 2 };
        assert_eq!(last.turned(PagerStep::Next), 1);
        assert_eq!(Pager::default().turned(PagerStep::Next), 0);
    }
}
