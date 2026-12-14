//! `border-collapse: collapse`.
//!
//! Blitz lays a table out as a CSS grid and keeps every cell's own border box, so a 1px border on
//! two adjacent cells is drawn as two lines side by side (2px) and every row grows by the full
//! top + bottom border. Stylo computes `border-collapse` but nothing reads it.
//!
//! [`apply`] runs after a first layout and rewrites the borders of each collapsed `<table>` so the
//! second layout comes out like Chrome's (CSS 2.1 section 17.6.2):
//!
//! - every grid line gets one border, chosen between the cell(s) on both sides, their rows, row
//!   groups and the table (hidden wins; then the wider one; then the style, `double` > `solid` >
//!   `dashed` > ...; then the element, cell > row > row group > table; then the top or left one);
//! - each side of a cell gets half of that border's width (whole px, see `plan_table`), in its
//!   colour and style, so the two halves of a shared line meet and look like one line;
//! - the table keeps half of the outer border, rows and row groups lose theirs, table padding goes.
//!
//! The new values are written to the `style` attribute of the table and of each row group, row and
//! cell (author `!important` declarations still win). The table is marked `data-fulgur-collapsed`
//! so a later `resolve` does not redo it. The grid is read from the DOM, not from the layout.
//!
//! `rowspan` is read like `blitz-dom` does (occupied-slot matrix, clamped to the row group). Limits:
//! where a `colspan` / `rowspan` cell borders several cells the widest border wins for the whole
//! edge; `<col>` borders and `border-radius` are not
//! considered.

use blitz_dom::NodeId;
use blitz_html::HtmlDocument;
use style::computed_values::border_collapse::T as Collapse;
use style::values::specified::BorderStyle as BS;
use style::values::specified::box_::DisplayInside;

const MARKER: &str = "data-fulgur-collapsed";
/// Top, right, bottom, left.
const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

/// One border candidate. `width` is in CSS px.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    width: f32,
    style: BS,
    color: [u8; 4],
}

type Sides = [Option<Edge>; 4];

/// Rewrite every not yet handled `border-collapse: collapse` table of `doc`. Returns `true` when
/// something changed, so the caller lays the document out again.
pub(crate) fn apply(doc: &mut HtmlDocument) -> bool {
    let tables: Vec<NodeId> = doc
        .tree()
        .iter()
        .filter(|(_, node)| {
            node.element_data().is_some_and(|e| {
                (&*e.name.local) == "table"
                    && crate::blitz_adapter::get_attr(e, MARKER).is_none()
            }) && node
                .primary_styles()
                .is_some_and(|s| s.slow_clone_border_collapse() == Collapse::Collapse)
        })
        .map(|(id, _)| id)
        .collect();
    if tables.is_empty() {
        return false;
    }
    let mut edits: Vec<(NodeId, String)> = Vec::new();
    let mut marked: Vec<NodeId> = Vec::new();
    for table in tables {
        let before = edits.len();
        plan_table(doc, table, &mut edits);
        if edits.len() > before {
            marked.push(table);
        }
    }
    if edits.is_empty() {
        return false;
    }
    let style_attr = || blitz_dom::QualName::new(None, blitz_dom::ns!(), "style".into());
    let mut mutator = doc.mutate();
    for (id, css) in edits {
        let old = mutator
            .doc
            .get_node(id)
            .and_then(|n| n.element_data())
            .and_then(|e| crate::blitz_adapter::get_attr(e, "style"))
            .unwrap_or("")
            .trim_end_matches([';', ' '])
            .to_string();
        let merged = if old.is_empty() { css } else { format!("{old};{css}") };
        mutator.set_attribute(id, style_attr(), &merged);
    }
    for id in marked {
        mutator.set_attribute(id, blitz_dom::QualName::new(None, blitz_dom::ns!(), MARKER.into()), "1");
    }
    true
}

