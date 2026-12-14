//! [`NeonTable`]: faint column titles over striped rows of any cells.

use bevy::prelude::*;

use crate::theme::{self, Tint, tinted};
use headless_ui::children::ReplaceChildrenExt;

/// A column of a [`NeonTable`]: its title and its share of the row.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Clone, Default)]
pub struct Column {
    pub title: String,
    /// The column's width, in percent of the table's.
    pub width: f32,
}

impl Column {
    pub fn new(title: impl Into<String>, width: f32) -> Self {
        Self {
            title: title.into(),
            width,
        }
    }
}

/// The cells of one row of a [`NeonTable`], one per column.
pub type Row = Vec<Box<dyn SceneList>>;

/// A table: a header of faint column titles over striped rows, and a
/// faint row when there are none. Its rows are its children, so the game
/// fills it and refills it with [`NeonTable::rows`] or [`NeonTable::show`]:
///
/// ```ignore
/// let table = NeonTable::new([Column::new("N", 20.0), Column::new("SCORE", 80.0)])
///     .empty("no games");
/// let rows = table.rows(vec![vec![NeonTable::cell("3", Tint::TEXT), NeonTable::cell("80%", Tint::TEXT)]]);
/// commands.spawn_scene(bsn! { {table} Children [ {rows} ] });
/// ```
///
/// A cell is any scene list, so a column can hold more than text.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(Node)]
pub struct NeonTable {
    pub columns: Vec<Column>,
    /// Written in the last column of the faint row shown when the table
    /// has no rows; the other columns show a dash.
    pub empty: String,
    /// Short tables are padded with blank rows up to this many, so a paged
    /// table keeps its height on its last page.
    pub min_rows: usize,
}

impl NeonTable {
    pub fn new(columns: impl IntoIterator<Item = Column>) -> Self {
        Self {
            columns: columns.into_iter().collect(),
            empty: String::new(),
            min_rows: 0,
        }
    }

    pub fn empty(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    /// Pads the table with blank rows up to `rows`, usually a page's worth.
    pub fn min_rows(mut self, rows: usize) -> Self {
        self.min_rows = rows;
        self
    }

    /// A cell of text in the table's size.
    pub fn cell(text: impl Into<String>, color: impl Into<Tint>) -> Box<dyn SceneList> {
        let (text, color) = (text.into(), color.into());
        Box::new(bsn_list! { @theme::text(text, theme::FONT_SM, color) })
    }

    /// The table's children: the header, then `rows` striped, or the faint
    /// row if there are none, then blank rows up to [`Self::min_rows`].
    pub fn rows(&self, rows: Vec<Row>) -> Vec<Box<dyn Scene>> {
        let header = self
            .columns
            .iter()
            .map(|column| Self::cell(column.title.clone(), Tint::TEXT_FAINT))
            .collect();
        let mut scenes = vec![self.row(header, Tint::NONE)];
        if rows.is_empty() {
            let last = self.columns.len().saturating_sub(1);
            let empty = (0..self.columns.len())
                .map(|i| {
                    let text = if i == last {
                        self.empty.as_str()
                    } else {
                        "—"
                    };
                    Self::cell(text, Tint::TEXT_FAINT)
                })
                .collect();
            scenes.push(self.row(empty, Tint::NONE));
        }
        for (i, cells) in rows.into_iter().enumerate() {
            let stripe = if i % 2 == 0 {
                Tint::EDGE_FAINT.with_alpha(0.08)
            } else {
                Tint::NONE
            };
            scenes.push(self.row(cells, stripe));
        }
        // The header doesn't count; a blank row is as tall as a row of text.
        while scenes.len() < self.min_rows + 1 {
            let blank = self
                .columns
                .iter()
                .map(|_| Self::cell("\u{a0}", Tint::NONE))
                .collect();
            scenes.push(self.row(blank, Tint::NONE));
        }
        scenes
    }

    /// Replaces the rows of the table on `entity` in one go: the old rows
    /// go and the new ones arrive in the same frame, so the table never
    /// shows empty or collapses in between. The kit's fonts must be loaded.
    pub fn show(&self, commands: &mut Commands, entity: Entity, rows: Vec<Row>) {
        commands.replace_children(entity, self.rows(rows));
    }

    fn row(&self, cells: Row, background: Tint) -> Box<dyn Scene> {
        let cells: Vec<_> = cells
            .into_iter()
            .zip(self.columns.iter().map(|column| column.width))
            .map(|(content, width)| {
                bsn! {
                    Node {
                        flex_basis: percent(width),
                        padding: UiRect::axes(px(4), px(5)),
                        justify_content: JustifyContent::Center,
                    }
                    Children [ {content} ]
                }
            })
            .collect();
        let background = tinted(background, BackgroundColor);
        Box::new(bsn! {
            Node { align_items: AlignItems::Center }
            @{background}
            TableRow
            Children [ {cells} ]
        })
    }
}

/// A row of a [`NeonTable`], the header included.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct TableRow;

/// Stacks a table's rows, whatever `Node` the table was given.
pub(super) fn stack_table_rows(insert: On<Insert<NeonTable>>, mut nodes: Query<&mut Node>) {
    if let Ok(mut node) = nodes.get_mut(insert.entity) {
        node.flex_direction = FlexDirection::Column;
    }
}
