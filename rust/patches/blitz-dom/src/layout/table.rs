use std::{ops::Range, sync::Arc};

use markup5ever::local_name;
use style::values::specified::box_::{DisplayInside, DisplayOutside};
use style::{
    Atom,
    computed_values::{border_collapse::T as BorderCollapse, table_layout::T as TableLayout},
};
use taffy::{
    Dimension, LayoutPartialTree as _, ResolveOrZero, TrackSizingFunction, compute_leaf_layout,
    style_helpers,
};

use crate::BaseDocument;

use super::damage::{CONSTRUCT_BOX, CONSTRUCT_DESCENDENT, CONSTRUCT_FC};
use super::resolve_calc_value;

pub struct TableTreeWrapper<'doc> {
    pub(crate) doc: &'doc mut BaseDocument,
    pub(crate) ctx: Arc<TableContext>,
}

#[derive(Debug, Clone)]
pub struct TableContext {
    style: taffy::Style<Atom>,
    items: Vec<TableItem>,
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

    let mut column_sizes: Vec<taffy::Dimension> = Vec::new();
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
    column_sizes.resize(col as usize, style_helpers::auto());

    style.grid_template_columns = column_sizes
        .into_iter()
        .map(|dim| TrackSizingFunction::from(dim).into())
        .collect();
    style.grid_template_rows = vec![style_helpers::auto(); row as usize];

    let layout_children = items
        .iter()
        .filter(|item| item.kind == TableItemKind::Cell)
        .map(|cell| cell.node_id)
        .collect();
    let root_node = &mut doc.nodes[table_root_node_id];
    root_node.children = children;

    (TableContext { style, items }, layout_children)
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
    columns: &mut Vec<Dimension>,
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

            // TODO: account for padding/border/margin
            if *row == 1 {
                let column = match style.size.width.tag() {
                    taffy::CompactLength::LENGTH_TAG => {
                        let len = style.size.width.value();
                        let padding = style.padding.resolve_or_zero(None, resolve_calc_value);
                        style_helpers::length(len + padding.left + padding.right)
                    }
                    taffy::CompactLength::PERCENT_TAG => {
                        style_helpers::percent(style.size.width.value())
                    }
                    taffy::CompactLength::AUTO_TAG => style_helpers::auto(),
                    _ => unreachable!(),
                };
                columns.push(column);
            } else if !is_fixed
                && (*col as usize) < columns.len()
                && taffy::CompactLength::LENGTH_TAG == style.size.width.tag()
            {
                let new_len = style.size.width.value();
                let tag = columns[*col as usize].tag();
                let value = columns[*col as usize].value();
                columns[*col as usize] = match tag {
                    taffy::CompactLength::LENGTH_TAG => style_helpers::length(value.max(new_len)),
                    taffy::CompactLength::AUTO_TAG => style_helpers::length(new_len),
                    taffy::CompactLength::PERCENT_TAG => style_helpers::percent(value),
                    _ => unreachable!(),
                }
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
        &self.ctx.style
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
