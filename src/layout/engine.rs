//! Turns rows into rectangles. Pure geometry, so it is tested without a window.

use eframe::egui::{Pos2, Rect, Vec2};

use super::catalog::info;
use super::model::{Comp, Height, Row};

/// Extra height a framed cell needs for its heading and padding.
pub const FRAME: f32 = 34.0;

fn wanted(row: &Row) -> (f32, f32) {
    let mut natural: f32 = 0.0;
    let mut min: f32 = 0.0;
    for cell in &row.cells {
        let frame = if cell.framed { FRAME } else { 0.0 };
        natural = natural.max(cell.items.iter().map(|c| info(*c).natural).sum::<f32>() + frame);
        min = min.max(cell.items.iter().map(|c| info(*c).min).sum::<f32>() + frame);
    }
    (natural, min)
}

/// A row's importance: that of its most important item (0 = most).
fn row_rank(row: &Row, rank: &dyn Fn(Comp) -> usize) -> usize {
    row.cells.iter().flat_map(|c| c.items.iter()).map(|c| rank(*c)).min().unwrap_or(usize::MAX)
}

/// Rects for each row that fits, top to bottom, with `gap` between them.
/// When they don't all fit, the least important row goes first (`rank`,
/// 0 = most important; ties go from the bottom); fill rows share what's
/// left by weight.
pub fn rows(area: Rect, rows: &[Row], gap: f32, rank: &dyn Fn(Comp) -> usize) -> Vec<(usize, Rect)> {
    let mut keep: Vec<(usize, f32, f32)> = Vec::new(); // (index, fixed height or 0, fill weight)
    for (i, row) in rows.iter().enumerate() {
        if row.cells.is_empty() {
            continue;
        }
        match row.height {
            Height::Px(h) => keep.push((i, h, 0.0)),
            Height::Auto => keep.push((i, wanted(row).0, 0.0)),
            Height::Fill(w) => keep.push((i, 0.0, w.max(0.1))),
        }
    }
    let total = area.height();
    loop {
        let gaps = gap * keep.len().saturating_sub(1) as f32;
        let fixed: f32 = keep.iter().map(|k| k.1).sum();
        let fill_total: f32 = keep.iter().map(|k| k.2).sum();
        let free = total - fixed - gaps;
        let fill_ok = keep.iter().filter(|k| k.2 > 0.0).all(|k| free * k.2 / fill_total >= wanted(&rows[k.0]).1);
        if free >= -0.5 && (fill_total == 0.0 || fill_ok) {
            break;
        }
        if keep.is_empty() {
            break;
        }
        let worst = keep.iter().map(|k| row_rank(&rows[k.0], rank)).max().unwrap_or(0);
        let victim = keep.iter().rposition(|k| row_rank(&rows[k.0], rank) == worst).unwrap_or(keep.len() - 1);
        keep.remove(victim);
    }
    let gaps = gap * keep.len().saturating_sub(1) as f32;
    let fixed: f32 = keep.iter().map(|k| k.1).sum();
    let fill_total: f32 = keep.iter().map(|k| k.2).sum();
    let free = (total - fixed - gaps).max(0.0);
    let mut y = area.top();
    keep.iter()
        .map(|&(i, h, w)| {
            let h = if w > 0.0 { free * w / fill_total } else { h };
            let r = Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), h));
            y += h + gap;
            (i, r)
        })
        .collect()
}

/// Splits `rect` into columns by weight with `gap` between them.
pub fn columns(rect: Rect, weights: &[f32], gap: f32) -> Vec<Rect> {
    let total: f32 = weights.iter().sum::<f32>().max(0.001);
    let free = rect.width() - gap * (weights.len() as f32 - 1.0).max(0.0);
    let mut x = rect.left();
    weights
        .iter()
        .map(|w| {
            let width = free * w / total;
            let r = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(width, rect.height()));
            x += width + gap;
            r
        })
        .collect()
}

/// Splits `rect` into equal stacked parts. Items that can't all get their
/// minimum lose the least important first (`ranks`, 0 = most important).
pub fn stack(rect: Rect, mins: &[f32], ranks: &[usize], gap: f32) -> Vec<(usize, Rect)> {
    let mut keep: Vec<usize> = (0..mins.len()).collect();
    while keep.len() > 1 && keep.iter().map(|&i| mins[i]).sum::<f32>() + gap * (keep.len() - 1) as f32 > rect.height() {
        let worst = keep.iter().enumerate().max_by_key(|(_, &i)| (ranks.get(i).copied().unwrap_or(i), i)).map(|(k, _)| k).unwrap_or(0);
        keep.remove(worst);
    }
    let n = keep.len().max(1);
    let h = (rect.height() - gap * (n - 1) as f32) / n as f32;
    keep.iter().enumerate().map(|(k, &i)| (i, Rect::from_min_size(Pos2::new(rect.left(), rect.top() + k as f32 * (h + gap)), Vec2::new(rect.width(), h)))).collect()
}