fn read_sides(doc: &HtmlDocument, id: NodeId) -> Sides {
    let Some(s) = doc.get_node(id).and_then(|n| n.primary_styles()) else {
        return [None; 4];
    };
    let cur = s.slow_clone_color();
    let one = |style: BS, width: f32, color: style::values::computed::Color| {
        // `none` computes to a width of 0; `hidden` must survive to win conflicts.
        (style == BS::Hidden || (style != BS::None && width > 0.0)).then(|| Edge {
            width,
            style,
            color: rgba(color.resolve_to_absolute(&cur)),
        })
    };
    [
        one(s.slow_clone_border_top_style(), s.slow_clone_border_top_width().0.to_f32_px(), s.slow_clone_border_top_color()),
        one(s.slow_clone_border_right_style(), s.slow_clone_border_right_width().0.to_f32_px(), s.slow_clone_border_right_color()),
        one(s.slow_clone_border_bottom_style(), s.slow_clone_border_bottom_width().0.to_f32_px(), s.slow_clone_border_bottom_color()),
        one(s.slow_clone_border_left_style(), s.slow_clone_border_left_width().0.to_f32_px(), s.slow_clone_border_left_color()),
    ]
}

fn rgba(c: style::color::AbsoluteColor) -> [u8; 4] {
    let c = c.into_srgb_legacy();
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [q(c.components.0), q(c.components.1), q(c.components.2), q(c.alpha)]
}

/// How strongly a style wins a tie in width (CSS 2.1: double, solid, dashed, dotted, ridge,
/// outset, groove, inset).
fn style_rank(s: BS) -> u8 {
    match s {
        BS::Double => 8,
        BS::Solid => 7,
        BS::Dashed => 6,
        BS::Dotted => 5,
        BS::Ridge => 4,
        BS::Outset => 3,
        BS::Groove => 2,
        BS::Inset => 1,
        _ => 0,
    }
}

/// The winner among `candidates`, which are listed in tie-break order (the first wins a tie).
/// `None`: no border (the winner is `hidden`, or nobody has one).
fn resolve(candidates: impl IntoIterator<Item = Option<Edge>>) -> Option<Edge> {
    let mut best: Option<Edge> = None;
    for e in candidates.into_iter().flatten() {
        if e.style == BS::Hidden {
            return None;
        }
        let better = best.is_none_or(|b| {
            e.width > b.width || (e.width == b.width && style_rank(e.style) > style_rank(b.style))
        });
        if better {
            best = Some(e);
        }
    }
    best
}

fn display_inside(doc: &HtmlDocument, id: NodeId) -> Option<DisplayInside> {
    doc.get_node(id)?.primary_styles().map(|s| s.slow_clone_display().inside())
}

struct Cell {
    id: NodeId,
    row: usize,
    /// One past the last row the cell covers (`rowspan`).
    r1: usize,
    c0: usize,
    c1: usize,
    sides: Sides,
}

struct Row {
    id: NodeId,
    group: Option<usize>,
    sides: Sides,
}

