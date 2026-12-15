use blitz_traits::node_id::NodeId;
use std::{ops::Range, sync::Arc};
use style::logical_geometry::WritingMode;
use style::properties::ComputedValues;
use stylo_taffy::CopyStyleGetters;

use atomic_refcell::AtomicRefCell;
use markup5ever::local_name;
use style::properties::style_structs::Border;
use style::servo_arc::Arc as ServoArc;
use style::typed_om::NumericBaseType;
use style::values::computed::calc::CalcPercentageLeaf;
use style::values::computed::length_percentage::{
    CalcLengthPercentage, CalcNode, ComputedLeaf, Unpacked as UnpackedLengthPercentage,
};
use style::values::computed::{Length, LengthPercentage};
use style::values::generics::Optional;
use style::values::specified::box_::{DisplayInside, DisplayOutside};
use style::{
    Atom, computed_values::border_collapse::T as BorderCollapse,
    computed_values::table_layout::T as TableLayout, values::computed::BorderStyle,
};
use style_traits::values::specified::AllowedNumericType;
use taffy::{
    CalcHandle, DetailedGridInfo, LayoutPartialTree as _, ResolveOrZero, TrackSizingFunction,
    style_helpers,
};

use crate::BaseDocument;
use crate::layout::LayoutPassState;

use super::damage::{CONSTRUCT_BOX, CONSTRUCT_DESCENDENT, CONSTRUCT_FC};
use super::resolve_calc_value;

pub struct TableTreeWrapper<'a, 'doc> {
    pub(crate) doc: &'a mut LayoutPassState<'doc>,
    pub(crate) ctx: Arc<TableContext>,
    /// The container style with the column widths of this layout pass (see `compute_table_layout`).
    pub(crate) container: Option<taffy::Style<Atom>>,
    /// The cells (indexes into `TableContext::cells`) of this grid: all of them, or one chunk's.
    pub(crate) cells: Range<usize>,
    /// Where the grid starts within the table (the chunks above it); added to the cells' locations.
    pub(crate) y_offset: f32,
}

// Deliberately not `Clone`: `style` may hold raw pointers into `calc_values`.
#[derive(Debug)]
pub struct TableContext {
    pub style: taffy::Style<Atom>,
    pub cells: Vec<TableCell>,
    /// Absolutely positioned descendants of the table's row groups and rows (and of the
    /// table itself). They take no part in the table grid.
    pub oof_children: Vec<(NodeId, taffy::Position)>,
    pub rows: Vec<TableRow>,
    pub columns: Vec<TableColumn>,
    pub computed_grid_info: AtomicRefCell<Option<DetailedGridInfo<Atom>>>,
    /// htmlpdf patch: a table with more rows than Taffy's grid has tracks is laid out in several
    /// grids stacked one under the other (see `TableChunk`). Empty for every other table.
    pub(crate) chunks: Vec<TableChunk>,
    pub border_style: Option<ServoArc<Border>>,
    pub border_collapse: BorderCollapse,
    /// What the cells ask of each column (htmlpdf patch).
    pub(crate) col_specs: Vec<ColumnSpec>,
    /// `table-layout: fixed` with a definite width.
    pub(crate) fixed_layout: bool,
    /// Backing storage for `calc()` track sizes synthesised by the table layout code.
    /// Taffy stores calc values as raw pointers, so these must outlive the `style`.
    #[allow(dead_code)]
    calc_values: Vec<LengthPercentage>,
}

// #[derive(Debug, Clone, Eq, PartialEq)]
// pub enum TableItemKind {
//     Row,
//     Cell,
// }

#[derive(Debug, Clone)]
pub struct TableCell {
    // kind: TableItemKind,
    pub node_id: NodeId,
    /// Index (into `TableContext::rows`) of the row the cell originates in
    pub row: u32,
    /// Number of rows the cell spans (already clamped to its row group)
    pub row_span: u16,
    /// Index of the column the cell originates in
    pub column: u16,
    /// Number of columns the cell spans
    pub span: u16,
    style: taffy::Style<Atom>,
}

/// Taffy limits a grid to `MAX_GRID_TRACKS` (10,000) tracks per axis and clamps every item placed
/// beyond them into the last track (CSS Grid 1 "overlarge grids"). A table row is a grid track, so
/// from the 10,001st row on, all the rows piled up in one. Chrome has no such limit.
const TAFFY_MAX_GRID_TRACKS: usize = 10_000;
/// htmlpdf patch: the most rows of one chunk of an overlarge table (well under the track limit).
const TABLE_CHUNK_ROWS: usize = 8_000;

/// htmlpdf patch: a run of consecutive rows of an overlarge table, laid out as a grid of its own
/// with the table's column widths. The chunks are stacked, so the table is the same as a single grid
/// without the track limit. A chunk never cuts through a `rowspan`.
#[derive(Debug, Clone)]
pub(crate) struct TableChunk {
    /// Rows (indexes into `TableContext::rows`)
    pub rows: Range<usize>,
    /// Cells originating in those rows (indexes into `TableContext::cells`)
    pub cells: Range<usize>,
}

/// Split the rows of a table with more rows than `TAFFY_MAX_GRID_TRACKS` into chunks, and rewrite the
/// row of every cell to be relative to its chunk. Returns no chunks for a table that fits one grid.
fn plan_table_chunks(num_rows: usize, cells: &mut [TableCell]) -> Vec<TableChunk> {
    if num_rows <= TAFFY_MAX_GRID_TRACKS {
        return Vec::new();
    }
    // `blocked[r]`: a cell starts above row `r` and ends below it, so a cut before row `r` would cut it.
    let mut spanned = vec![0i32; num_rows + 2];
    for cell in cells.iter().filter(|c| c.row_span > 1) {
        let first = cell.row as usize + 1;
        let last = (cell.row as usize + cell.row_span as usize - 1).min(num_rows - 1);
        if first <= last {
            spanned[first] += 1;
            spanned[last + 1] -= 1;
        }
    }
    let mut blocked = vec![false; num_rows + 1];
    let mut open = 0;
    for (r, b) in blocked.iter_mut().enumerate().take(num_rows) {
        open += spanned[r];
        *b = open > 0;
    }

    let mut chunks = Vec::new();
    let mut start = 0;
    while start < num_rows {
        let mut end = num_rows;
        if num_rows - start > TABLE_CHUNK_ROWS {
            // The last row boundary that cuts no `rowspan`. When the rows are all spanned, the
            // chunk is cut anyway (what the limit did before, for that pathological table).
            end = (start + 1..=start + TABLE_CHUNK_ROWS)
                .rev()
                .find(|&r| !blocked[r])
                .unwrap_or(start + TABLE_CHUNK_ROWS);
        }
        // Cells are in row order.
        let cell_start = cells.partition_point(|c| (c.row as usize) < start);
        let cell_end = cells.partition_point(|c| (c.row as usize) < end);
        for cell in &mut cells[cell_start..cell_end] {
            let row_in_chunk = (cell.row as usize - start + 1) as i16;
            cell.style.grid_row.start = style_helpers::line(row_in_chunk);
            // A forced cut can leave a `rowspan` reaching beyond the chunk.
            let room = end - cell.row as usize;
            if cell.row_span as usize > room {
                cell.style.grid_row.end = style_helpers::span(room as u16);
            }
        }
        chunks.push(TableChunk { rows: start..end, cells: cell_start..cell_end });
        start = end;
    }
    chunks
}

