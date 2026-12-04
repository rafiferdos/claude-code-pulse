//! Edits to one size's layout, as pure functions so drag and drop on the card
//! and the editor share them and tests cover them.

use super::catalog::info;
use super::model::{Cell, Comp, Height, Row, TierLayout};

/// Where an item sits: row, cell, position in the cell's stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    pub row: usize,
    pub cell: usize,
    pub item: usize,
}

/// Where a dropped item goes relative to the one it's dropped on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
    /// Stacked in the same cell, under it.
    Into,
    /// Takes its place; it goes where the dragged one was.
    Swap,
}

pub fn get(l: &TierLayout, s: Slot) -> Option<Comp> {
    l.rows.get(s.row)?.cells.get(s.cell)?.items.get(s.item).copied()
}

/// Drops empty cells and rows.
fn tidy(l: &mut TierLayout) {
    for row in &mut l.rows {
        row.cells.retain(|c| !c.items.is_empty());
    }
    l.rows.retain(|r| !r.cells.is_empty());
    let items = l.items();
    l.priority.retain(|c| items.contains(c));
}

fn new_row(c: Comp, framed: bool) -> Row {
    let natural = info(c).natural + if framed { super::engine::FRAME } else { 0.0 };
    let height = if natural >= 70.0 { Height::Fill(1.0) } else { Height::Px(natural) };
    Row::new(height, vec![Cell::one(c, 1.0, framed)])
}

pub fn remove(l: &mut TierLayout, s: Slot) -> Option<Comp> {
    let cell = l.rows.get_mut(s.row)?.cells.get_mut(s.cell)?;
    if s.item >= cell.items.len() {
        return None;
    }
    let c = cell.items.remove(s.item);
    tidy(l);
    Some(c)
}

pub fn swap(l: &mut TierLayout, a: Slot, b: Slot) -> bool {
    let (Some(ca), Some(cb)) = (get(l, a), get(l, b)) else { return false };
    l.rows[a.row].cells[a.cell].items[a.item] = cb;
    l.rows[b.row].cells[b.cell].items[b.item] = ca;
    true
}

/// Puts `c` next to the item at `at`.
pub fn insert(l: &mut TierLayout, c: Comp, at: Slot, side: Side) -> bool {
    if l.rows.is_empty() {
        l.rows.push(new_row(c, true));
        return true;
    }
    let Some(row) = l.rows.get_mut(at.row) else { return false };
    let Some(target) = row.cells.get(at.cell) else { return false };
    let framed = target.framed;
    match side {
        Side::Left | Side::Right => {
            let i = if side == Side::Left { at.cell } else { at.cell + 1 };
            row.cells.insert(i, Cell::one(c, 1.0, framed));
        }
        Side::Into | Side::Swap => {
            let cell = &mut row.cells[at.cell];
            cell.items.insert((at.item + 1).min(cell.items.len()), c);
        }
        Side::Top | Side::Bottom => {
            let i = if side == Side::Top { at.row } else { at.row + 1 };
            l.rows.insert(i, new_row(c, framed));
        }
    }
    true
}

/// Moves the item at `from` next to the one at `to`.
pub fn move_item(l: &mut TierLayout, from: Slot, to: Slot, side: Side) -> bool {
    if from == to {
        return false;
    }
    if side == Side::Swap {
        return swap(l, from, to);
    }
    let rows_before = l.rows.len();
    let cells_before = l.rows.get(from.row).map_or(0, |r| r.cells.len());
    let items_before = l.rows.get(from.row).and_then(|r| r.cells.get(from.cell)).map_or(0, |c| c.items.len());
    let Some(c) = remove(l, from) else { return false };
    // Where the target is now that the item left.
    let mut to = to;
    let row_gone = l.rows.len() < rows_before;
    let cell_gone = !row_gone && l.rows.get(from.row).map_or(0, |r| r.cells.len()) < cells_before;
    if row_gone && to.row > from.row {
        to.row -= 1;
    } else if cell_gone && to.row == from.row && to.cell > from.cell {
        to.cell -= 1;
    } else if !row_gone && !cell_gone && items_before > 1 && to.row == from.row && to.cell == from.cell && to.item > from.item {
        to.item -= 1;
    }
    insert(l, c, to, side)
}

/// Taller or shorter by `dy` points; `now` is the row's drawn height.
pub fn resize_row(l: &mut TierLayout, row: usize, dy: f32, now: f32) {
    let Some(r) = l.rows.get_mut(row) else { return };
    r.height = match r.height {
        Height::Fill(w) => Height::Fill((w * (now + dy) / now.max(1.0)).clamp(0.2, 5.0)),
        _ => Height::Px((now + dy).clamp(4.0, 600.0)),
    };
}