fn plan_table(doc: &HtmlDocument, table: NodeId, edits: &mut Vec<(NodeId, String)>) {
    let Some(node) = doc.get_node(table) else { return };
    let mut rows: Vec<Row> = Vec::new();
    let mut groups: Vec<(NodeId, Sides)> = Vec::new();
    let mut cells: Vec<Cell> = Vec::new();

    // Slots of 0-based row `r` taken by a `rowspan` cell of an earlier row (HTML occupied-slot matrix).
    let mut occupied: Vec<Vec<bool>> = Vec::new();
    // `group_end`: one past the last row of the row group (a `rowspan` never leaves it).
    let add_row = |doc: &HtmlDocument,
                   row_id: NodeId,
                   group: Option<usize>,
                   group_end: usize,
                   rows: &mut Vec<Row>,
                   cells: &mut Vec<Cell>,
                   occupied: &mut Vec<Vec<bool>>| {
        let r = rows.len();
        rows.push(Row { id: row_id, group, sides: read_sides(doc, row_id) });
        let mut col = 0;
        for &c in doc.get_node(row_id).map(|n| n.children.as_slice()).unwrap_or(&[]) {
            if display_inside(doc, c) != Some(DisplayInside::TableCell) {
                continue;
            }
            let attr = |name: &str| {
                doc.get_node(c)
                    .and_then(|n| n.element_data())
                    .and_then(|e| crate::blitz_adapter::get_attr(e, name))
                    .and_then(|v| v.trim().parse::<i64>().ok())
            };
            let span = attr("colspan").unwrap_or(1).clamp(1, 1000) as usize;
            let left = group_end.saturating_sub(r).max(1);
            let rowspan = match attr("rowspan") {
                Some(0) => left,
                Some(n) if n > 0 => (n.min(65534) as usize).min(left),
                _ => 1,
            };
            while occupied.get(r).is_some_and(|o| o.get(col).copied().unwrap_or(false)) {
                col += 1;
            }
            for rr in r..r + rowspan {
                if occupied.len() <= rr {
                    occupied.resize(rr + 1, Vec::new());
                }
                if occupied[rr].len() < col + span {
                    occupied[rr].resize(col + span, false);
                }
                occupied[rr][col..col + span].fill(true);
            }
            cells.push(Cell { id: c, row: r, r1: r + rowspan, c0: col, c1: col + span, sides: read_sides(doc, c) });
            col += span;
        }
    };
    // Rows directly under the table share one implicit group that ends with the last row.
    let is_row = |doc: &HtmlDocument, id: NodeId| display_inside(doc, id) == Some(DisplayInside::TableRow);
    let loose_rows = node.children.iter().filter(|&&c| is_row(doc, c)).count();
    let group_rows: usize = node
        .children
        .iter()
        .filter(|&&c| matches!(display_inside(doc, c), Some(DisplayInside::TableRowGroup | DisplayInside::TableHeaderGroup | DisplayInside::TableFooterGroup)))
        .map(|&g| doc.get_node(g).map_or(0, |n| n.children.iter().filter(|&&r| is_row(doc, r)).count()))
        .sum();
    let table_end = loose_rows + group_rows;
    for &child in &node.children {
        match display_inside(doc, child) {
            Some(DisplayInside::TableRow) => add_row(doc, child, None, table_end, &mut rows, &mut cells, &mut occupied),
            Some(DisplayInside::TableRowGroup | DisplayInside::TableHeaderGroup | DisplayInside::TableFooterGroup) => {
                groups.push((child, read_sides(doc, child)));
                let g = groups.len() - 1;
                let members: Vec<NodeId> = doc
                    .get_node(child)
                    .map(|n| n.children.iter().copied().filter(|&r| is_row(doc, r)).collect())
                    .unwrap_or_default();
                let end = rows.len() + members.len();
                for r in members {
                    add_row(doc, r, Some(g), end, &mut rows, &mut cells, &mut occupied);
                }
            }
            _ => {}
        }
    }
    if cells.is_empty() {
        return;
    }
    let ncols = cells.iter().map(|c| c.c1).max().unwrap_or(0);
    let mut grid = vec![vec![usize::MAX; ncols]; rows.len()];
    for (i, c) in cells.iter().enumerate() {
        for r in c.row..c.r1 {
            grid[r][c.c0..c.c1].fill(i);
        }
    }
    let table_sides = read_sides(doc, table);
    let last_row = rows.len() - 1;

    // The distinct cells over rows r0..r1 and columns c0..c1, in reading order.
    let neighbours = |r0: usize, r1: usize, c0: usize, c1: usize| -> Vec<usize> {
        let mut v: Vec<usize> = Vec::new();
        for row in &grid[r0..r1] {
            for &i in &row[c0..c1] {
                if i != usize::MAX && !v.contains(&i) {
                    v.push(i);
                }
            }
        }
        v
    };

    let mut resolved: Vec<[Option<Edge>; 4]> = Vec::with_capacity(cells.len());
    for cell in &cells {
        // Top uses the cell's first row, bottom its last one.
        let last = cell.r1 - 1;
        let mut out = [None; 4];
        for side in 0..4 {
            let opp = (side + 2) % 4;
            let mine = |sides: &Sides| sides[side];
            // Neighbour on that side, as (cells, row index, row group).
            let (nb_cells, nb_row): (Vec<usize>, Option<usize>) = match side {
                0 if cell.row > 0 => (neighbours(cell.row - 1, cell.row, cell.c0, cell.c1), Some(cell.row - 1)),
                2 if last < last_row => (neighbours(last + 1, last + 2, cell.c0, cell.c1), Some(last + 1)),
                1 if cell.c1 < ncols => (neighbours(cell.row, cell.r1, cell.c1, cell.c1 + 1), Some(cell.row)),
                3 if cell.c0 > 0 => (neighbours(cell.row, cell.r1, cell.c0 - 1, cell.c0), Some(cell.row)),
                _ => (Vec::new(), None),
            };
            let nb_edges: Vec<Option<Edge>> = nb_cells.iter().map(|&i| cells[i].sides[opp]).collect();
            // Rows and row groups that sit on this line.
            let vertical = side % 2 == 0; // top / bottom: the line is between rows
            let row = &rows[if side == 2 { last } else { cell.row }];
            let (own_row, nb_row_sides, own_group_edge, nb_group_edge) = if vertical {
                let nb = nb_row.map(|r| &rows[r]);
                let own_g = row.group.map(|g| groups[g].1[side]).filter(|_| {
                    // the group's border counts only at the group's own edge
                    nb.is_none_or(|n| n.group != row.group)
                });
                let nb_g = nb.and_then(|n| n.group.filter(|_| n.group != row.group).map(|g| groups[g].1[opp]));
                (mine(&row.sides), nb.map(|n| n.sides[opp]), own_g, nb_g)
            } else {
                let outer = if side == 1 { cell.c1 == ncols } else { cell.c0 == 0 };
                (
                    if outer { mine(&row.sides) } else { None },
                    None,
                    row.group.filter(|_| outer).map(|g| groups[g].1[side]),
                    None,
                )
            };
            let table_edge = {
                let outer = match side {
                    0 => cell.row == 0,
                    2 => last == last_row,
                    1 => cell.c1 == ncols,
                    _ => cell.c0 == 0,
                };
                if outer { table_sides[side] } else { None }
            };
            // Tie-break order: cells, rows, row groups, table; the top / left one first.
            let first_is_self = matches!(side, 1 | 2); // right, bottom
            let own = mine(&cell.sides);
            let mut cands: Vec<Option<Edge>> = Vec::new();
            if first_is_self {
                cands.push(own);
                cands.extend(nb_edges);
                cands.push(own_row);
                cands.push(nb_row_sides.flatten());
                cands.push(own_group_edge.flatten());
                cands.push(nb_group_edge.flatten());
            } else {
                cands.extend(nb_edges);
                cands.push(own);
                cands.push(nb_row_sides.flatten());
                cands.push(own_row);
                cands.push(nb_group_edge.flatten());
                cands.push(own_group_edge.flatten());
            }
            cands.push(table_edge);
            // A `hidden` anywhere on the line removes it, as does the cell's neighbours' `hidden`.
            out[side] = resolve(cands);
        }
        resolved.push(out);
    }

    // Stylo snaps computed border widths to whole px, so a line of `w` px is split into a floor and
    // a ceil half. The cell below / right of a line, and the table at its bottom / right, take the
    // ceil half: a 1px line then lies wholly in one box, as in Chrome. `ceil` says which half.
    let decl = |side: usize, e: Option<Edge>, ceil: bool| match e {
        Some(e) if (if ceil { (e.width / 2.0).ceil() } else { (e.width / 2.0).floor() }) == 0.0 => {
            format!("border-{s}-width:0;border-{s}-style:none;", s = SIDES[side])
        }
        Some(e) => format!(
            "border-{s}-width:{w}px;border-{s}-style:{st};border-{s}-color:rgba({},{},{},{});",
            e.color[0], e.color[1], e.color[2], f32::from(e.color[3]) / 255.0,
            s = SIDES[side],
            w = if ceil { (e.width / 2.0).ceil() } else { (e.width / 2.0).floor() },
            st = style_name(e.style),
        ),
        None => format!("border-{s}-width:0;border-{s}-style:none;", s = SIDES[side]),
    };
    for (cell, r) in cells.iter().zip(&resolved) {
        edits.push((cell.id, (0..4).map(|s| decl(s, r[s], s == 0 || s == 3)).collect()));
    }
    // Rows and row groups paint nothing of their own any more.
    let none: String = (0..4).map(|s| decl(s, None, false)).collect();
    for row in &rows {
        edits.push((row.id, none.clone()));
    }
    for (id, _) in &groups {
        edits.push((*id, none.clone()));
    }
    // The table keeps half of the widest outer border on each side.
    let mut table_css = String::from("padding:0;");
    for side in 0..4 {
        let on_side = cells.iter().zip(&resolved).filter(|(c, _)| match side {
            0 => c.row == 0,
            2 => c.r1 - 1 == last_row,
            1 => c.c1 == ncols,
            _ => c.c0 == 0,
        });
        let widest = on_side.filter_map(|(_, r)| r[side]).fold(None::<Edge>, |best, e| match best {
            Some(b) if b.width >= e.width => Some(b),
            _ => Some(e),
        });
        table_css.push_str(&decl(side, widest, side == 1 || side == 2));
    }
    edits.push((table, table_css));
}

