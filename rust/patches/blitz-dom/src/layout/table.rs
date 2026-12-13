use std::{ops::Range, sync::Arc};

use markup5ever::local_name;
use style::values::specified::box_::{DisplayInside, DisplayOutside};
use style::{
    Atom,
    computed_values::{border_collapse::T as BorderCollapse, table_layout::T as TableLayout},
};
use taffy::{
    LayoutPartialTree as _, ResolveOrZero, TrackSizingFunction, compute_leaf_layout,
    style_helpers,
};

use crate::BaseDocument;

use super::damage::{CONSTRUCT_BOX, CONSTRUCT_DESCENDENT, CONSTRUCT_FC};
use super::resolve_calc_value;

pub struct TableTreeWrapper<'doc> {
    pub(crate) doc: &'doc mut BaseDocument,
    pub(crate) ctx: Arc<TableContext>,
    /// The container style with the column widths of this layout pass (see `compute_table_layout`).
    pub(crate) container: Option<taffy::Style<Atom>>,
}

/// What the author asked of a column: the widest `width` of its single-column cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ColumnSpec {
    Auto,
    /// Border-box width in px.
    Fixed(f32),
    /// Fraction of the table width (0.3 = 30%).
    Percent(f32),
}

#[derive(Debug, Clone)]
pub struct TableContext {
    style: taffy::Style<Atom>,
    items: Vec<TableItem>,
    columns: Vec<ColumnSpec>,
    fixed_layout: bool,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum TableItemKind {
    Row,
    Cell,
}

#[derive(Debug, Clone)]
pub struct TableItem {
    kind: TableItemKind,
    node_id: usize,
    style: taffy::Style<Atom>,
    /// First column and number of columns (cells only).
    col: u16,
    span: u16,
}

pub(crate) fn build_table_context(
    doc: &mut BaseDocument,
    table_root_node_id: usize,
) -> (TableContext, Vec<usize>) {
    let mut items: Vec<TableItem> = Vec::new();
    let mut row = 0u16;
    let mut col = 0u16;

    let root_node = &mut doc.nodes[table_root_node_id];

    let children = std::mem::take(&mut root_node.children);

    let Some(stylo_styles) = root_node.primary_styles() else {
        panic!("Ignoring table because it has no styles");
    };

    let mut style = stylo_taffy::to_taffy_style(&stylo_styles);
    style.grid_auto_columns = Vec::new();
    style.grid_auto_rows = Vec::new();

    let is_fixed = match stylo_styles.clone_table_layout() {
        TableLayout::Fixed => true,
        TableLayout::Auto => false,
    };

    // `border-spacing` (separate-borders model only; with `border-collapse: collapse` it has no
    // effect). Between cells it is the grid gap; it also applies between the outer cells and the
    // table's own border edge, which Taffy has no concept of, so it is added to the table padding.
    // Stylo's UA sheet (assets/default.css) gives `table` 2px, like Chrome.
    if stylo_styles.clone_border_collapse() == BorderCollapse::Separate {
        let spacing = stylo_styles.clone_border_spacing();
        let horizontal = spacing.0.width.0.px();
        let vertical = spacing.0.height.0.px();
        style.gap = taffy::Size {
            width: style_helpers::length(horizontal),
            height: style_helpers::length(vertical),
        };
        add_to_length_padding(&mut style.padding.left, horizontal);
        add_to_length_padding(&mut style.padding.right, horizontal);
        add_to_length_padding(&mut style.padding.top, vertical);
        add_to_length_padding(&mut style.padding.bottom, vertical);
    }

    drop(stylo_styles);

    let mut column_sizes: Vec<ColumnSpec> = Vec::new();
    // Cells of earlier rows that a `rowspan` extends into later ones (HTML "table model": the
    // occupied-slot matrix). `occupied[r][c]` is the slot of 0-based row `r`, column `c`.
    let mut occupied: Vec<Vec<bool>> = Vec::new();
    // A `rowspan` never reaches past its row group; rows outside any group count as one group.
    let total_rows = count_rows(doc, &children);
    for child_id in children.iter().copied() {
        collect_table_cells(
            doc,
            child_id,
            is_fixed,
            &mut row,
            &mut col,
            &mut items,
            &mut column_sizes,
            &mut occupied,
            total_rows,
        );
    }
    // One column per slot used by a cell (a `colspan` counts all its columns).
    let n_cols = items
        .iter()
        .filter(|item| item.kind == TableItemKind::Cell)
        .map(|item| item.col as usize + item.span as usize)
        .max()
        .unwrap_or(0);
    column_sizes.resize(n_cols, ColumnSpec::Auto);

    // Placeholder tracks: `compute_table_layout` replaces them with the widths of each layout pass.
    style.grid_template_columns = (0..n_cols)
        .map(|_| TrackSizingFunction::from(style_helpers::auto::<taffy::Dimension>()).into())
        .collect();
    style.grid_template_rows = vec![style_helpers::auto(); row as usize];

    let layout_children = items
        .iter()
        .filter(|item| item.kind == TableItemKind::Cell)
        .map(|cell| cell.node_id)
        .collect();
    let root_node = &mut doc.nodes[table_root_node_id];
    root_node.children = children;

    (
        TableContext {
            style,
            items,
            columns: column_sizes,
            fixed_layout: is_fixed,
        },
        layout_children,
    )
}

/// Adds `extra` px to a padding side. Percentage / calc paddings (rare on a table) are left alone.
fn add_to_length_padding(side: &mut taffy::LengthPercentage, extra: f32) {
    let raw = side.into_raw();
    if raw.tag() == taffy::CompactLength::LENGTH_TAG {
        *side = style_helpers::length(raw.value() + extra);
    }
}

/// Largest `rowspan` / `colspan` honoured (the HTML spec limits are 65534 and 1000).
const MAX_ROWSPAN: u16 = 65534;
const MAX_COLSPAN: u16 = 1000;

fn is_table_row(doc: &BaseDocument, id: usize) -> bool {
    let node = &doc.nodes[id];
    node.is_element()
        && node.primary_styles().is_some_and(|s| {
            let d = s.clone_display();
            d.outside() != DisplayOutside::None && d.inside() == DisplayInside::TableRow
        })
}

/// Number of rows among `children` (a table's or a row group's), looking through row groups.
fn count_rows(doc: &BaseDocument, children: &[usize]) -> u16 {
    let mut n = 0u32;
    for &id in children {
        if is_table_row(doc, id) {
            n += 1;
        } else if let Some(d) = doc.nodes[id].primary_styles().map(|s| s.clone_display()) {
            if doc.nodes[id].is_element()
                && matches!(
                    d.inside(),
                    DisplayInside::TableRowGroup
                        | DisplayInside::TableHeaderGroup
                        | DisplayInside::TableFooterGroup
                        | DisplayInside::Contents
                )
                && d.outside() != DisplayOutside::None
            {
                n += count_rows(doc, &doc.nodes[id].children) as u32;
            }
        }
    }
    n.min(u16::MAX as u32) as u16
}

/// `rowspan` of a cell: absent / invalid is 1, `0` means "to the end of the row group", values are
/// clamped to the rows left in the group (`rows_left`, counting the cell's own row).
fn row_span_of(node: &crate::node::Node, rows_left: u16) -> u16 {
    let rows_left = rows_left.max(1);
    match node
        .attr(local_name!("rowspan"))
        .and_then(|v| v.trim().parse::<i64>().ok())
    {
        Some(0) => rows_left,
        Some(n) if n > 0 => (n.min(MAX_ROWSPAN as i64) as u16).min(rows_left),
        _ => 1,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_table_cells(
    doc: &mut BaseDocument,
    node_id: usize,
    is_fixed: bool,
    row: &mut u16,
    col: &mut u16,
    cells: &mut Vec<TableItem>,
    columns: &mut Vec<ColumnSpec>,
    occupied: &mut Vec<Vec<bool>>,
    group_end: u16,
) {
    let node = &doc.nodes[node_id];

    if !node.is_element() {
        return;
    }

    let Some(display) = node.primary_styles().map(|s| s.clone_display()) else {
        println!("Ignoring table descendent because it has no styles");
        return;
    };

    if display.outside() == DisplayOutside::None {
        node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
        return;
    }

    match display.inside() {
        DisplayInside::TableRowGroup
        | DisplayInside::TableHeaderGroup
        | DisplayInside::TableFooterGroup
        | DisplayInside::Contents => {
            let children = std::mem::take(&mut doc.nodes[node_id].children);
            // A real row group is its own rowspan boundary; `display: contents` is transparent.
            let group_end = if display.inside() == DisplayInside::Contents {
                group_end
            } else {
                row.saturating_add(count_rows(doc, &children))
            };
            for child_id in children.iter().copied() {
                doc.nodes[child_id]
                    .remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
                collect_table_cells(
                    doc, child_id, is_fixed, row, col, cells, columns, occupied, group_end,
                );
            }
            doc.nodes[node_id].children = children;
        }
        DisplayInside::TableRow => {
            node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
            *row += 1;
            *col = 0;

            {
                let stylo_style = &node.primary_styles().unwrap();
                let mut style = stylo_taffy::to_taffy_style(stylo_style);
                style.grid_column = taffy::Line {
                    start: style_helpers::line(0),
                    end: style_helpers::line(-1),
                };
                style.grid_row = taffy::Line {
                    start: style_helpers::line(*row as i16),
                    end: style_helpers::span(1),
                };
                cells.push(TableItem {
                    kind: TableItemKind::Row,
                    node_id,
                    style,
                    col: 0,
                    span: 0,
                });
            }

            let children = std::mem::take(&mut doc.nodes[node_id].children);
            for child_id in children.iter().copied() {
                collect_table_cells(
                    doc, child_id, is_fixed, row, col, cells, columns, occupied, group_end,
                );
            }
            doc.nodes[node_id].children = children;
        }
        DisplayInside::TableCell => {
            // node.remove_damage(CONSTRUCT_DESCENDENT | CONSTRUCT_FC | CONSTRUCT_BOX);
            let stylo_style = &node.primary_styles().unwrap();
            let colspan: u16 = node
                .attr(local_name!("colspan"))
                .and_then(|val| val.trim().parse::<u16>().ok())
                .unwrap_or(1)
                .clamp(1, MAX_COLSPAN);
            let rowspan = row_span_of(node, group_end.saturating_sub(*row).saturating_add(1));
            // Skip the slots taken by cells of earlier rows that span into this one.
            let r0 = (*row as usize).saturating_sub(1);
            while occupied
                .get(r0)
                .is_some_and(|o| o.get(*col as usize).copied().unwrap_or(false))
            {
                *col += 1;
            }
            let mut style = stylo_taffy::to_taffy_style(stylo_style);

            // What the cell asks of its column. A `colspan` cell does not size a single column. With
            // `table-layout: fixed` only the first row counts.
            if colspan == 1 && (!is_fixed || *row == 1) {
                let padding = style.padding.resolve_or_zero(None, resolve_calc_value);
                let border = style.border.resolve_or_zero(None, resolve_calc_value);
                let extra = if style.box_sizing == taffy::BoxSizing::ContentBox {
                    padding.left + padding.right + border.left + border.right
                } else {
                    0.0
                };
                let spec = match style.size.width.tag() {
                    taffy::CompactLength::LENGTH_TAG => {
                        ColumnSpec::Fixed(style.size.width.value() + extra)
                    }
                    taffy::CompactLength::PERCENT_TAG => {
                        ColumnSpec::Percent(style.size.width.value())
                    }
                    _ => ColumnSpec::Auto,
                };
                let c = *col as usize;
                if columns.len() <= c {
                    columns.resize(c + 1, ColumnSpec::Auto);
                }
                columns[c] = match (columns[c], spec) {
                    (ColumnSpec::Percent(a), ColumnSpec::Percent(b)) => ColumnSpec::Percent(a.max(b)),
                    (ColumnSpec::Percent(a), _) => ColumnSpec::Percent(a),
                    (_, ColumnSpec::Percent(b)) => ColumnSpec::Percent(b),
                    (ColumnSpec::Fixed(a), ColumnSpec::Fixed(b)) => ColumnSpec::Fixed(a.max(b)),
                    (ColumnSpec::Fixed(a), ColumnSpec::Auto) => ColumnSpec::Fixed(a),
                    (ColumnSpec::Auto, spec) => spec,
                };
            }

            style.grid_column = taffy::Line {
                start: style_helpers::line((*col + 1) as i16),
                end: style_helpers::span(colspan),
            };
            style.grid_row = taffy::Line {
                start: style_helpers::line(*row as i16),
                end: style_helpers::span(rowspan),
            };
            style.size.width = style_helpers::auto();
            // `max-width` has no defined meaning on a table cell and browsers ignore it; as a grid item
            // it would cap the cell at that share of its column (`.notes-column { max-width: 50% }` made
            // a 50% column half as wide as it should be).
            style.max_size.width = style_helpers::auto();
            // CSS: a table cell's `height` is a minimum. As a fixed height it would also stop a
            // `rowspan` cell from stretching over the rows it spans (and clip content that needs more).
            if style.size.height.tag() == taffy::CompactLength::LENGTH_TAG {
                let min = style.size.height;
                style.min_size.height = style_helpers::length(
                    min.value().max(
                        style.min_size.height.into_option().unwrap_or(0.0),
                    ),
                );
                style.size.height = style_helpers::auto();
            }
            for r in r0..r0 + rowspan as usize {
                if occupied.len() <= r {
                    occupied.resize(r + 1, Vec::new());
                }
                let end = (*col + colspan) as usize;
                if occupied[r].len() < end {
                    occupied[r].resize(end, false);
                }
                occupied[r][*col as usize..end].fill(true);
            }
            cells.push(TableItem {
                kind: TableItemKind::Cell,
                node_id,
                style,
                col: *col,
                span: colspan,
            });

            *col += colspan;
        }
        DisplayInside::Flow
        | DisplayInside::FlowRoot
        | DisplayInside::Flex
        | DisplayInside::Grid => {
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
    doc: &mut BaseDocument,
    node_id: taffy::NodeId,
    ctx: Arc<TableContext>,
    mut inputs: taffy::tree::LayoutInput,
) -> taffy::LayoutOutput {
    use taffy::{AvailableSpace, MaybeResolve};

    let n = ctx.columns.len();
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
            fixed_columns(&ctx.columns, (definite.unwrap() - pb - gaps).max(0.0))
        } else {
            // Content-based widths: the widest cell of every column.
            let mut cols: Vec<ColumnWidths> = ctx
                .columns
                .iter()
                .map(|&spec| ColumnWidths { min: 0.0, max: 0.0, spec })
                .collect();
            let measure = |doc: &mut BaseDocument, cell: usize, space: AvailableSpace| {
                doc.compute_child_layout(
                    taffy::NodeId::from(cell),
                    taffy::tree::LayoutInput {
                        run_mode: taffy::RunMode::ComputeSize,
                        sizing_mode: taffy::tree::SizingMode::ContentSize,
                        axis: taffy::RequestedAxis::Horizontal,
                        known_dimensions: taffy::Size::NONE,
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
            for item in ctx.items.iter().filter(|i| i.kind == TableItemKind::Cell) {
                let min = measure(doc, item.node_id, AvailableSpace::MinContent);
                let max = measure(doc, item.node_id, AvailableSpace::MaxContent).max(min);
                if item.span == 1 {
                    let c = &mut cols[item.col as usize];
                    c.min = c.min.max(min);
                    c.max = c.max.max(max);
                } else {
                    spanning.push((item.col as usize, item.span as usize, min, max));
                }
            }
            // A cell that spans columns widens them only when they are too narrow for it together.
            for (col, span, min, max) in spanning {
                let range = col..(col + span).min(n);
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
        let mut style = ctx.style.clone();
        style.grid_template_columns = widths
            .into_iter()
            .map(|w| TrackSizingFunction::from(style_helpers::length::<f32, taffy::Dimension>(w)).into())
            .collect();
        container = Some(style);
    }
    let mut wrapper = TableTreeWrapper { doc, ctx, container };
    taffy::compute_grid_layout(&mut wrapper, node_id, inputs)
}

pub struct RangeIter(Range<usize>);

impl Iterator for RangeIter {
    type Item = taffy::NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(taffy::NodeId::from)
    }
}

impl taffy::TraversePartialTree for TableTreeWrapper<'_> {
    type ChildIter<'a>
        = RangeIter
    where
        Self: 'a;

    #[inline(always)]
    fn child_ids(&self, _node_id: taffy::NodeId) -> Self::ChildIter<'_> {
        RangeIter(0..self.ctx.items.len())
    }

    #[inline(always)]
    fn child_count(&self, node_id: taffy::NodeId) -> usize {
        self.doc.child_count(node_id)
    }

    #[inline(always)]
    fn get_child_id(&self, _node_id: taffy::NodeId, index: usize) -> taffy::NodeId {
        index.into()
    }
}
impl taffy::TraverseTree for TableTreeWrapper<'_> {}

impl taffy::LayoutPartialTree for TableTreeWrapper<'_> {
    type CoreContainerStyle<'a>
        = &'a taffy::Style<Atom>
    where
        Self: 'a;

    type CustomIdent = Atom;

    fn get_core_container_style(&self, _node_id: taffy::NodeId) -> &taffy::Style<Atom> {
        self.container.as_ref().unwrap_or(&self.ctx.style)
    }

    fn resolve_calc_value(&self, calc_ptr: *const (), parent_size: f32) -> f32 {
        resolve_calc_value(calc_ptr, parent_size)
    }

    fn set_unrounded_layout(&mut self, node_id: taffy::NodeId, layout: &taffy::Layout) {
        let node_id = taffy::NodeId::from(self.ctx.items[usize::from(node_id)].node_id);
        self.doc.set_unrounded_layout(node_id, layout)
    }

    fn compute_child_layout(
        &mut self,
        node_id: taffy::NodeId,
        inputs: taffy::tree::LayoutInput,
    ) -> taffy::LayoutOutput {
        let cell = &self.ctx.items[usize::from(node_id)];
        match cell.kind {
            TableItemKind::Row => {
                compute_leaf_layout(inputs, &cell.style, resolve_calc_value, |_, _| {
                    taffy::Size::ZERO
                })
            }
            TableItemKind::Cell => {
                let node_id = taffy::NodeId::from(cell.node_id);
                self.doc.compute_child_layout(node_id, inputs)
            }
        }
    }
}

impl taffy::LayoutGridContainer for TableTreeWrapper<'_> {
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
        &self.ctx.items[usize::from(child_node_id)].style
    }
}