/// Moves the border between cell `col` and the next by `dx` points.
pub fn resize_col(l: &mut TierLayout, row: usize, col: usize, dx: f32, widths: (f32, f32)) {
    let Some(r) = l.rows.get_mut(row) else { return };
    if col + 1 >= r.cells.len() {
        return;
    }
    let total = r.cells[col].weight + r.cells[col + 1].weight;
    let span = (widths.0 + widths.1).max(1.0);
    let left = ((widths.0 + dx) / span).clamp(0.12, 0.88);
    r.cells[col].weight = total * left;
    r.cells[col + 1].weight = total * (1.0 - left);
}

/// Makes `c` the most important (`first`) or the least.
pub fn rank_to(l: &mut TierLayout, c: Comp, first: bool) {
    let mut order = l.ordered();
    order.retain(|x| *x != c);
    if first {
        order.insert(0, c);
    } else {
        order.push(c);
    }
    l.priority = order;
}

/// Ranks `c` just after `target`, so what you drop next to something
/// important doesn't fall off a full card.
pub fn rank_after(l: &mut TierLayout, c: Comp, target: Comp) {
    let mut order = l.ordered();
    order.retain(|x| *x != c);
    let at = order.iter().position(|x| *x == target).map_or(order.len(), |i| i + 1);
    order.insert(at, c);
    l.priority = order;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::model::{Comp::*, Header};

    fn layout() -> TierLayout {
        TierLayout::new(
            Header::default(),
            vec![Row::single(Height::Px(22.0), Stats, false), Row::new(Height::Fill(1.0), vec![Cell::one(Plan, 1.0, true), Cell::one(Activity, 1.0, true)]), Row::single(Height::Px(100.0), Files, true)],
        )
    }
    fn s(row: usize, cell: usize, item: usize) -> Slot {
        Slot { row, cell, item }
    }

    #[test]
    fn swap_and_remove() {
        let mut l = layout();
        assert!(swap(&mut l, s(1, 0, 0), s(1, 1, 0)));
        assert_eq!((get(&l, s(1, 0, 0)), get(&l, s(1, 1, 0))), (Some(Activity), Some(Plan)));
        assert_eq!(remove(&mut l, s(0, 0, 0)), Some(Stats));
        assert_eq!(l.rows.len(), 2, "an emptied row goes away");
    }

    #[test]
    fn insert_beside_above_and_into() {
        let mut l = layout();
        insert(&mut l, Now, s(1, 0, 0), Side::Top);
        assert_eq!(get(&l, s(1, 0, 0)), Some(Now));
        insert(&mut l, Squad, s(2, 1, 0), Side::Right);
        assert_eq!(get(&l, s(2, 2, 0)), Some(Squad));
        insert(&mut l, Errors, s(2, 0, 0), Side::Into);
        assert_eq!(get(&l, s(2, 0, 1)), Some(Errors));
    }

    #[test]
    fn moving_keeps_the_target_in_place() {
        // Stats (row 0, alone) moves under Files: row 0 disappears, the target shifts up.
        let mut l = layout();
        assert!(move_item(&mut l, s(0, 0, 0), s(2, 0, 0), Side::Bottom));
        assert_eq!(l.items(), vec![Plan, Activity, Files, Stats]);
        // Plan moves to the right of Activity in the same row.
        let mut l = layout();
        assert!(move_item(&mut l, s(1, 0, 0), s(1, 1, 0), Side::Right));
        assert_eq!((get(&l, s(1, 0, 0)), get(&l, s(1, 1, 0))), (Some(Activity), Some(Plan)));
        let mut repaired = crate::layout::model::Layouts::default();
        repaired.live.tiers[2] = l.clone();
        repaired.repair();
        assert_eq!(repaired.live.tiers[2].rows, l.rows, "edits keep the layout valid");
    }

    #[test]
    fn resizing_and_priority() {
        let mut l = layout();
        resize_row(&mut l, 0, 10.0, 22.0);
        assert_eq!(l.rows[0].height, Height::Px(32.0));
        resize_col(&mut l, 1, 0, 50.0, (200.0, 200.0));
        assert!((l.rows[1].cells[0].weight - 1.25).abs() < 1e-4 && (l.rows[1].cells[1].weight - 0.75).abs() < 1e-4);
        rank_to(&mut l, Files, true);
        assert_eq!(l.ordered()[0], Files);
        rank_to(&mut l, Files, false);
        assert_eq!(*l.ordered().last().unwrap(), Files);
        rank_after(&mut l, Files, Stats);
        let o = l.ordered();
        assert_eq!(o.iter().position(|c| *c == Files).unwrap(), o.iter().position(|c| *c == Stats).unwrap() + 1);
    }
}
