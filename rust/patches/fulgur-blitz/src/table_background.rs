//! Row, row group, column and column group backgrounds.
//!
//! Blitz lays a table out as a grid of cells. The `<tr>`, `<tbody>` / `<thead>` / `<tfoot>` and `<col>`
//! boxes get no size (rows: 0 x 0 at the origin; groups and columns have no layout at all), so nothing
//! ever paints their `background`: `tr { background: green; color: white }` gave white text on white.
//!
//! CSS 2.1 (17.5.1) paints the table layers in this order: table, column groups, columns, row groups,
//! rows, cells; a row's background shows only under its cells (not in `border-spacing`). That is what
//! [`apply`] reproduces after a first layout: for every cell it flattens the colours of its column
//! group, column, row group and row under the cell's own `background-color` and writes the result to
//! the cell's `style` attribute (`!important`, to win over author rules; only when the cell's own colour
//! is not opaque). The cell is already painted, paginated (thead / tfoot repeat) and collapsed by the
//! existing code, so the colour follows. Limits: only the colour is propagated (a `background-image` /
//! gradient on a row is not); a cell with `colspan` takes the column layers of its first column.

use blitz_dom::NodeId;
use blitz_html::HtmlDocument;
use style::values::specified::box_::DisplayInside;

const MARKER: &str = "data-fulgur-rowbg";

/// Straight (non-premultiplied) sRGB colour, components in 0..=1.
type Rgba = [f32; 4];

pub(crate) fn apply(doc: &mut HtmlDocument) -> bool {
    let tables: Vec<NodeId> = doc
        .tree()
        .iter()
        .filter(|(_, node)| {
            node.element_data().is_some_and(|e| {
                (&*e.name.local) == "table" && crate::blitz_adapter::get_attr(e, MARKER).is_none()
            })
        })
        .map(|(id, _)| id)
        .collect();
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
    let attr = |name: &str| blitz_dom::QualName::new(None, blitz_dom::ns!(), name.into());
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
        mutator.set_attribute(id, attr("style"), &merged);
    }
    for id in marked {
        mutator.set_attribute(id, attr(MARKER), "1");
    }
    true
}

fn display_inside(doc: &HtmlDocument, id: NodeId) -> Option<DisplayInside> {
    doc.get_node(id)?.primary_styles().map(|s| s.slow_clone_display().inside())
}

fn int_attr(doc: &HtmlDocument, id: NodeId, name: &str) -> Option<i64> {
    doc.get_node(id)
        .and_then(|n| n.element_data())
        .and_then(|e| crate::blitz_adapter::get_attr(e, name))
        .and_then(|v| v.trim().parse::<i64>().ok())
}

/// The element's computed `background-color`, `None` when fully transparent.
fn bg_of(doc: &HtmlDocument, id: NodeId) -> Option<Rgba> {
    let s = doc.get_node(id)?.primary_styles()?;
    let cur = s.slow_clone_color();
    let c = s.slow_clone_background_color().resolve_to_absolute(&cur).into_srgb_legacy();
    let c = [c.components.0, c.components.1, c.components.2, c.alpha];
    (c[3] > 0.0).then_some(c)
}

/// `top` over `bottom` (source-over, straight alpha).
fn over(top: Rgba, bottom: Option<Rgba>) -> Rgba {
    let Some(b) = bottom else { return top };
    let a = top[3] + b[3] * (1.0 - top[3]);
    if a <= 0.0 {
        return [0.0; 4];
    }
    let mix = |t: f32, bo: f32| (t * top[3] + bo * b[3] * (1.0 - top[3])) / a;
    [mix(top[0], b[0]), mix(top[1], b[1]), mix(top[2], b[2]), a]
}

fn css(c: Rgba) -> String {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("background-color:rgba({},{},{},{:.4}) !important;", q(c[0]), q(c[1]), q(c[2]), c[3])
}

