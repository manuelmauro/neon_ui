//! Widgets that show values without taking input: bars, meters, stat
//! tiles, step dots and tables.

use bevy::prelude::*;

use crate::{
    anim::FadeSystems,
    children::ReplaceChildrenExt,
    theme::{self, Palette, Tint, tinted},
};

/// A bar filled to a value: a track, and a fill with a glow. The value
/// and colours live on the component, so change them and the bar follows
/// (a timer turning red near the end, say). Patch in a `Node` to size it;
/// the fill is as thick as the bar.
///
/// ```ignore
/// bsn! { @NeonBar { value: 0.4 } Node { width: percent(100), height: px(4) } }
/// ```
#[derive(SceneComponent, Clone, Debug, PartialEq, Reflect)]
#[scene(NeonBarProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonBar {
    /// How full the bar is, from 0 to 1.
    pub value: f32,
    /// The fill's colour.
    pub color: Tint,
    /// The fill's glow.
    pub glow: Tint,
}

impl Default for NeonBar {
    fn default() -> Self {
        Self {
            value: 0.0,
            color: Tint::POINTER,
            glow: Tint::GLOW_POINTER,
        }
    }
}

/// Props of a [`NeonBar`].
pub struct NeonBarProps {
    /// How far the glow spills around the fill.
    pub glow_radius: Val,
}

impl Default for NeonBarProps {
    fn default() -> Self {
        Self {
            glow_radius: px(10),
        }
    }
}

impl NeonBar {
    fn scene(props: NeonBarProps) -> impl Scene {
        let track = tinted(Tint::TRACK, BackgroundColor);
        // The bar's colours come with its first update.
        bsn! {
            Node { width: percent(100), height: px(8) }
            @{track}
            Children [
                Node { width: percent(0), height: percent(100) }
                BackgroundColor(Color::NONE)
                BoxShadow::new(Color::NONE, px(0), px(0), px(0), {props.glow_radius})
                BarFill
            ]
        }
    }
}

/// The filled part of a [`NeonBar`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct BarFill;

/// A labelled meter: the label, a [`NeonBar`] filled to the value, and the
/// value as a percentage. Without a value it shows a dash and fades its
/// text, for "no data yet".
///
/// The value lives on the component: change `value` and the meter follows.
///
/// ```ignore
/// bsn! { @NeonMeter { @label: "POSITION", value: { Some(0.8) } } }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonMeterProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonMeter {
    /// How full the meter is, from 0 to 1; `None` for no value.
    pub value: Option<f32>,
}

/// Props of a [`NeonMeter`].
pub struct NeonMeterProps {
    pub label: String,
    /// The width the label takes, so the tracks of stacked meters line up.
    pub label_width: Val,
    /// The fill's colour.
    pub color: Tint,
    /// The fill's glow.
    pub glow: Tint,
}

impl Default for NeonMeterProps {
    fn default() -> Self {
        Self {
            label: String::new(),
            label_width: px(90),
            color: Tint::POINTER,
            glow: Tint::GLOW_POINTER,
        }
    }
}

impl NeonMeter {
    fn scene(props: NeonMeterProps) -> impl Scene {
        bsn! {
            Node { align_items: AlignItems::Center, column_gap: px(12) }
            Children [
                @theme::display(props.label, theme::FONT_XS, Tint::TEXT)
                MeterText
                Node { width: {props.label_width} }
                --
                @NeonBar { color: {props.color}, glow: {props.glow} }
                Node { flex_grow: 1., height: px(8) }
                --
                @theme::text("", theme::FONT_SM, Tint::TEXT)
                MeterText
                MeterReadout
                Node { width: px(48), justify_content: JustifyContent::End }
            ]
        }
    }

    /// The value as the meter writes it: a whole percentage, or a dash.
    pub fn readout(&self) -> String {
        match self.value {
            Some(value) => format!("{:.0}%", value.clamp(0.0, 1.0) * 100.0),
            None => "—".into(),
        }
    }
}

/// The text of a [`NeonMeter`] that fades without a value.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct MeterText;

/// The value written beside a [`NeonMeter`]'s track.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct MeterReadout;

/// A large value with a small caption: "3-BACK" over "BEST LEVEL", or, with
/// `caption_above`, "ROUND" over "4/24". Centred; patch in a `Node` with
/// other `align_items` to line it up on a side.
///
/// The value lives on the component: change `value` and the text follows.
///
/// ```ignore
/// bsn! { @NeonStat { value: {"3-BACK".to_string()}, @caption: "BEST LEVEL" } }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonStatProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonStat {
    pub value: String,
}

/// Props of a [`NeonStat`].
pub struct NeonStatProps {
    pub caption: String,
    /// The caption over the value instead of under it.
    pub caption_above: bool,
    /// The value's size.
    pub size: FontSize,
    /// The value's colour.
    pub color: Tint,
}

impl Default for NeonStatProps {
    fn default() -> Self {
        Self {
            caption: String::new(),
            caption_above: false,
            size: theme::FONT_XL,
            color: Tint::TEXT,
        }
    }
}

impl NeonStat {
    fn scene(props: NeonStatProps) -> impl Scene {
        let direction = if props.caption_above {
            FlexDirection::ColumnReverse
        } else {
            FlexDirection::Column
        };
        bsn! {
            Node {
                flex_direction: direction,
                align_items: AlignItems::Center,
                row_gap: px(4),
            }
            Children [
                @theme::display("", props.size, props.color)
                StatValue
                --
                @theme::caption(props.caption)
            ]
        }
    }
}

/// The value text of a [`NeonStat`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct StatValue;