fn style_name(s: BS) -> &'static str {
    match s {
        BS::None => "none",
        BS::Hidden => "hidden",
        BS::Dashed => "dashed",
        BS::Dotted => "dotted",
        BS::Double => "double",
        BS::Groove => "groove",
        BS::Ridge => "ridge",
        BS::Inset => "inset",
        BS::Outset => "outset",
        BS::Solid => "solid",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::F32Units;

    fn edge(width: f32, style: BS, r: u8) -> Option<Edge> {
        Some(Edge { width, style, color: [r, 0, 0, 255] })
    }

    #[test]
    fn wider_wins_then_style_then_first() {
        let pick = |c: Vec<Option<Edge>>| resolve(c).map(|e| e.color[0]);
        assert_eq!(pick(vec![edge(1.0, BS::Solid, 1), edge(3.0, BS::Dashed, 2)]), Some(2));
        assert_eq!(pick(vec![edge(2.0, BS::Dashed, 1), edge(2.0, BS::Double, 2)]), Some(2));
        assert_eq!(pick(vec![edge(2.0, BS::Solid, 1), edge(2.0, BS::Solid, 2)]), Some(1), "a tie goes to the first (cell, top / left)");
        assert_eq!(pick(vec![None, None]), None);
    }

    #[test]
    fn hidden_removes_the_line() {
        let hidden = Some(Edge { width: 0.0, style: BS::Hidden, color: [0; 4] });
        assert_eq!(resolve(vec![edge(5.0, BS::Solid, 1), hidden]), None);
    }

    fn laid_out(html: &str) -> blitz_html::HtmlDocument {
        crate::blitz_adapter::parse_and_layout(html, 600.0_f32.as_px(), 800.0_f32.as_px(), &[], false)
    }

    fn border_of(doc: &blitz_html::HtmlDocument, tag: &str, nth: usize) -> [f32; 4] {
        let (_, n) = doc
            .tree()
            .iter()
            .filter(|(_, n)| n.element_data().is_some_and(|e| (&*e.name.local) == tag))
            .nth(nth)
            .unwrap();
        let b = n.final_layout().border;
        [b.top, b.right, b.bottom, b.left]
    }

    #[test]
    fn a_shared_line_is_split_between_the_two_cells() {
        // 1px: the cell below / right of a line owns it, the one above / left has none.
        let doc = laid_out(
            "<table style='border-collapse:collapse'><tr><td style='border:1px solid red'>a</td>\
             <td style='border:1px solid red'>b</td></tr></table>",
        );
        assert_eq!(border_of(&doc, "td", 0), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(border_of(&doc, "td", 1), [1.0, 0.0, 0.0, 1.0]);
        // The table keeps the outer bottom / right line.
        assert_eq!(border_of(&doc, "table", 0), [0.0, 1.0, 1.0, 0.0]);
    }

    #[test]
    fn a_wider_border_is_halved_into_both_cells() {
        let doc = laid_out(
            "<table style='border-collapse:collapse'><tr><td style='border:1px solid red;border-right:4px solid blue'>a</td>\
             <td style='border:1px solid red'>b</td></tr></table>",
        );
        assert_eq!(border_of(&doc, "td", 0)[1], 2.0);
        assert_eq!(border_of(&doc, "td", 1)[3], 2.0);
    }

    #[test]
    fn separate_tables_are_left_alone() {
        let doc = laid_out("<table><tr><td style='border:1px solid red'>a</td></tr></table>");
        assert_eq!(border_of(&doc, "td", 0), [1.0; 4]);
    }

    #[test]
    fn applying_twice_changes_nothing() {
        let mut doc = laid_out("<table style='border-collapse:collapse'><tr><td style='border:1px solid red'>a</td></tr></table>");
        assert!(!apply(&mut doc), "the table is marked, so a second pass has nothing to do");
    }
}