/// Tracks the current column position while walking the table's cells, so that
/// cells are assigned the same columns Taffy's dense auto-placement will give them
/// (skipping columns still occupied by rowspan cells from earlier rows).
#[derive(Debug, Default)]
struct ColumnCursor {
    /// The column the next cell in the current row will be placed in
    col: u16,
    /// The total number of columns seen so far
    num_columns: u16,
    /// For each column, the number of further rows it is occupied by a rowspan cell
    rowspans: Vec<u16>,
    /// htmlpdf patch: the (1-based) last row of the row group being walked. A `rowspan` never
    /// leaves its row group (HTML table model), and `rowspan="0"` runs to it.
    group_end: Option<u32>,
    /// htmlpdf patch: what the single-column cells ask of each column.
    specs: Vec<ColumnSpec>,
    /// Only the first row decides the columns (`table-layout: fixed`).
    first_row_only: bool,
}

impl ColumnCursor {
    fn start_row(&mut self) {
        self.col = 0;
        for remaining in self.rowspans.iter_mut() {
            *remaining = remaining.saturating_sub(1);
        }
    }

    /// Advance past occupied columns, returning the column of the next cell
    fn next_free(&mut self) -> u16 {
        while self.rowspans.get(self.col as usize).is_some_and(|r| *r > 0) {
            self.col += 1;
        }
        self.col
    }

    fn place(&mut self, colspan: u16, rowspan: u16) {
        let end = self.col + colspan;
        if self.rowspans.len() < end as usize {
            self.rowspans.resize(end as usize, 0);
        }
        for remaining in &mut self.rowspans[self.col as usize..end as usize] {
            *remaining = rowspan - 1;
        }
        self.col = end;
        self.num_columns = self.num_columns.max(end);
    }
}

#[derive(Debug, Clone)]
pub struct TableColumn {
    pub node_id: NodeId,
    /// The column group (if any) that contains the column
    pub group: Option<NodeId>,
}

#[derive(Debug, Clone)]
pub struct TableRow {
    // kind: TableItemKind,
    pub node_id: NodeId,
    /// The row group (if any) that contains the row
    pub group: Option<NodeId>,
    /// The row's specified `height`, if it is a length
    pub height: Option<f32>,
    /// Whether the row or any cell originating in it (and spanning only this row) has a
    /// specified length `height`. Such rows do not receive excess table height when there
    /// are unconstrained rows to receive it instead.
    pub is_constrained: bool,
}

/// The used width of one border side: border widths are not adjusted for
/// border-style in computed styles, so a border with `none`/`hidden` style
/// must be treated as zero-width.
/// The writing mode the table's grid runs in (the table's own)
#[cfg_attr(not(feature = "writing-mode"), allow(unused_variables))]
fn table_wm(doc: &BaseDocument, table_root_node_id: NodeId) -> WritingMode {
    #[cfg(feature = "writing-mode")]
    {
        if doc.try_root_element().map(|root| root.id) == Some(table_root_node_id) {
            doc.root_layout_wm(table_root_node_id)
        } else {
            doc.nodes[table_root_node_id].writing_mode()
        }
    }
    #[cfg(not(feature = "writing-mode"))]
    {
        WritingMode::empty()
    }
}

/// Convert a table part's style into the table's writing mode
fn table_taffy_style(style: &ComputedValues, table_wm: WritingMode) -> taffy::Style<Atom> {
    stylo_taffy::to_taffy_style_in(style, table_wm)
}

fn side_width(width: app_units::Au, style: BorderStyle) -> f32 {
    if style.none_or_hidden() {
        0.0
    } else {
        width.to_f32_px()
    }
}

/// Build a `calc(<percent> + <length>)` track sizing function. The calc value is
/// boxed and stored in `calc_values` so that the raw pointer Taffy holds stays valid.
fn percent_plus_length(
    calc_values: &mut Vec<LengthPercentage>,
    percent: f32,
    length: f32,
) -> TrackSizingFunction {
    let node = CalcNode::Sum(
        vec![
            CalcNode::Leaf(ComputedLeaf::Percentage(CalcPercentageLeaf::new(
                percent,
                Optional::Some(NumericBaseType::Length),
            ))),
            CalcNode::Leaf(ComputedLeaf::Length(Length::new(length))),
        ]
        .into(),
    );
    let value = LengthPercentage::new_calc(node, AllowedNumericType::NonNegative);
    let dim = match value.unpack() {
        UnpackedLengthPercentage::Calc(calc) => {
            let ptr = calc as *const CalcLengthPercentage as *const ();
            // SAFETY: the pointer targets the heap allocation owned by `value`, which
            // is kept alive by `calc_values` for as long as the TableContext exists.
            unsafe {
                taffy::Dimension::from_raw(taffy::CompactLength::calc(CalcHandle::from_ptr(ptr)))
            }
        }
        UnpackedLengthPercentage::Length(len) => style_helpers::length(len.px()),
        UnpackedLengthPercentage::Percentage(p) => style_helpers::percent(p.0),
    };
    calc_values.push(value);
    dim.into()
}

