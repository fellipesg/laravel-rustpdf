//! Regression test for the memory of `border-collapse: collapse` tables.
//!
//! The collapsed borders are written to a `style` attribute on every cell. When each cell ended
//! up with a computed style of its own, a 20 000 row table needed over 1 GB. Cells that resolve to
//! the same borders must share one computed style (Stylo's style sharing cache).

use fulgur_blitz::units::F32Units;

fn computed_style_addresses(html: &str, tag: &str) -> Vec<usize> {
    let doc = fulgur_blitz::blitz_adapter::parse_and_layout(
        html,
        600.0_f32.as_px(),
        800.0_f32.as_px(),
        &[],
        false,
    );
    doc.tree()
        .iter()
        .filter(|(_, n)| n.element_data().is_some_and(|e| &*e.name.local == tag))
        .map(|(_, n)| &***n.primary_styles().expect("styled") as *const _ as usize)
        .collect()
}

fn table(rows: usize, style: &str) -> String {
    let row = "<tr><td style='border:1px solid red'>a</td><td style='border:1px solid red'>b</td>\
               <td style='border:1px solid red'>c</td></tr>";
    format!("<table style='{style}'>{}</table>", row.repeat(rows))
}

#[test]
fn cells_of_a_collapsed_table_share_computed_styles() {
    let cells = computed_style_addresses(&table(200, "border-collapse:collapse"), "td");
    assert_eq!(cells.len(), 600);
    let mut distinct = cells.clone();
    distinct.sort_unstable();
    distinct.dedup();
    // First row / column and the last ones resolve to other borders than the interior, but the
    // number of distinct styles stays tiny and does not grow with the number of rows.
    assert!(
        distinct.len() <= 12,
        "{} distinct computed styles for 600 cells",
        distinct.len()
    );
}