fn plan_table(doc: &HtmlDocument, table: NodeId, edits: &mut Vec<(NodeId, String)>) {
    let Some(node) = doc.get_node(table) else { return };
    let is_row = |id: NodeId| display_inside(doc, id) == Some(DisplayInside::TableRow);
    let is_group = |id: NodeId| {
        matches!(
            display_inside(doc, id),
            Some(DisplayInside::TableRowGroup | DisplayInside::TableHeaderGroup | DisplayInside::TableFooterGroup)
        )
    };

    // Column layers: the colour of column `i` (column group under column), flattened.
    let mut col_bg: Vec<Option<Rgba>> = Vec::new();
    let mut push_cols = |n: usize, c: Option<Rgba>| {
        for _ in 0..n {
            col_bg.push(c);
        }
    };
    let span_of = |id: NodeId| int_attr(doc, id, "span").unwrap_or(1).clamp(1, 1000) as usize;
    for &child in &node.children {
        match display_inside(doc, child) {
            Some(DisplayInside::TableColumn) => push_cols(span_of(child), bg_of(doc, child)),
            Some(DisplayInside::TableColumnGroup) => {
                let group = bg_of(doc, child);
                let cols: Vec<NodeId> = doc
                    .get_node(child)
                    .map(|n| n.children.iter().copied().filter(|&c| display_inside(doc, c) == Some(DisplayInside::TableColumn)).collect())
                    .unwrap_or_default();
                if cols.is_empty() {
                    push_cols(span_of(child), group);
                }
                for c in cols {
                    let own = bg_of(doc, c);
                    push_cols(span_of(c), own.map(|o| over(o, group)).or(group));
                }
            }
            _ => {}
        }
    }

    // Walk the rows with the HTML occupied-slot matrix to know each cell's first column.
    let mut occupied: Vec<Vec<bool>> = Vec::new();
    let mut r = 0usize;
    let loose_rows = node.children.iter().filter(|&&c| is_row(c)).count();
    let group_rows: usize = node
        .children
        .iter()
        .filter(|&&c| is_group(c))
        .map(|&g| doc.get_node(g).map_or(0, |n| n.children.iter().filter(|&&x| is_row(x)).count()))
        .sum();
    let table_end = loose_rows + group_rows;
    let mut do_row = |row: NodeId, group: Option<NodeId>, group_end: usize, r: &mut usize, edits: &mut Vec<(NodeId, String)>| {
        let under_cells = match (group.and_then(|g| bg_of(doc, g)), bg_of(doc, row)) {
            (g, Some(rw)) => Some(over(rw, g)),
            (g, None) => g,
        };
        let mut col = 0usize;
        for &c in doc.get_node(row).map(|n| n.children.as_slice()).unwrap_or(&[]) {
            if display_inside(doc, c) != Some(DisplayInside::TableCell) {
                continue;
            }
            let span = int_attr(doc, c, "colspan").unwrap_or(1).clamp(1, 1000) as usize;
            let left = group_end.saturating_sub(*r).max(1);
            let rowspan = match int_attr(doc, c, "rowspan") {
                Some(0) => left,
                Some(n) if n > 0 => (n.min(65534) as usize).min(left),
                _ => 1,
            };
            while occupied.get(*r).is_some_and(|o| o.get(col).copied().unwrap_or(false)) {
                col += 1;
            }
            for rr in *r..*r + rowspan {
                if occupied.len() <= rr {
                    occupied.resize(rr + 1, Vec::new());
                }
                if occupied[rr].len() < col + span {
                    occupied[rr].resize(col + span, false);
                }
                occupied[rr][col..col + span].fill(true);
            }
            let under = match (col_bg.get(col).copied().flatten(), under_cells) {
                (cb, Some(u)) => Some(over(u, cb)),
                (cb, None) => cb,
            };
            if let Some(under) = under {
                let own = bg_of(doc, c);
                if own.is_none_or(|o| o[3] < 1.0) {
                    let flat = match own {
                        Some(o) => over(o, Some(under)),
                        None => under,
                    };
                    edits.push((c, css(flat)));
                }
            }
            col += span;
        }
        *r += 1;
    };
    for &child in &node.children {
        if is_row(child) {
            do_row(child, None, table_end, &mut r, edits);
        } else if is_group(child) {
            let members: Vec<NodeId> = doc
                .get_node(child)
                .map(|n| n.children.iter().copied().filter(|&x| is_row(x)).collect())
                .unwrap_or_default();
            let end = r + members.len();
            for m in members {
                do_row(m, Some(child), end, &mut r, edits);
            }
        }
    }
}