pub(crate) fn build_table_context(
    doc: &mut BaseDocument,
    table_root_node_id: NodeId,
) -> (TableContext, Vec<NodeId>) {
    let mut cells: Vec<TableCell> = Vec::new();
    let mut oof_children: Vec<(NodeId, taffy::Position)> = Vec::new();
    let mut rows: Vec<TableRow> = Vec::new();
    let mut row = 0u32;
    let mut cursor = ColumnCursor::default();

    let wm = table_wm(doc, table_root_node_id);
    let root_node = &mut doc.nodes[table_root_node_id];

    let children = std::mem::take(&mut root_node.children);

    let Some(stylo_styles) = root_node.primary_styles() else {
        panic!("Ignoring table because it has no styles");
    };

    let mut style = table_taffy_style(&stylo_styles, wm);
    style.item_is_table = true;
    // Use `dense` row-flow so that each cell scans the row from its
    // leftmost column for the first free track. Without `dense`,
    // `place_definite_secondary_axis_item` keeps a per-item secondary
    // cursor across rows, which means cells in later rows do not
    // backfill columns freed up by rowspan cells from earlier rows.
    style.grid_auto_flow = taffy::GridAutoFlow::RowDense;
    style.grid_auto_columns = Vec::new();
    style.grid_auto_rows = Vec::new();

    // The fixed table layout algorithm only applies when the table has a non-auto width
    let is_fixed = match stylo_styles.clone_table_layout() {
        TableLayout::Fixed => !style.size.width.is_auto(),
        TableLayout::Auto => false,
    };

    let border_collapse = stylo_styles.clone_border_collapse();
    let border_spacing = stylo_styles.clone_border_spacing().0;

    drop(stylo_styles);

    let mut columns: Vec<TableColumn> = Vec::new();
    let mut column_sizes: Vec<taffy::TrackSizingFunction> = Vec::new();
    for child_id in children.iter().copied() {
        collect_columns(doc, child_id, wm, &mut columns, &mut column_sizes);
    }
    // Percentage column widths only take effect in the fixed table layout algorithm
    if !is_fixed {
        for column in column_sizes.iter_mut() {
            if column.max.into_raw().tag() == taffy::CompactLength::PERCENT_TAG {
                *column = style_helpers::auto();
            }
        }
    }
    cursor.first_row_only = is_fixed;
    let mut first_cell_border: Option<ServoArc<Border>> = None;
    // Percentage widths set on first-row cells: (column index, percentage, padding + border)
    let mut percent_columns: Vec<(u16, f32, f32)> = Vec::new();
    let mut calc_values: Vec<LengthPercentage> = Vec::new();
    // Header row groups are laid out before other rows, and footer row groups after
    let row_group_order = |doc: &BaseDocument, child_id: NodeId| -> u8 {
        let display = doc.nodes[child_id]
            .primary_styles()
            .map(|s| s.clone_display());
        match display.map(|d| d.inside()) {
            Some(DisplayInside::TableHeaderGroup) => 0,
            Some(DisplayInside::TableFooterGroup) => 2,
            _ => 1,
        }
    };
    for order in 0..3 {
        for child_id in children.iter().copied() {
            if row_group_order(doc, child_id) != order {
                continue;
            }
            collect_table_cells(
                doc,
                child_id,
                wm,
                is_fixed,
                border_collapse,
                &mut row,
                &mut cursor,
                &mut cells,
                &mut oof_children,
                &mut rows,
                &mut column_sizes,
                &mut first_cell_border,
                &mut percent_columns,
            );
        }
    }
    let remaining_column = if is_fixed {
        style_helpers::minmax(style_helpers::length(0.0), style_helpers::fr(1.0))
    } else {
        style_helpers::auto()
    };
    // Trailing `<col>` columns which contain no cells and have no definite width
    // (i.e. would be zero-width) are dropped, so they don't add border-spacing.
    while column_sizes.len() > cursor.num_columns as usize
        && column_sizes
            .last()
            .is_some_and(|c| c.min.into_raw().tag() == taffy::CompactLength::AUTO_TAG)
    {
        column_sizes.pop();
        columns.pop();
    }
    let num_columns = cursor.num_columns.max(column_sizes.len() as u16);
    column_sizes.resize(num_columns as usize, remaining_column);
    if is_fixed {
        // In the fixed table layout algorithm, percentage column widths resolve against
        // the table's content width minus the horizontal border-spacing between columns,
        // whereas Taffy resolves percentage tracks against the container's inner width
        // (from which only the outer border-spacing has been removed via padding). Fold
        // the inner border-spacing into the percentage using `calc(N% - N * spacing)`.
        let spacing_x = match border_collapse {
            BorderCollapse::Separate => border_spacing.width.px(),
            BorderCollapse::Collapse => 0.0,
        };
        let inner_spacing = spacing_x * num_columns.saturating_sub(1) as f32;
        let mut percent_track = |percent: f32, extra: f32| -> TrackSizingFunction {
            let extra = extra - percent * inner_spacing;
            if extra == 0.0 {
                style_helpers::percent(percent)
            } else {
                percent_plus_length(&mut calc_values, percent, extra)
            }
        };

        for column in column_sizes.iter_mut() {
            if column.max.is_auto() {
                *column = remaining_column;
            } else if column.max.into_raw().tag() == taffy::CompactLength::PERCENT_TAG {
                *column = percent_track(column.max.into_raw().value(), 0.0);
            }
        }

        // Percentage widths on cells apply to the cell's content box, so the
        // cell's horizontal padding and border must be added to the column width.
        for (col_idx, percent, extra) in percent_columns {
            if let Some(column) = column_sizes.get_mut(col_idx as usize) {
                *column = percent_track(percent, extra);
            }
        }
    }

    style.grid_template_columns = column_sizes.into_iter().map(|dim| dim.into()).collect();
    // A row's `height` is a minimum: the row grows to fit the content of its cells.
    // Excess table height is distributed to unconstrained rows (via the stretching of
    // `auto` tracks) if there are any, and to all rows otherwise. So constrained rows
    // use a `max-content` (rather than `auto`) maximum when there are unconstrained rows.
    let has_unconstrained_rows = rows.iter().any(|row| !row.is_constrained);
    style.grid_template_rows = rows
        .iter()
        .map(|row| {
            let min = match row.height {
                Some(height) => style_helpers::length(height),
                None => style_helpers::auto(),
            };
            let max = if row.is_constrained && has_unconstrained_rows {
                style_helpers::max_content()
            } else {
                style_helpers::auto()
            };
            style_helpers::minmax(min, max)
        })
        .collect();

    style.gap = match border_collapse {
        BorderCollapse::Separate => {
            // In the separated borders model, `border-spacing` also applies between
            // the table border and the outermost cells, in addition to between cells.
            let spacing_x = border_spacing.width.px();
            let spacing_y = border_spacing.height.px();
            let padding = style.padding.resolve_or_zero(None, resolve_calc_value);
            style.padding = taffy::Rect {
                left: style_helpers::length(padding.left + spacing_x),
                right: style_helpers::length(padding.right + spacing_x),
                top: style_helpers::length(padding.top + spacing_y),
                bottom: style_helpers::length(padding.bottom + spacing_y),
            };
            taffy::Size {
                width: style_helpers::length(spacing_x),
                height: style_helpers::length(spacing_y),
            }
        }
        // htmlpdf patch: fulgur-blitz's `table_collapse` resolves collapsed borders itself (half of
        // the winning width on each side of a shared edge, written into the cells' own borders), so
        // the table keeps Taffy's box model: no gutters, cells keep their borders.
        BorderCollapse::Collapse => taffy::Size::ZERO.map(style_helpers::length),
    };

    let mut col_specs = std::mem::take(&mut cursor.specs);
    col_specs.resize(num_columns as usize, ColumnSpec::Auto);

    let chunks = plan_table_chunks(rows.len(), &mut cells);

    let layout_children = cells
        .iter()
        .map(|cell| cell.node_id)
        .chain(oof_children.iter().map(|(node_id, _)| *node_id))
        .collect();
    let root_node = &mut doc.nodes[table_root_node_id];
    root_node.children = children;

    (
        TableContext {
            style,
            cells,
            oof_children,
            rows,
            columns,
            computed_grid_info: AtomicRefCell::new(None),
            chunks,
            border_collapse,
            border_style: first_cell_border,
            col_specs,
            fixed_layout: is_fixed,
            calc_values,
        },
        layout_children,
    )
}