/// Which cells of a row keep their place when it's too narrow for all of
/// them: the least important go first. Returns kept indices in order.
pub fn fit_columns(width: f32, mins: &[f32], ranks: &[usize], gap: f32) -> Vec<usize> {
    let mut keep: Vec<usize> = (0..mins.len()).collect();
    while keep.len() > 1 && keep.iter().map(|&i| mins[i]).sum::<f32>() + gap * (keep.len() - 1) as f32 > width {
        let worst = keep.iter().enumerate().max_by_key(|(_, &i)| (ranks.get(i).copied().unwrap_or(i), i)).map(|(k, _)| k).unwrap_or(0);
        keep.remove(worst);
    }
    keep
}

/// Takes `h` off the top of `rect` (and the gap after it), if it fits.
pub fn take_top(rect: &mut Rect, h: f32, gap: f32) -> Option<Rect> {
    if rect.height() < h {
        return None;
    }
    let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), h));
    rect.min.y += h + gap;
    Some(top)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::model::{presets, Cell, Comp};

    fn r(w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))
    }

    #[test]
    fn stacked_items_that_dont_fit_are_dropped_last_first() {
        assert_eq!(stack(r(200.0, 105.0), &[74.0, 58.0], &[0, 1], 8.0).len(), 1);
        assert_eq!(stack(r(200.0, 105.0), &[74.0, 58.0], &[1, 0], 8.0)[0].0, 1, "the more important one stays");
        let both = stack(r(200.0, 200.0), &[74.0, 58.0], &[0, 1], 8.0);
        assert_eq!(both.len(), 2);
        assert!(both[1].1.top() >= both[0].1.bottom());
    }

    fn no_overlap(list: &[(usize, Rect)], area: Rect) {
        for pair in list.windows(2) {
            assert!(pair[1].1.top() >= pair[0].1.bottom() - 0.01, "rows overlap");
        }
        for (_, rect) in list {
            assert!(rect.top() >= area.top() - 0.01 && rect.bottom() <= area.bottom() + 0.5, "row outside the area: {rect:?} in {area:?}");
        }
    }

    #[test]
    fn every_preset_tier_fits_its_sample_size() {
        for name in presets::NAMES {
            let set = presets::by_name(name).unwrap();
            for tier in crate::layout::model::TierId::ALL {
                let [w, h] = tier.sample_size();
                let area = r(w, h - 120.0);
                let t = set.get(tier);
                no_overlap(&rows(area, &t.rows, 10.0, &|c| t.rank(c)), area);
            }
        }
    }

    #[test]
    fn fill_rows_share_the_rest_and_footers_drop_first() {
        let list = vec![
            Row::single(Height::Px(20.0), Comp::Stats, false),
            Row::single(Height::Fill(1.0), Comp::Activity, false),
            Row::single(Height::Px(100.0), Comp::Files, true),
        ];
        let order = |c: Comp| [Comp::Stats, Comp::Activity, Comp::Files].iter().position(|x| *x == c).unwrap();
        let roomy = rows(r(400.0, 300.0), &list, 10.0, &order);
        assert_eq!(roomy.len(), 3);
        assert!((roomy[1].1.height() - (300.0 - 20.0 - 100.0 - 20.0)).abs() < 0.01);
        let tight = rows(r(400.0, 120.0), &list, 10.0, &order);
        assert_eq!(tight.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0, 1], "the footer gives way to the list");
        no_overlap(&tight, r(400.0, 120.0));
        // Put the footer first in priority: now the stat strip goes instead.
        let files_first = |c: Comp| [Comp::Files, Comp::Activity, Comp::Stats].iter().position(|x| *x == c).unwrap();
        let kept: Vec<usize> = rows(r(400.0, 150.0), &list, 10.0, &files_first).iter().map(|x| x.0).collect();
        assert!(kept.contains(&2) && !kept.contains(&0), "priority decides what stays: {kept:?}");
    }

    #[test]
    fn narrow_rows_keep_their_most_important_cells() {
        assert_eq!(fit_columns(500.0, &[110.0, 110.0, 110.0], &[2, 0, 1], 10.0), vec![0, 1, 2]);
        assert_eq!(fit_columns(240.0, &[110.0, 110.0, 110.0], &[2, 0, 1], 10.0), vec![1, 2]);
        assert_eq!(fit_columns(50.0, &[110.0, 110.0], &[0, 1], 10.0), vec![0]);
    }

    #[test]
    fn empty_rows_take_no_space() {
        let list = vec![Row { height: Height::Px(50.0), cells: vec![] }, Row::single(Height::Fill(1.0), Comp::Plan, true)];
        let out = rows(r(300.0, 200.0), &list, 8.0, &|_| 0);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].1.top(), 0.0);
        assert_eq!(out[0].1.height(), 200.0);
        let _ = Cell::default();
    }
}