/// A `display: table-row-group` / `-header-group` / `-footer-group` box that is not a child of a table
/// has no table builder to lay it out (Blitz has no anonymous table boxes). CSS 2.1 17.2.1 wraps its
/// consecutive non-row children in one anonymous row and cell, i.e. they stack like blocks, and a row
/// group has no margin, border or padding (17.5.1; Chrome ignores all three). Such a box is turned into
/// a plain block with none of the three. Returns `true` when something changed.
pub(crate) fn blockify_orphan_row_groups(doc: &mut HtmlDocument) -> bool {
    const MARKER: &str = "data-fulgur-rowgroup";
    let is_group = |id: NodeId| {
        matches!(
            display_inside(doc, id),
            Some(DisplayInside::TableRowGroup | DisplayInside::TableHeaderGroup | DisplayInside::TableFooterGroup)
        )
    };
    let ids: Vec<NodeId> = doc
        .tree()
        .iter()
        .filter(|&(id, node)| {
            node.element_data().is_some_and(|e| crate::blitz_adapter::get_attr(e, MARKER).is_none())
                && is_group(id)
                && node.parent.is_some_and(|p| display_inside(doc, p) != Some(DisplayInside::Table))
        })
        .map(|(id, _)| id)
        .collect();
    if ids.is_empty() {
        return false;
    }
    let attr = |name: &str| blitz_dom::QualName::new(None, blitz_dom::ns!(), name.into());
    let mut mutator = doc.mutate();
    for id in ids {
        let old = mutator
            .doc
            .get_node(id)
            .and_then(|n| n.element_data())
            .and_then(|e| crate::blitz_adapter::get_attr(e, "style"))
            .unwrap_or("")
            .trim_end_matches([';', ' '])
            .to_string();
        let css = "display:block;margin:0;padding:0;border:0";
        let merged = if old.is_empty() { css.to_string() } else { format!("{old};{css}") };
        mutator.set_attribute(id, attr("style"), &merged);
        mutator.set_attribute(id, attr(MARKER), "1");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::F32Units;

    #[test]
    fn source_over_flattens_translucent_layers() {
        let red = [1.0, 0.0, 0.0, 1.0];
        assert_eq!(over([0.0, 0.0, 1.0, 1.0], Some(red)), [0.0, 0.0, 1.0, 1.0]);
        let half = over([0.0, 0.0, 1.0, 0.5], Some(red));
        assert!((half[0] - 0.5).abs() < 1e-6 && (half[2] - 0.5).abs() < 1e-6 && (half[3] - 1.0).abs() < 1e-6, "{half:?}");
    }

    fn bg_css(doc: &HtmlDocument, nth: usize) -> String {
        let (_, n) = doc
            .tree()
            .iter()
            .filter(|(_, n)| n.element_data().is_some_and(|e| (&*e.name.local) == "td"))
            .nth(nth)
            .unwrap();
        crate::blitz_adapter::get_attr(n.element_data().unwrap(), "style").unwrap_or("").to_string()
    }

    #[test]
    fn row_group_and_column_colours_reach_the_cells_below_them() {
        let mut doc = crate::blitz_adapter::parse_and_layout(
            "<table><col style='background:#00f'><tbody style='background:#0f0'><tr style='background:#f00'><td>a</td></tr>\
             <tr><td style='background:#fff'>b</td></tr><tr><td>c</td></tr></tbody></table>",
            600.0_f32.as_px(),
            800.0_f32.as_px(),
            &[],
            false,
        );
        // parse_and_layout already ran `apply` through `resolve`; the cells carry the flattened colours.
        assert!(bg_css(&doc, 0).contains("rgba(255,0,0,1.0000)"), "row over group over column: {}", bg_css(&doc, 0));
        assert_eq!(bg_css(&doc, 1), "background:#fff", "an opaque cell colour is left alone");
        assert!(bg_css(&doc, 2).contains("rgba(0,255,0,1.0000)"), "group over column: {}", bg_css(&doc, 2));
        assert!(!apply(&mut doc), "the table is marked, so a second pass has nothing to do");
    }
}