/// Collect `<col>` elements (and `display: table-column` elements) along with their
/// widths, which take precedence over cell widths in the fixed table layout algorithm.
/// Columns without a specified width are recorded as `auto`.
fn collect_columns(
    doc: &mut BaseDocument,
    node_id: NodeId,
    wm: WritingMode,
    columns: &mut Vec<TableColumn>,
    column_sizes: &mut Vec<TrackSizingFunction>,
) {
    let node = &doc.nodes[node_id];
    if !node.is_element() {
        return;
    }
    let Some(display) = node.display_style() else {
        return;
    };

    match display.inside() {
        DisplayInside::TableColumnGroup => {
            let first_column = columns.len();
            let children = std::mem::take(&mut doc.nodes[node_id].children);
            for child_id in children.iter().copied() {
                collect_columns(doc, child_id, wm, columns, column_sizes);
            }
            doc.nodes[node_id].children = children;
            for column in &mut columns[first_column..] {
                column.group.get_or_insert(node_id);
            }
        }
        DisplayInside::TableColumn => {
            let style = table_taffy_style(&node.primary_styles().unwrap(), wm);
            let span: u16 = node
                .attr(local_name!("span"))
                .and_then(|val| val.parse::<u16>().ok())
                .map(|v| v.max(1))
                .unwrap_or(1);
            let column: TrackSizingFunction = match style.size.width.tag() {
                taffy::CompactLength::LENGTH_TAG => {
                    // A definite `max-width` clamps the column width; a zero width is treated as auto
                    let mut width = style.size.width.value();
                    if style.max_size.width.into_raw().tag() == taffy::CompactLength::LENGTH_TAG {
                        width = width.min(style.max_size.width.into_raw().value());
                    }
                    if width > 0.0 {
                        style_helpers::length(width)
                    } else {
                        style_helpers::auto()
                    }
                }
                taffy::CompactLength::PERCENT_TAG => {
                    style_helpers::percent(style.size.width.value())
                }
                // Browsers treat calc() widths on columns as auto
                _ => style_helpers::auto(),
            };
            // A definite `min-width` on a column acts as a floor on its width
            let column = match style.min_size.width.into_raw().tag() {
                taffy::CompactLength::LENGTH_TAG if column.max.is_auto() => style_helpers::minmax(
                    style_helpers::length(style.min_size.width.into_raw().value()),
                    style_helpers::auto(),
                ),
                _ => column,
            };
            for _ in 0..span {
                columns.push(TableColumn {
                    node_id,
                    group: None,
                });
                column_sizes.push(column);
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_table_cells(
    doc: &mut BaseDocument,
    node_id: NodeId,
    wm: WritingMode,
    is_fixed: bool,
    border_collapse: BorderCollapse,
    row: &mut u32,
    cursor: &mut ColumnCursor,
    cells: &mut Vec<TableCell>,
    oof_children: &mut Vec<(NodeId, taffy::Position)>,
    rows: &mut Vec<TableRow>,
    columns: &mut Vec<TrackSizingFunction>,
    first_cell_border: &mut Option<ServoArc<Border>>,
    percent_columns: &mut Vec<(u16, f32, f32)>,
) {
    let node = &mut doc.nodes[node_id];

    if !node.is_element() {
        return;
    }

    let Some(display) = node.display_style() else {
        #[cfg(feature = "tracing")]
        tracing::info!("Ignoring table descendent because it has no styles");
        return;
    };

    if display.outside() == DisplayOutside::None {
        node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
        return;
    }

    // Absolutely positioned boxes are out-of-flow: they are laid out by their containing
    // block rather than as part of the table grid.
    let position = node.primary_styles().unwrap().clone_position();
    if position.is_absolutely_positioned() {
        oof_children.push((node_id, stylo_taffy::convert::position(position)));
        return;
    }

    match display.inside() {
        DisplayInside::TableRowGroup
        | DisplayInside::TableHeaderGroup
        | DisplayInside::TableFooterGroup
        | DisplayInside::Contents => {
            let first_row = rows.len();
            let children = std::mem::take(&mut doc.nodes[node_id].children);
            let outer_group_end = cursor.group_end;
            if display.inside() != DisplayInside::Contents {
                let rows_in_group = children
                    .iter()
                    .filter(|&&c| {
                        doc.nodes[c].display_style().is_some_and(|d| {
                            d.inside() == DisplayInside::TableRow && d.outside() != DisplayOutside::None
                        })
                    })
                    .count() as u32;
                cursor.group_end = Some(*row + rows_in_group);
            }
            for child_id in children.iter().copied() {
                doc.nodes[child_id]
                    .remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
                collect_table_cells(
                    doc,
                    child_id,
                    wm,
                    is_fixed,
                    border_collapse,
                    row,
                    cursor,
                    cells,
                    oof_children,
                    rows,
                    columns,
                    first_cell_border,
                    percent_columns,
                );
            }
            doc.nodes[node_id].children = children;
            cursor.group_end = outer_group_end;
            if display.inside() != DisplayInside::Contents {
                for row in &mut rows[first_row..] {
                    row.group.get_or_insert(node_id);
                }
            }
        }
        DisplayInside::TableRow => {
            node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
            *row += 1;
            cursor.start_row();

            let height = node.primary_styles().and_then(|style| {
                let height = stylo_taffy::convert::dimension(style.get_height());
                (height.tag() == taffy::CompactLength::LENGTH_TAG).then(|| height.value())
            });
            rows.push(TableRow {
                node_id,
                group: None,
                height,
                is_constrained: height.is_some(),
            });

            let children = std::mem::take(&mut doc.nodes[node_id].children);
            for child_id in children.iter().copied() {
                collect_table_cells(
                    doc,
                    child_id,
                    wm,
                    is_fixed,
                    border_collapse,
                    row,
                    cursor,
                    cells,
                    oof_children,
                    rows,
                    columns,
                    first_cell_border,
                    percent_columns,
                );
            }
            doc.nodes[node_id].children = children;
        }
        DisplayInside::TableCell => {
            // node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
            let stylo_style = &node.primary_styles().unwrap();
            let colspan: u16 = node
                .attr(local_name!("colspan"))
                .and_then(|val| val.parse().ok())
                .unwrap_or(1);
            let rows_left_in_group = cursor
                .group_end
                .map(|end| end.saturating_sub(*row).saturating_add(1).max(1));
            let rowspan: u16 = match node
                .attr(local_name!("rowspan"))
                .and_then(|val| val.parse::<u16>().ok())
            {
                // `rowspan="0"` runs to the end of the row group.
                Some(0) => rows_left_in_group.map_or(1, |left| left.min(65534) as u16),
                Some(v) => v.clamp(1, 65534),
                None => 1,
            };
            let rowspan = rows_left_in_group.map_or(rowspan, |left| rowspan.min(left.min(65534) as u16));
            let mut style = table_taffy_style(stylo_style, wm);
            let col = cursor.next_free();

            if first_cell_border.is_none() {
                *first_cell_border = Some(stylo_style.clone_border());
            }

            // In the fixed table layout algorithm the widths of columns are not
            // affected by cell contents, so cells must not impose a min-content
            // floor on their tracks.
            if is_fixed {
                style.min_size.width = style_helpers::length(0.0);
            }

            // Column widths from `<col>` elements take precedence over cell widths
            let col_needs_width =
                (col as usize) >= columns.len() || columns[col as usize].max.is_auto();
            if *row == 1 && col_needs_width {
                let column: TrackSizingFunction = match style.size.width.tag() {
                    taffy::CompactLength::LENGTH_TAG => {
                        let len = style.size.width.value();
                        let padding = style.padding.resolve_or_zero(None, resolve_calc_value);
                        let border = style.border.resolve_or_zero(None, resolve_calc_value);
                        match style.box_sizing {
                            taffy::BoxSizing::ContentBox => style_helpers::length(
                                len + padding.left + padding.right + border.left + border.right,
                            ),
                            taffy::BoxSizing::BorderBox => style_helpers::length(len),
                        }
                    }
                    taffy::CompactLength::PERCENT_TAG => {
                        if is_fixed {
                            let extra = match style.box_sizing {
                                taffy::BoxSizing::ContentBox => {
                                    let padding =
                                        style.padding.resolve_or_zero(None, resolve_calc_value);
                                    let border =
                                        style.border.resolve_or_zero(None, resolve_calc_value);
                                    padding.left + padding.right + border.left + border.right
                                }
                                taffy::BoxSizing::BorderBox => 0.0,
                            };
                            // Resolved in `build_table_context` once the column count is known
                            percent_columns.push((col, style.size.width.value(), extra));
                            style_helpers::percent(style.size.width.value())
                        } else {
                            style_helpers::auto()
                        }
                    }
                    taffy::CompactLength::AUTO_TAG => style_helpers::auto(),
                    // Dimension values are always length, percentage, auto or calc(),
                    // so any other tag is a calc() value. Pass it through so that
                    // Taffy resolves it against the table's inner width.
                    _ => style.size.width.into(),
                };
                if (col as usize) < columns.len() {
                    if !column.max.is_auto() {
                        columns[col as usize] = column;
                    }
                } else {
                    columns.resize(col as usize, style_helpers::auto());
                    columns.push(column);
                }
            }

            // The margin properties do not apply to table-internal elements
            style.margin = taffy::Rect::ZERO.map(style_helpers::length);

            // Let Taffy auto-place the column. Combined with
            // `grid_auto_flow: RowDense` set on the table root, each cell
            // scans from the first track in its row for a free position,
            // which makes cells automatically skip columns occupied by
            // rowspan cells from earlier rows.
            style.grid_column = taffy::Line {
                start: style_helpers::auto(),
                end: style_helpers::span(colspan),
            };
            style.grid_row = taffy::Line {
                start: style_helpers::line((*row).min(i16::MAX as u32) as i16),
                end: style_helpers::span(rowspan),
            };
            if rowspan == 1 && style.size.height.tag() == taffy::CompactLength::LENGTH_TAG {
                if let Some(row) = rows.last_mut() {
                    row.is_constrained = true;
                }
            }

            // htmlpdf patch: a cell's `height` is a minimum (CSS 2.1 17.5.3). As a hard height it
            // stopped a `rowspan` cell from stretching over the rows it spans.
            if rowspan > 1 && style.size.height.tag() == taffy::CompactLength::LENGTH_TAG {
                style.min_size.height = style_helpers::length(style.size.height.value());
                style.size.height = style_helpers::auto();
            }

            // What the cell asks of its column. A `colspan` cell does not size a single column. With
            // `table-layout: fixed` only the first row counts.
            if colspan == 1 && (!cursor.first_row_only || *row == 1) {
                let padding = style.padding.resolve_or_zero(None, resolve_calc_value);
                let border = style.border.resolve_or_zero(None, resolve_calc_value);
                let extra = if style.box_sizing == taffy::BoxSizing::ContentBox {
                    padding.left + padding.right + border.left + border.right
                } else {
                    0.0
                };
                let spec = match style.size.width.tag() {
                    taffy::CompactLength::LENGTH_TAG => ColumnSpec::Fixed(style.size.width.value() + extra),
                    taffy::CompactLength::PERCENT_TAG => ColumnSpec::Percent(style.size.width.value()),
                    _ => ColumnSpec::Auto,
                };
                let c = col as usize;
                if cursor.specs.len() <= c {
                    cursor.specs.resize(c + 1, ColumnSpec::Auto);
                }
                cursor.specs[c] = match (cursor.specs[c], spec) {
                    (ColumnSpec::Percent(a), ColumnSpec::Percent(b)) => ColumnSpec::Percent(a.max(b)),
                    (ColumnSpec::Percent(a), _) => ColumnSpec::Percent(a),
                    (_, ColumnSpec::Percent(b)) => ColumnSpec::Percent(b),
                    (ColumnSpec::Fixed(a), ColumnSpec::Fixed(b)) => ColumnSpec::Fixed(a.max(b)),
                    (ColumnSpec::Fixed(a), ColumnSpec::Auto) => ColumnSpec::Fixed(a),
                    (ColumnSpec::Auto, spec) => spec,
                };
            }

            style.size.width = style_helpers::auto();
            // `max-width` has no defined meaning on a table cell and browsers ignore it; as a grid item
            // it would cap the cell at that share of its column (`.notes-column { max-width: 50% }`).
            style.max_size.width = style_helpers::auto();
            cells.push(TableCell {
                node_id,
                row: row.saturating_sub(1),
                row_span: rowspan,
                column: col,
                span: colspan,
                style,
            });

            cursor.place(colspan, rowspan);
        }
        DisplayInside::Flow
        | DisplayInside::FlowRoot
        | DisplayInside::Flex
        | DisplayInside::Grid
        | DisplayInside::GridLanes
        | DisplayInside::Ruby
        | DisplayInside::RubyBase
        | DisplayInside::RubyBaseContainer
        | DisplayInside::RubyText
        | DisplayInside::RubyTextContainer
        | DisplayInside::WebkitBox => {
            node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
            // Probably a table caption: ignore
            // println!(
            //     "Warning: ignoring non-table typed descendent of table ({:?})",
            //     display.inside()
            // );
        }
        DisplayInside::TableColumnGroup | DisplayInside::TableColumn | DisplayInside::Table => {
            node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
            //Ignore
        }
        DisplayInside::None => {
            node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
            // Ignore
        }
    }
}

/// What the author asked of a column: the widest `width` of its single-column cells
/// (htmlpdf patch: table column widths, see rust/patches/README.md).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ColumnSpec {
    Auto,
    /// Border-box width in px.
    Fixed(f32),
    /// Fraction of the table width (0.3 = 30%).
    Percent(f32),
}

/// Content-based and specified width of one column, all border-box px.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ColumnWidths {
    pub min: f32,
    pub max: f32,
    pub spec: ColumnSpec,
}

impl ColumnWidths {
    /// The width the column asks for when it is not squeezed.
    fn target(&self, content_width: f32) -> f32 {
        match self.spec {
            ColumnSpec::Auto => self.max,
            ColumnSpec::Fixed(w) => w.max(self.min),
            ColumnSpec::Percent(p) => (p * content_width).max(self.min),
        }
    }
}

/// The smallest and the largest width of the column area (without spacing, padding and border) of a
/// table whose width is `auto` (CSS 2.1 17.5.2.2 and Chrome): never below the sum of the min-content
/// widths; as wide as the `max` / `width` of the columns need; a percentage column asks for
/// `max / percent` of the whole.
pub(crate) fn auto_table_extremes(cols: &[ColumnWidths]) -> (f32, f32) {
    let min_sum: f32 = cols.iter().map(|c| c.min).sum();
    let pct_sum: f32 = cols
        .iter()
        .map(|c| if let ColumnSpec::Percent(p) = c.spec { p } else { 0.0 })
        .sum();
    let mut max = 0.0f32;
    let mut plain = 0.0f32;
    for c in cols {
        match c.spec {
            ColumnSpec::Percent(p) if p > 0.0 => max = max.max(c.max.max(c.min) / p.min(1.0)),
            ColumnSpec::Percent(_) => {}
            _ => plain += c.target(0.0),
        }
    }
    if pct_sum < 1.0 {
        max = max.max(plain / (1.0 - pct_sum));
    }
    let total: f32 = cols.iter().map(|c| c.target(max)).sum();
    (min_sum, max.max(total).max(min_sum))
}

/// Column widths for a column area `avail` px wide. Every column gets at least its min-content width
/// (so the sum may exceed `avail`: the table then grows). The rest is shared out like this:
/// columns with a percentage or a fixed `width` get what they ask for first (percentages are scaled down
/// when they add up to more than 100%), auto columns then grow towards their max-content width, and
/// what is left over goes to the auto columns in proportion to their max-content width, or, with none,
/// to the percentage columns in proportion to their percentage, or to the fixed ones in proportion to
/// their width.
pub(crate) fn distribute_columns(cols: &[ColumnWidths], avail: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = cols.iter().map(|c| c.min).collect();
    let free = avail - widths.iter().sum::<f32>();
    if free <= 0.0 || cols.is_empty() {
        return widths;
    }
    // Percentages are honoured in column order and never add up to more than 100% (Chrome: 60% + 70%
    // gives 60% + 40%).
    let mut pct_left = 1.0f32;
    let pct: Vec<f32> = cols
        .iter()
        .map(|c| match c.spec {
            ColumnSpec::Percent(p) => {
                let p = p.min(pct_left).max(0.0);
                pct_left -= p;
                p
            }
            _ => 0.0,
        })
        .collect();
    let target = |i: usize, c: &ColumnWidths| match c.spec {
        ColumnSpec::Percent(_) => (pct[i] * avail).max(c.min),
        _ => c.target(avail),
    };
    let specified = |c: &ColumnWidths| !matches!(c.spec, ColumnSpec::Auto);
    let extra: Vec<f32> = cols.iter().enumerate().map(|(i, c)| (target(i, c) - c.min).max(0.0)).collect();
    let sum_where = |want_specified: bool| -> f32 {
        cols.iter()
            .zip(&extra)
            .filter(|(c, _)| specified(c) == want_specified)
            .map(|(_, e)| e)
            .sum()
    };
    let (e_spec, e_auto) = (sum_where(true), sum_where(false));
    let mut left = free;
    // 1. what the author specified.
    let k = if e_spec > 0.0 { (left / e_spec).min(1.0) } else { 0.0 };
    for (i, c) in cols.iter().enumerate() {
        if specified(c) {
            widths[i] += extra[i] * k;
        }
    }
    left -= e_spec * k;
    // 2. auto columns up to their max-content width.
    if left > 0.0 && e_auto > 0.0 {
        let k = (left / e_auto).min(1.0);
        for (i, c) in cols.iter().enumerate() {
            if !specified(c) {
                widths[i] += extra[i] * k;
            }
        }
        left -= e_auto * k;
    }
    // 3. what is left over goes to the auto columns (else the percentage ones, else the fixed ones):
    // auto and fixed columns in proportion to the width they have now, percentage columns in proportion
    // to their percentage (as Chrome does: 30% / 10% / 20% columns share the surplus 3 : 1 : 2).
    if left > 0.0 {
        let rank = |c: &ColumnWidths| match c.spec {
            ColumnSpec::Auto => 0,
            ColumnSpec::Percent(_) => 1,
            ColumnSpec::Fixed(_) => 2,
        };
        let best = cols.iter().map(rank).min().unwrap_or(0);
        let before = widths.clone();
        let weight = |i: usize| if best == 1 { pct[i] } else { before[i] };
        let total: f32 = (0..cols.len()).filter(|&i| rank(&cols[i]) == best).map(weight).sum();
        let members = cols.iter().filter(|c| rank(c) == best).count() as f32;
        for (i, c) in cols.iter().enumerate() {
            if rank(c) == best {
                let share = if total > 0.0 { weight(i) / total } else { 1.0 / members };
                widths[i] += left * share;
            }
        }
    }
    widths
}

/// `table-layout: fixed` (the table has a definite width): the columns come from the first row only,
/// no content is measured; columns without a width share the rest equally.
fn fixed_columns(specs: &[ColumnSpec], avail: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = specs
        .iter()
        .map(|s| match *s {
            ColumnSpec::Fixed(w) => w,
            ColumnSpec::Percent(p) => p * avail,
            ColumnSpec::Auto => 0.0,
        })
        .collect();
    let autos = specs.iter().filter(|s| **s == ColumnSpec::Auto).count();
    if autos > 0 {
        let share = ((avail - widths.iter().sum::<f32>()) / autos as f32).max(0.0);
        for (w, s) in widths.iter_mut().zip(specs) {
            if *s == ColumnSpec::Auto {
                *w = share;
            }
        }
    } else {
        // The columns ask for less than the table: the surplus goes to the fixed (px) columns in
        // proportion to their width, percentages keep their share; with only percentages, to those
        // in proportion (Chrome: 40% + 40% of 800 is 400 + 400; 30% + 100px is 240 + 560).
        let surplus = avail - widths.iter().sum::<f32>();
        if surplus > 0.0 {
            let fixed_total: f32 = widths.iter().zip(specs).filter(|(_, s)| matches!(s, ColumnSpec::Fixed(_))).map(|(w, _)| *w).sum();
            let target = |s: &ColumnSpec| if fixed_total > 0.0 { matches!(s, ColumnSpec::Fixed(_)) } else { true };
            let basis: f32 = widths.iter().zip(specs).filter(|(_, s)| target(s)).map(|(w, _)| *w).sum();
            if basis > 0.0 {
                for (w, s) in widths.iter_mut().zip(specs) {
                    if target(s) {
                        *w += surplus * *w / basis;
                    }
                }
            }
        }
    }
    widths
}

/// Lay a table out: pick the column widths (CSS 2.1 auto / fixed table layout, simplified), then let the
/// grid place the cells in tracks of exactly those widths. Taffy's own track sizing cannot express "at
/// least min-content, at least N%, then share the rest", which is why the tracks are computed here.
pub(crate) fn compute_table_layout(
    doc: &mut LayoutPassState<'_>,
    node_id: taffy::NodeId,
    ctx: Arc<TableContext>,
    mut inputs: taffy::tree::LayoutInput,
) -> taffy::LayoutOutput {
    use taffy::{AvailableSpace, MaybeResolve};

    let n = ctx.col_specs.len();
    let mut container = None;
    if n > 0 {
        let style = &ctx.style;
        // Percentages (`width: 100%`) are relative to the containing block's content width. Taffy's
        // block layout hands a child `parent_size` = the container's border box, but the definite
        // available width is its content box: a `width: 100%` table in a padded `.container` was
        // wider than the container by its padding (30px in the Bootstrap invoices).
        let parent_w = match (inputs.parent_size.width, inputs.available_space.width) {
            (Some(p), AvailableSpace::Definite(a)) if a < p => Some(a),
            (p, _) => p,
        };
        let padding = style.padding.resolve_or_zero(parent_w, resolve_calc_value);
        let border = style.border.resolve_or_zero(parent_w, resolve_calc_value);
        let pb = padding.left + padding.right + border.left + border.right;
        let adj = if style.box_sizing == taffy::BoxSizing::ContentBox { pb } else { 0.0 };
        let gaps = style.gap.width.resolve_or_zero(parent_w, resolve_calc_value) * (n as f32 - 1.0);
        let preferred = (inputs.sizing_mode == taffy::tree::SizingMode::InherentSize)
            .then(|| style.size.width.maybe_resolve(parent_w, resolve_calc_value))
            .flatten()
            .map(|w| w + adj);
        let min_w = style.min_size.width.maybe_resolve(parent_w, resolve_calc_value).map(|w| w + adj);
        let max_w = style.max_size.width.maybe_resolve(parent_w, resolve_calc_value).map(|w| w + adj);
        let clamp = |w: f32| {
            let w = max_w.map_or(w, |m| w.min(m));
            min_w.map_or(w, |m| w.max(m)).max(pb)
        };
        let definite = inputs.known_dimensions.width.or(preferred).map(clamp);

        let widths = if ctx.fixed_layout && definite.is_some() {
            fixed_columns(&ctx.col_specs, (definite.unwrap() - pb - gaps).max(0.0))
        } else {
            // Content-based widths: the widest cell of every column.
            let mut cols: Vec<ColumnWidths> = ctx
                .col_specs
                .iter()
                .map(|&spec| ColumnWidths { min: 0.0, max: 0.0, spec })
                .collect();
            let measure = |doc: &mut LayoutPassState<'_>, cell: NodeId, space: AvailableSpace| {
                doc.compute_child_layout(
                    crate::taffy_node_id(cell),
                    taffy::tree::LayoutInput {
                        run_mode: taffy::RunMode::ComputeSize,
                        sizing_mode: taffy::tree::SizingMode::ContentSize,
                        axis: taffy::RequestedAxis::Horizontal,
                        known_dimensions: taffy::Size::NONE,
                        known_dimensions_are_definite: taffy::Size { width: false, height: false },
                        parent_size: taffy::Size::NONE,
                        available_space: taffy::Size {
                            width: space,
                            height: AvailableSpace::MaxContent,
                        },
                        vertical_margins_are_collapsible: taffy::Line::FALSE,
                    },
                )
                .size
                .width
            };
            let mut spanning = Vec::new();
            for cell in ctx.cells.iter() {
                // A `min-width` on the cell (`min-width: 18rem` on a price column) is a floor of the
                // column; the cell is measured with its content only.
                let cell_min = {
                    let st = &cell.style;
                    let pad = st.padding.resolve_or_zero(parent_w, resolve_calc_value);
                    let bor = st.border.resolve_or_zero(parent_w, resolve_calc_value);
                    let extra = if st.box_sizing == taffy::BoxSizing::ContentBox {
                        pad.left + pad.right + bor.left + bor.right
                    } else {
                        0.0
                    };
                    st.min_size.width.maybe_resolve(parent_w, resolve_calc_value).map(|w| w + extra).unwrap_or(0.0)
                };
                let min = measure(doc, cell.node_id, AvailableSpace::MinContent).max(cell_min);
                let max = measure(doc, cell.node_id, AvailableSpace::MaxContent).max(min);
                if cell.span == 1 {
                    let Some(c) = cols.get_mut(cell.column as usize) else { continue };
                    c.min = c.min.max(min);
                    c.max = c.max.max(max);
                } else {
                    spanning.push((cell.column as usize, cell.span as usize, min, max));
                }
            }
            // A cell that spans columns widens them only when they are too narrow for it together.
            for (col, span, min, max) in spanning {
                let range = col.min(n)..(col + span).min(n);
                if range.is_empty() {
                    continue;
                }
                let have_min: f32 = cols[range.clone()].iter().map(|c| c.min).sum();
                let have_max: f32 = cols[range.clone()].iter().map(|c| c.max).sum();
                let len = range.len() as f32;
                if min > have_min {
                    for c in &mut cols[range.clone()] {
                        c.min += (min - have_min) / len;
                    }
                }
                if max > have_max {
                    for c in &mut cols[range.clone()] {
                        c.max += (max - have_max) / len;
                    }
                }
            }
            for c in &mut cols {
                c.max = c.max.max(c.min);
            }
            let avail = match definite {
                Some(w) => (w - pb - gaps).max(0.0),
                None => {
                    let (lo, hi) = auto_table_extremes(&cols);
                    let w = match inputs.available_space.width {
                        AvailableSpace::MinContent => lo,
                        AvailableSpace::MaxContent => hi,
                        AvailableSpace::Definite(a) => (a - pb - gaps).min(hi).max(lo),
                    };
                    (clamp(w + pb + gaps) - pb - gaps).max(0.0)
                }
            };
            distribute_columns(&cols, avail)
        };

        let total = widths.iter().sum::<f32>() + gaps + pb;
        inputs.known_dimensions.width = Some(definite.map_or(total, |d| d.max(total)));
        inputs.known_dimensions_are_definite.width = true;
        let mut style = ctx.style.clone();
        style.grid_template_columns = widths
            .into_iter()
            .map(|w| TrackSizingFunction::from(style_helpers::length::<f32, taffy::Dimension>(w)).into())
            .collect();
        container = Some(style);
    }
    if ctx.chunks.len() > 1 {
        return compute_chunked_table_layout(doc, node_id, ctx, container, inputs);
    }
    let cells = 0..ctx.cells.len();
    let mut wrapper = TableTreeWrapper { doc, ctx, container, cells, y_offset: 0.0 };
    taffy::compute_grid_layout(&mut wrapper, node_id, inputs)
}

/// htmlpdf patch: lay out a table with more rows than a Taffy grid has tracks. Every chunk of rows is
/// a grid of its own, with the table's column widths; the chunks are stacked and the table's padding,
/// border and the row gap are those of one grid.
fn compute_chunked_table_layout(
    doc: &mut LayoutPassState<'_>,
    node_id: taffy::NodeId,
    ctx: Arc<TableContext>,
    container: Option<taffy::Style<Atom>>,
    inputs: taffy::tree::LayoutInput,
) -> taffy::LayoutOutput {
    let base = container.unwrap_or_else(|| ctx.style.clone());
    let row_gap = base.gap.height.resolve_or_zero(None, resolve_calc_value);
    let last = ctx.chunks.len() - 1;

    let mut y = 0.0f32;
    let mut output: Option<taffy::LayoutOutput> = None;
    let (mut left, mut top, mut right, mut bottom) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (i, chunk) in ctx.chunks.iter().enumerate() {
        let mut style = base.clone();
        style.grid_template_rows = base.grid_template_rows[chunk.rows.clone()].to_vec();
        // The table's own height is applied to the whole table below.
        style.size.height = style_helpers::auto();
        style.min_size.height = style_helpers::auto();
        style.max_size.height = style_helpers::auto();
        let zero = style_helpers::length(0.0);
        if i > 0 {
            style.padding.top = zero;
            style.border.top = zero;
        }
        if i < last {
            style.padding.bottom = zero;
            style.border.bottom = zero;
        }
        let mut chunk_inputs = inputs;
        chunk_inputs.known_dimensions.height = None;
        chunk_inputs.known_dimensions_are_definite.height = false;

        let mut wrapper = TableTreeWrapper {
            doc: &mut *doc,
            ctx: Arc::clone(&ctx),
            container: Some(style),
            cells: chunk.cells.clone(),
            y_offset: y,
        };
        let mut out = taffy::compute_grid_layout(&mut wrapper, node_id, chunk_inputs);

        let o = out.scrollable_overflow_rect.rect();
        left = left.min(o.left);
        top = top.min(o.top);
        right = right.max(o.right);
        bottom = bottom.max(o.bottom + y);
        let height = out.size.height;
        match output.as_mut() {
            None => output = Some(out),
            Some(first) => {
                out.oof_candidates.translate(taffy::Point { x: 0.0, y });
                first.oof_candidates.append(&mut out.oof_candidates);
            }
        }
        y += height + if i < last { row_gap } else { 0.0 };
    }

    let mut output = output.expect("a chunked table has chunks");
    if let Some(area) = output.oof_positioning_area.as_mut() {
        area.size.height += y - output.size.height;
    }
    output.size.height = inputs.known_dimensions.height.unwrap_or(y);
    output.scrollable_overflow_rect = taffy::ScrollableOverflow::new(
        taffy::Rect { left, top, right, bottom: bottom.max(output.size.height) },
        taffy::Point { x: false, y: false },
    );
    output
}

pub struct RangeIter(Range<usize>);

impl Iterator for RangeIter {
    type Item = taffy::NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(taffy::NodeId::from)
    }
}