/// A row of dots, one per step, the current one long and lit: where a
/// player is in a short sequence, such as the pages of a tutorial.
///
/// The current step lives on the component: change `current` and the dots
/// follow.
///
/// ```ignore
/// bsn! { @NeonDots { @count: 5, current: 0 } }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonDotsProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonDots {
    /// The lit dot, counted from 0.
    pub current: usize,
}

/// Props of a [`NeonDots`].
#[derive(Default)]
pub struct NeonDotsProps {
    /// How many dots there are.
    pub count: usize,
}

impl NeonDots {
    fn scene(props: NeonDotsProps) -> impl Scene {
        let dots: Vec<_> = (0..props.count)
            .map(|index| {
                let color = tinted(Tint::EDGE, BackgroundColor);
                bsn! {
                    Dot { index: {index} }
                    Node { width: px(8), height: px(8) }
                    @{color}
                }
            })
            .collect();
        bsn! {
            Node { justify_content: JustifyContent::Center, column_gap: px(6) }
            Children [ {dots} ]
        }
    }
}

/// One dot of a [`NeonDots`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Dot {
    pub index: usize,
}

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
fn stack_table_rows(insert: On<Insert<NeonTable>>, mut nodes: Query<&mut Node>) {
    if let Ok(mut node) = nodes.get_mut(insert.entity) {
        node.flex_direction = FlexDirection::Column;
    }
}

pub(crate) struct DisplayPlugin;

impl Plugin for DisplayPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonBar>()
            .register_type::<BarFill>()
            .register_type::<NeonMeter>()
            .register_type::<MeterText>()
            .register_type::<MeterReadout>()
            .register_type::<NeonStat>()
            .register_type::<StatValue>()
            .register_type::<NeonDots>()
            .register_type::<Dot>()
            .register_type::<NeonTable>()
            .register_type::<TableRow>()
            .add_observer(stack_table_rows)
            .add_systems(
                Update,
                (
                    // Meters set their bars' values, which bars then draw.
                    (update_meters, update_bars).chain(),
                    update_stats,
                    update_dots,
                )
                    // A fading bar fades whatever colour it is given.
                    .before(FadeSystems),
            );
    }
}

type BarFills<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Node,
        &'static mut BackgroundColor,
        &'static mut BoxShadow,
    ),
    With<BarFill>,
>;

/// Fills each new or changed bar to its value, in its colours.
fn update_bars(
    bars: Query<(Entity, Ref<NeonBar>)>,
    children: Query<&Children>,
    mut fills: BarFills,
    palette: Res<Palette>,
) {
    for (entity, bar) in &bars {
        if !bar.is_changed() && !palette.is_changed() {
            continue;
        }
        for part in children.iter_descendants(entity) {
            if let Ok((mut node, mut color, mut shadow)) = fills.get_mut(part) {
                node.width = percent(bar.value.clamp(0.0, 1.0) * 100.0);
                color.0 = bar.color.resolve(&palette);
                if let Some(style) = shadow.0.first_mut() {
                    style.color = bar.glow.resolve(&palette);
                }
            }
        }
    }
}

type MeterTexts<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut TextColor,
        Option<&'static mut Text>,
        Has<MeterReadout>,
    ),
    With<MeterText>,
>;

/// Fills each new or changed meter's bar to its value and writes the
/// readout.
fn update_meters(
    meters: Query<(Entity, &NeonMeter), Changed<NeonMeter>>,
    children: Query<&Children>,
    mut bars: Query<&mut NeonBar>,
    mut texts: MeterTexts,
    palette: Res<Palette>,
) {
    for (entity, meter) in &meters {
        let color = if meter.value.is_some() {
            palette.text
        } else {
            palette.text_faint
        };
        for part in children.iter_descendants(entity) {
            if let Ok(mut bar) = bars.get_mut(part) {
                bar.value = meter.value.unwrap_or(0.0);
            }
            if let Ok((mut text_color, text, is_readout)) = texts.get_mut(part) {
                text_color.0 = color;
                if is_readout && let Some(mut text) = text {
                    text.0 = meter.readout();
                }
            }
        }
    }
}

/// Writes each new or changed stat's value.
fn update_stats(
    stats: Query<(Entity, &NeonStat), Changed<NeonStat>>,
    children: Query<&Children>,
    mut values: Query<&mut Text, With<StatValue>>,
) {
    for (entity, stat) in &stats {
        for part in children.iter_descendants(entity) {
            if let Ok(mut text) = values.get_mut(part) {
                text.0.clone_from(&stat.value);
            }
        }
    }
}

/// Lights the current dot of each new or changed row of dots.
fn update_dots(
    rows: Query<(Entity, &NeonDots), Changed<NeonDots>>,
    children: Query<&Children>,
    mut dots: Query<(&Dot, &mut Node, &mut BackgroundColor)>,
    palette: Res<Palette>,
) {
    for (entity, row) in &rows {
        for part in children.iter_descendants(entity) {
            if let Ok((dot, mut node, mut color)) = dots.get_mut(part) {
                let current = dot.index == row.current;
                node.width = px(if current { 22.0 } else { 8.0 });
                color.0 = if current {
                    palette.pointer
                } else {
                    palette.edge
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readout_is_a_whole_percentage_or_a_dash() {
        let meter = |value| NeonMeter { value };
        assert_eq!(meter(Some(0.8)).readout(), "80%");
        assert_eq!(meter(Some(0.57)).readout(), "57%");
        assert_eq!(meter(Some(1.4)).readout(), "100%");
        assert_eq!(meter(None).readout(), "—");
    }
}