impl taffy::TraversePartialTree for TableTreeWrapper<'_, '_> {
    type ChildIter<'a>
        = RangeIter
    where
        Self: 'a;

    #[inline(always)]
    fn child_ids(&self, _node_id: taffy::NodeId) -> Self::ChildIter<'_> {
        RangeIter(self.cells.clone())
    }

    #[inline(always)]
    fn child_count(&self, _node_id: taffy::NodeId) -> usize {
        self.cells.len()
    }

    #[inline(always)]
    fn get_child_id(&self, _node_id: taffy::NodeId, index: usize) -> taffy::NodeId {
        (self.cells.start + index).into()
    }
}
impl taffy::TraverseTree for TableTreeWrapper<'_, '_> {}

impl taffy::LayoutPartialTree for TableTreeWrapper<'_, '_> {
    type CoreContainerStyle<'a>
        = &'a taffy::Style<Atom>
    where
        Self: 'a;

    type CustomIdent = Atom;

    fn get_core_container_style(&self, _node_id: taffy::NodeId) -> &taffy::Style<Atom> {
        self.container.as_ref().unwrap_or(&self.ctx.style)
    }

    fn resolve_calc_value(&self, calc: CalcHandle, parent_size: f32) -> f32 {
        resolve_calc_value(calc, parent_size)
    }

    fn set_unrounded_layout(&mut self, node_id: taffy::NodeId, layout: &taffy::Layout) {
        let node_id = crate::taffy_node_id(self.ctx.cells[usize::from(node_id)].node_id);
        if self.y_offset != 0.0 {
            let mut layout = *layout;
            layout.location.y += self.y_offset;
            return self.doc.set_unrounded_layout(node_id, &layout);
        }
        self.doc.set_unrounded_layout(node_id, layout)
    }

    fn compute_child_layout(
        &mut self,
        node_id: taffy::NodeId,
        inputs: taffy::tree::LayoutInput,
    ) -> taffy::LayoutOutput {
        let cell = &self.ctx.cells[usize::from(node_id)];
        let node_id = crate::taffy_node_id(cell.node_id);
        self.doc.compute_child_layout(node_id, inputs)
    }
}

impl taffy::LayoutGridContainer for TableTreeWrapper<'_, '_> {
    type GridContainerStyle<'a>
        = &'a taffy::Style<Atom>
    where
        Self: 'a;

    type GridItemStyle<'a>
        = &'a taffy::Style<Atom>
    where
        Self: 'a;

    fn get_grid_container_style(&self, node_id: taffy::NodeId) -> Self::GridContainerStyle<'_> {
        self.get_core_container_style(node_id)
    }

    fn get_grid_child_style(&self, child_node_id: taffy::NodeId) -> Self::GridItemStyle<'_> {
        &self.ctx.cells[usize::from(child_node_id)].style
    }

    fn set_detailed_grid_info(
        &mut self,
        _node_id: taffy::NodeId,
        detailed_grid_info: DetailedGridInfo<Atom>,
    ) {
        *self.ctx.computed_grid_info.borrow_mut() = Some(detailed_grid_info);
    }
}
